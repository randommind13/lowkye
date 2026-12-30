use lowkye_core::{self as core, Config, Input, Output, Room};
use serde::Deserialize;
use worker::*;
#[derive(Deserialize, Clone)]
struct Snapshot {
    revision: i64,
    epoch: String,
    data_key: String,
    object_key: String,
    garbage: String,
}
fn err(s: &str) -> Error {
    Error::RustError(s.into())
}
async fn row(db: &D1Database) -> Result<Option<Snapshot>> {
    db.prepare("SELECT revision,epoch,data_key,object_key,garbage FROM lowkye_room WHERE id=1")
        .first(None)
        .await
}
fn response(o: Output) -> Result<Response> {
    let h = Headers::new();
    for (k, v) in core::security_headers() {
        h.set(k, v)?
    }
    h.set("Content-Type", &o.content_type)?;
    if let Some(c) = o.cookie {
        h.set("Set-Cookie", &c)?
    }
    Ok(Response::from_bytes(o.body)?
        .with_status(o.status)
        .with_headers(h))
}
async fn initialize(db: &D1Database, bucket: &Bucket, name: &str) -> Result<Snapshot> {
    if let Some(r) = row(db).await? {
        return Ok(r);
    }
    let room = Room::new(name);
    let key = core::token();
    let obj = format!("room/{}/{}", room.epoch, core::token());
    let payload =
        core::seal(&serde_json::to_vec(&room)?, &key, &room.epoch).map_err(|_| err("encrypt"))?;
    bucket.put(&obj, payload).execute().await?;
    let result=worker::query!(db,"INSERT OR IGNORE INTO lowkye_room(id,revision,epoch,data_key,object_key,garbage) VALUES(1,0,?1,?2,?3,'[]')",room.epoch,key,obj)?.run().await?;
    if result.meta()?.and_then(|m| m.changes).unwrap_or(0) == 0 {
        bucket.delete(&obj).await?;
    }
    row(db).await?.ok_or_else(|| err("initialization"))
}
async fn collect_old(bucket: &Bucket, current_epoch: &str) -> Result<()> {
    let mut cursor = None;
    loop {
        let mut builder = bucket.list().prefix("room/").limit(1000);
        if let Some(c) = cursor {
            builder = builder.cursor(c)
        }
        let list = builder.execute().await?;
        let keys: Vec<String> = list
            .objects()
            .into_iter()
            .map(|o| o.key())
            .filter(|k| !k.starts_with(&format!("room/{current_epoch}/")))
            .collect();
        if !keys.is_empty() {
            bucket.delete_multiple(keys).await?
        }
        if !list.truncated() {
            break;
        }
        cursor = list.cursor();
        if cursor.is_none() {
            return Err(err("listing cursor"));
        }
    }
    Ok(())
}
async fn run(mut req: Request, env: Env) -> Result<Response> {
    let url = req.url()?;
    let path = url.path().to_string();
    let origin = env.var("CHAT_ORIGIN")?.to_string();
    if url.query().is_some() {
        return response(Output::error(400, "Không dùng tham số trong URL"));
    }
    let method = req.method().to_string();
    let headers = req.headers();
    let get = |key: &str| headers.get(key).ok().flatten().unwrap_or_default();
    let mut input = Input {
        method: method.clone(),
        path: path.clone(),
        origin: get("Origin"),
        cookie: get("Cookie"),
        body: vec![],
        ip: get("CF-Connecting-IP"),
        agent: get("User-Agent"),
    };
    let root_hash = env.secret("ROOT_TOKEN_HASH")?.to_string();
    let mut config = Config::native(origin, root_hash);
    config.max_state = 4 * 1024 * 1024;
    config.max_image = 2 * 1024 * 1024;
    config.max_pixels = 4_000_000;
    config.wipe_level =
        "cloud-object-deletion-and-logical-rekey; provider-snapshots-not-erased".into();
    // Static responses never need a database or room secret in their content.
    if !path.starts_with("/api/") {
        let mut dummy = Room::new("owner");
        return response(core::execute(&mut dummy, &input, &config, 0));
    }
    if method == "POST" {
        if input.origin != config.origin {
            return response(Output::error(403, "Origin không hợp lệ"));
        }
        let length = get("Content-Length").parse::<usize>().ok();
        if length.is_none() {
            return response(Output::error(411, "Cần Content-Length"));
        }
        if length.unwrap() > config.max_image * 2 + 8192 {
            return response(Output::error(413, "Request quá lớn"));
        }
        input.body = req.bytes().await?;
    }
    if path != "/api/auth"
        && !path.ends_with("/auth")
        && !core::is_host_repair_handoff(&method, &path)
        && !input.cookie.split(';').any(|part| {
            part.trim()
                .strip_prefix("__Host-lk=")
                .is_some_and(core::valid_token)
        })
    {
        return response(Output::error(401, "Mở link riêng để đăng nhập"));
    }
    let db = env.d1("DB")?;
    let bucket = env.bucket("BUCKET")?;
    let name = env
        .var("OWNER_NAME")
        .map(|v| v.to_string())
        .unwrap_or("owner".into());
    for _ in 0..5 {
        let snap = initialize(&db, &bucket, &name).await?;
        let object = bucket
            .get(&snap.object_key)
            .execute()
            .await?
            .ok_or_else(|| err("snapshot missing"))?;
        let bytes = object
            .body()
            .ok_or_else(|| err("snapshot body"))?
            .bytes()
            .await?;
        let raw = core::open(&bytes, &snap.data_key, &snap.epoch).map_err(|_| err("decrypt"))?;
        let mut room: Room = serde_json::from_slice(&raw)?;
        if room.epoch != snap.epoch {
            return Err(err("epoch"));
        }
        let now = (Date::now().as_millis() / 1000) as i64;
        let out = core::execute(&mut room, &input, &config, now);
        let after = serde_json::to_vec(&room)?;
        if raw == after {
            // Fence read-only responses as well as writes against concurrent resets.
            if row(&db).await?.is_some_and(|latest| {
                latest.revision == snap.revision && latest.epoch == snap.epoch
            }) {
                return response(out);
            }
            continue;
        }
        let key = if out.reset {
            core::token()
        } else {
            snap.data_key.clone()
        };
        let obj = format!("room/{}/{}", room.epoch, core::token());
        let cipher = core::seal(&after, &key, &room.epoch).map_err(|_| err("encrypt"))?;
        bucket.put(&obj, cipher).execute().await?;
        let mut garbage: Vec<String> = serde_json::from_str(&snap.garbage)?;
        garbage.push(snap.object_key.clone());
        if garbage.len() > 1000 {
            return Err(err("cleanup backlog"));
        }
        let garbage_json = serde_json::to_string(&garbage)?;
        let commit=worker::query!(&db,"UPDATE lowkye_room SET revision=revision+1,epoch=?1,data_key=?2,object_key=?3,garbage=?4 WHERE id=1 AND revision=?5",room.epoch,key,obj,garbage_json,snap.revision)?.run().await?;
        if commit.meta()?.and_then(|m| m.changes).unwrap_or(0) == 0 {
            bucket.delete(&obj).await?;
            continue;
        }
        // Do not claim a successful reset until referenced old objects have been deleted.
        for old in &garbage {
            bucket.delete(old).await?;
        }
        if out.reset {
            collect_old(&bucket, &room.epoch).await?;
        }
        worker::query!(
            &db,
            "UPDATE lowkye_room SET garbage='[]' WHERE id=1 AND revision=?1",
            snap.revision + 1
        )?
        .run()
        .await?;
        return response(out);
    }
    response(Output::error(409, "Room đang bận; thử lại"))
}
#[event(fetch)]
pub async fn main(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    match run(req, env).await {
        Ok(r) => Ok(r),
        Err(_) => {
            console_error!("lowkye storage or request error; no sensitive parameters logged");
            response(Output::error(503,"Lỗi lưu trữ; không xác nhận thao tác đã hoàn tất. Giữ phiên hiện có và báo operator; không xóa dữ liệu trình duyệt."))
        }
    }
}
