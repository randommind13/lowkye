use axum::{
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, Extension, State},
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    Router,
};
use fs2::FileExt;
use lowkye_core::{self as core, Config, Input, Output, Room};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Control {
    pub origin: String,
    pub root_hash: String,
    pub name: String,
}
#[derive(Serialize, Deserialize)]
struct ResetJournal {
    key: String,
    epoch: String,
    payload: Vec<u8>,
    name: String,
}
pub struct Store {
    pub room: Room,
    pub control: Control,
    key: String,
    dir: PathBuf,
    db: Option<Connection>,
    _lock: File,
    broken: bool,
}
fn private_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("new");
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(tmp, path)?;
    File::open(path.parent().unwrap())?.sync_all()
}
fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
fn connect(dir: &Path) -> Result<Connection, String> {
    let db = Connection::open(dir.join("room.db")).map_err(|_| "db")?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS snapshot(id INTEGER PRIMARY KEY CHECK(id=1),epoch TEXT NOT NULL,cipher BLOB NOT NULL);").map_err(|_|"schema")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir.join("room.db"), fs::Permissions::from_mode(0o600))
            .map_err(|_| "permissions")?;
    }
    Ok(db)
}
fn insert(db: &mut Connection, epoch: &str, payload: &[u8]) -> Result<(), String> {
    let tx = db.transaction().map_err(|_| "transaction")?;
    tx.execute("INSERT INTO snapshot(id,epoch,cipher) VALUES(1,?1,?2) ON CONFLICT(id) DO UPDATE SET epoch=excluded.epoch,cipher=excluded.cipher",params![epoch,payload]).map_err(|_|"write")?;
    tx.commit().map_err(|_| "commit".into())
}
pub fn initialize(dir: &Path, origin: &str, name: &str) -> Result<String, String> {
    if dir.join("control.json").exists() {
        return Err("Already initialized".into());
    }
    if name.trim().is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err("Invalid owner name".into());
    }
    let u: Uri = origin.parse().map_err(|_| "Invalid origin")?;
    if u.authority().is_none()
        || u.path() != "/"
        || u.query().is_some()
        || origin.ends_with('/')
        || !matches!(u.scheme_str(), Some("https") | Some("http"))
    {
        return Err("Use an origin such as https://chat.example.com without trailing slash".into());
    }
    if u.scheme_str() == Some("http")
        && !matches!(
            u.host(),
            Some("localhost") | Some("127.0.0.1") | Some("[::1]")
        )
    {
        return Err("Public origins require HTTPS".into());
    }
    fs::create_dir_all(dir).map_err(|_| "mkdir")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|_| "permissions")?;
    }
    let t = core::token();
    let control = Control {
        origin: origin.into(),
        root_hash: core::hash(&t),
        name: name.trim().into(),
    };
    private_write(
        &dir.join("control.json"),
        &serde_json::to_vec(&control).unwrap(),
    )
    .map_err(|_| "control")?;
    private_write(&dir.join("room.key"), core::token().as_bytes()).map_err(|_| "key")?;
    let link = format!("{origin}/host#key={t}");
    private_write(&dir.join("owner-link.txt"), link.as_bytes()).map_err(|_| "owner link")?;
    Ok(link)
}
impl Store {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let control: Control = serde_json::from_slice(
            &fs::read(dir.join("control.json")).map_err(|_| "Run init first")?,
        )
        .map_err(|_| "control")?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(".lock"))
            .map_err(|_| "lock")?;
        lock.try_lock_exclusive()
            .map_err(|_| "Another server is using this room")?;
        let mut s = Self {
            room: Room::new(&control.name),
            control,
            key: String::new(),
            dir: dir.into(),
            db: None,
            _lock: lock,
            broken: false,
        };
        // A committed reset intent must complete before any old data is served after restart.
        if dir.join("reset.pending").exists() {
            let j: ResetJournal = serde_json::from_slice(
                &fs::read(dir.join("reset.pending")).map_err(|_| "reset journal")?,
            )
            .map_err(|_| "reset journal")?;
            s.finish_reset(&j)?;
        }
        s.key = fs::read_to_string(dir.join("room.key")).map_err(|_| "key")?;
        let mut db = connect(dir)?;
        let row: Result<(String, Vec<u8>), _> =
            db.query_row("SELECT epoch,cipher FROM snapshot WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            });
        match row {
            Ok((epoch, bytes)) => {
                let raw = core::open(&bytes, &s.key, &epoch)?;
                s.room = serde_json::from_slice(&raw).map_err(|_| "room")?;
                if s.room.epoch != epoch {
                    return Err("epoch".into());
                }
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => {
                let p = core::seal(&serde_json::to_vec(&s.room).unwrap(), &s.key, &s.room.epoch)?;
                insert(&mut db, &s.room.epoch, &p)?
            }
            Err(_) => return Err("read".into()),
        };
        s.db = Some(db);
        Ok(s)
    }
    fn finish_reset(&mut self, j: &ResetJournal) -> Result<(), String> {
        self.db.take();
        for name in ["room.db", "room.db-wal", "room.db-shm"] {
            remove_if_exists(&self.dir.join(name)).map_err(|_| "reset unlink")?;
        }
        // Recover interrupted atomic writes without retaining their superseded temporary key.
        remove_if_exists(&self.dir.join("room.new")).map_err(|_| "key temp")?;
        private_write(&self.dir.join("room.key"), j.key.as_bytes()).map_err(|_| "reset key")?;
        let mut db = connect(&self.dir)?;
        insert(&mut db, &j.epoch, &j.payload)?;
        self.control.name = j.name.clone();
        remove_if_exists(&self.dir.join("control.new")).map_err(|_| "control temp")?;
        private_write(
            &self.dir.join("control.json"),
            &serde_json::to_vec(&self.control).unwrap(),
        )
        .map_err(|_| "reset control")?;
        remove_if_exists(&self.dir.join("reset.pending")).map_err(|_| "reset journal unlink")?;
        File::open(&self.dir)
            .and_then(|f| f.sync_all())
            .map_err(|_| "reset directory sync")?;
        self.key = j.key.clone();
        self.db = Some(db);
        Ok(())
    }
    pub fn request(&mut self, i: Input, now: i64) -> Output {
        if self.broken {
            return Output::error(503, "Room đang khóa do lỗi lưu trữ; cần operator kiểm tra");
        }
        let config = Config::native(self.control.origin.clone(), self.control.root_hash.clone());
        let before = self.room.clone();
        let raw_before = serde_json::to_vec(&before).unwrap();
        let mut out = core::execute(&mut self.room, &i, &config, now);
        let after = serde_json::to_vec(&self.room).unwrap();
        if raw_before != after {
            let result = if out.reset {
                let key = core::token();
                let payload = match core::seal(&after, &key, &self.room.epoch) {
                    Ok(x) => x,
                    Err(_) => {
                        self.broken = true;
                        return Output::error(503, "Lỗi mã hóa");
                    }
                };
                let j = ResetJournal {
                    key,
                    epoch: self.room.epoch.clone(),
                    payload,
                    name: self.room.members[0].name.clone(),
                };
                private_write(
                    &self.dir.join("reset.pending"),
                    &serde_json::to_vec(&j).unwrap(),
                )
                .map_err(|_| "reset journal".into())
                .and_then(|_| self.finish_reset(&j))
            } else {
                core::seal(&after, &self.key, &self.room.epoch)
                    .and_then(|p| insert(self.db.as_mut().unwrap(), &self.room.epoch, &p))
            };
            if result.is_err() {
                self.room = before;
                self.broken = true;
                out = Output::error(
                    503,
                    "Lỗi lưu trữ; room đã khóa để tránh phục hồi dữ liệu sai",
                )
            }
        }
        out
    }
}
#[derive(Clone)]
pub struct App {
    pub store: Arc<Mutex<Store>>,
    pub proxy: Option<IpAddr>,
}
pub fn router(app: App) -> Router {
    Router::new()
        .fallback(handler)
        .layer(DefaultBodyLimit::max(11 * 1024 * 1024))
        .with_state(app)
}
async fn handler(
    State(app): State<App>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let ip = peer
        .map(|p| p.0 .0.ip())
        .unwrap_or_else(|| "127.0.0.1".parse().unwrap());
    let get = |k: &str| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let client = if app.proxy == Some(ip) {
        get("x-real-ip").parse::<IpAddr>().unwrap_or(ip)
    } else {
        ip
    };
    let input = Input {
        method: method.to_string(),
        path: uri.path().into(),
        origin: get("origin"),
        cookie: get("cookie"),
        body: body.to_vec(),
        ip: client.to_string(),
        agent: get("user-agent"),
    };
    let out = if uri.query().is_some() {
        Output::error(400, "Không dùng token hoặc tham số trong URL query")
    } else {
        let store = app.store.clone();
        match tokio::task::spawn_blocking(move || {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            match store.lock() {
                Ok(mut s) => s.request(input, now),
                Err(_) => Output::error(503, "Room tạm khóa"),
            }
        })
        .await
        {
            Ok(o) => o,
            Err(_) => Output::error(503, "Room tạm khóa"),
        }
    };
    let mut h = HeaderMap::new();
    for (k, v) in core::security_headers() {
        h.insert(
            axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
            v.parse().unwrap(),
        );
    }
    h.insert("content-type", out.content_type.parse().unwrap());
    if let Some(c) = out.cookie {
        h.insert("set-cookie", c.parse().unwrap());
    }
    (StatusCode::from_u16(out.status).unwrap(), h, out.body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tempfile::TempDir;
    fn setup() -> (TempDir, Store, String, String) {
        let d = TempDir::new().unwrap();
        let link = initialize(d.path(), "https://room.test", "Owner").unwrap();
        let key = link.split("#key=").nth(1).unwrap().to_string();
        let mut s = Store::open(d.path()).unwrap();
        let o = request(&mut s, "/api/auth", json!({"owner":key}), "");
        assert_eq!(o.status, 200);
        let cookie = o.cookie.unwrap().split(';').next().unwrap().into();
        (d, s, key, cookie)
    }
    fn request(s: &mut Store, path: &str, b: Value, cookie: &str) -> Output {
        s.request(
            Input {
                method: "POST".into(),
                path: path.into(),
                origin: "https://room.test".into(),
                cookie: cookie.into(),
                body: serde_json::to_vec(&b).unwrap(),
                ip: "192.0.2.1".into(),
                agent: "test".into(),
            },
            1000,
        )
    }
    #[test]
    fn real_sqlite_stores_ciphertext_not_sql_payload() {
        let (d, mut s, _, cookie) = setup();
        let sql = "'; DROP TABLE snapshot; -- PRIVATE_DATABASE_MARKER";
        assert_eq!(
            request(&mut s, "/api/send", json!({"text":sql}), &cookie).status,
            201
        );
        assert_eq!(
            s.db.as_ref()
                .unwrap()
                .query_row("SELECT count(*) FROM snapshot", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        let bytes: Vec<u8> =
            s.db.as_ref()
                .unwrap()
                .query_row("SELECT cipher FROM snapshot", [], |r| r.get(0))
                .unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("PRIVATE_DATABASE_MARKER"));
        drop(s);
        let restored = Store::open(d.path()).unwrap();
        assert_eq!(restored.room.messages[0].text, sql)
    }
    #[test]
    fn reset_replaces_db_and_key_and_removes_wal_history() {
        let (d, mut s, key, cookie) = setup();
        request(&mut s, "/api/send", json!({"text":"OLD_SECRET"}), &cookie);
        let oldkey = fs::read(d.path().join("room.key")).unwrap();
        let old_cipher: Vec<u8> =
            s.db.as_ref()
                .unwrap()
                .query_row("SELECT cipher FROM snapshot WHERE id=1", [], |row| {
                    row.get(0)
                })
                .unwrap();
        let oldepoch = s.room.epoch.clone();
        let out = request(
            &mut s,
            "/api/owner/reset",
            json!({"owner":key,"confirm":"DELETE ROOM"}),
            &cookie,
        );
        assert_eq!(out.status, 200);
        assert!(out.reset);
        assert_ne!(oldkey, fs::read(d.path().join("room.key")).unwrap());
        assert_ne!(oldepoch, s.room.epoch);
        assert!(s.room.messages.is_empty());
        assert!(!d.path().join("reset.pending").exists());
        drop(s);
        let s = Store::open(d.path()).unwrap();
        assert!(s.room.messages.is_empty());
        assert_eq!(s.room.members[0].name, "Owner");
        for entry in fs::read_dir(d.path()).unwrap() {
            let p = entry.unwrap().path();
            if p.is_file() {
                let bytes = fs::read(p).unwrap();
                assert!(!String::from_utf8_lossy(&bytes).contains("OLD_SECRET"));
                assert!(!bytes.windows(24).any(|x| x == &old_cipher[..24]));
                assert!(!bytes
                    .windows(oldepoch.len())
                    .any(|x| x == oldepoch.as_bytes()));
            }
        }
    }
    #[test]
    fn restart_completes_committed_reset_intent() {
        let (d, mut s, _, cookie) = setup();
        request(&mut s, "/api/send", json!({"text":"old"}), &cookie);
        let room = Room::new("Owner");
        let key = core::token();
        let j = ResetJournal {
            payload: core::seal(&serde_json::to_vec(&room).unwrap(), &key, &room.epoch).unwrap(),
            key,
            epoch: room.epoch.clone(),
            name: "Owner".into(),
        };
        private_write(
            &d.path().join("reset.pending"),
            &serde_json::to_vec(&j).unwrap(),
        )
        .unwrap();
        drop(s);
        let mut recovered = Store::open(d.path()).unwrap();
        assert_eq!(recovered.room.epoch, room.epoch);
        assert!(recovered.room.messages.is_empty());
        assert_eq!(
            request(&mut recovered, "/api/send", json!({"text":"late"}), &cookie).status,
            401
        )
    }
    #[test]
    fn corrupt_reset_journal_fails_closed() {
        let (d, s, _, _) = setup();
        drop(s);
        fs::write(d.path().join("reset.pending"), b"invalid").unwrap();
        assert!(Store::open(d.path()).is_err())
    }
    #[test]
    fn failed_reset_does_not_claim_success_or_serve_old_room() {
        let (d, mut s, key, cookie) = setup();
        fs::create_dir(d.path().join("reset.pending")).unwrap();
        let o = request(
            &mut s,
            "/api/owner/reset",
            json!({"owner":key,"confirm":"DELETE ROOM"}),
            &cookie,
        );
        assert_eq!(o.status, 503);
        assert_eq!(
            request(&mut s, "/api/send", json!({"text":"late"}), &cookie).status,
            503
        );
        drop(s);
        assert!(Store::open(d.path()).is_err())
    }
    #[test]
    fn second_process_cannot_open_same_room() {
        let (d, _s, _, _) = setup();
        assert!(Store::open(d.path()).is_err())
    }
    #[test]
    fn ciphertext_corruption_fails_closed_on_restart() {
        let (d, s, _, _) = setup();
        s.db.as_ref()
            .unwrap()
            .execute(
                "UPDATE snapshot SET cipher=?1",
                params![b"corrupt".as_slice()],
            )
            .unwrap();
        drop(s);
        assert!(Store::open(d.path()).is_err())
    }
    #[test]
    fn stale_writes_cannot_reappear_after_reset() {
        let (_d, mut s, key, cookie) = setup();
        let t = request(&mut s, "/api/owner/invite", json!({"slot":1}), &cookie);
        let j: Value = serde_json::from_slice(&t.body).unwrap();
        let token = j["link"].as_str().unwrap().split("#k=").nth(1).unwrap();
        let g = request(&mut s, "/api/auth", json!({"invite":token}), "")
            .cookie
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let a = Arc::new(Mutex::new(s));
        let b = a.clone();
        let old = g.clone();
        let thread = std::thread::spawn(move || {
            for _ in 0..4 {
                let _ = request(
                    &mut b.lock().unwrap(),
                    "/api/send",
                    json!({"text":"racing"}),
                    &old,
                );
            }
        });
        assert_eq!(
            request(
                &mut a.lock().unwrap(),
                "/api/owner/reset",
                json!({"owner":key,"confirm":"DELETE ROOM"}),
                &cookie
            )
            .status,
            200
        );
        thread.join().unwrap();
        let mut s = a.lock().unwrap();
        assert!(s.room.messages.is_empty());
        assert_eq!(
            request(&mut s, "/api/send", json!({"text":"late"}), &g).status,
            401
        )
    }
    #[tokio::test]
    async fn http_routes_do_not_trust_role_or_query_tokens() {
        use tower::ServiceExt;
        let (_d, s, _, _) = setup();
        let app = App {
            store: Arc::new(Mutex::new(s)),
            proxy: None,
        };
        let r = router(app);
        let o = r
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/state")
                    .header("x-role", "owner")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(o.status(), 401);
        let o = r
            .oneshot(
                axum::http::Request::builder()
                    .uri("/?owner=secret")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(o.status(), 400)
    }
}

#[cfg(test)]
mod recovery_stages {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;
    fn recover_at(stage: u8) {
        let d = TempDir::new().unwrap();
        initialize(d.path(), "https://room.test", "Owner").unwrap();
        let mut s = Store::open(d.path()).unwrap();
        s.room.messages.push(core::Message {
            sealed: None,
            id: core::token(),
            slot: 0,
            created: 1,
            text: "old".into(),
            image: None,
        });
        let raw = serde_json::to_vec(&s.room).unwrap();
        let p = core::seal(&raw, &s.key, &s.room.epoch).unwrap();
        insert(s.db.as_mut().unwrap(), &s.room.epoch, &p).unwrap();
        let room = Room::new("Owner");
        let key = core::token();
        let j = ResetJournal {
            key: key.clone(),
            epoch: room.epoch.clone(),
            payload: core::seal(&serde_json::to_vec(&room).unwrap(), &key, &room.epoch).unwrap(),
            name: "Owner".into(),
        };
        private_write(
            &d.path().join("reset.pending"),
            &serde_json::to_vec(&j).unwrap(),
        )
        .unwrap();
        drop(s);
        for n in ["room.db", "room.db-wal", "room.db-shm"] {
            remove_if_exists(&d.path().join(n)).unwrap()
        }
        if stage >= 2 {
            private_write(&d.path().join("room.key"), key.as_bytes()).unwrap()
        }
        if stage >= 3 {
            let mut db = connect(d.path()).unwrap();
            insert(&mut db, &j.epoch, &j.payload).unwrap()
        }
        let restored = Store::open(d.path()).unwrap();
        assert_eq!(restored.room.epoch, room.epoch);
        assert!(restored.room.messages.is_empty());
        assert!(!d.path().join("reset.pending").exists());
    }
    #[test]
    fn recover_after_old_db_unlinked() {
        recover_at(1)
    }
    #[test]
    fn recover_after_new_key_written() {
        recover_at(2)
    }
    #[test]
    fn recover_after_new_db_committed() {
        recover_at(3)
    }
    #[test]
    fn simultaneous_invite_redemption_is_atomic() {
        let d = TempDir::new().unwrap();
        let key = initialize(d.path(), "https://room.test", "Owner")
            .unwrap()
            .split("#key=")
            .nth(1)
            .unwrap()
            .to_string();
        let mut s = Store::open(d.path()).unwrap();
        let mk = |path: &str, body: serde_json::Value, cookie: String| Input {
            method: "POST".into(),
            path: path.into(),
            body: serde_json::to_vec(&body).unwrap(),
            cookie,
            origin: "https://room.test".into(),
            ip: "192.0.2.9".into(),
            agent: "test".into(),
        };
        let root = s
            .request(mk("/api/auth", json!({"owner":key}), String::new()), 1)
            .cookie
            .unwrap();
        let issued = s.request(mk("/api/owner/invite", json!({"slot":1}), root), 1);
        let v: serde_json::Value = serde_json::from_slice(&issued.body).unwrap();
        let token = v["link"]
            .as_str()
            .unwrap()
            .split("#k=")
            .nth(1)
            .unwrap()
            .to_string();
        let a = Arc::new(Mutex::new(s));
        let mut threads = Vec::new();
        for _ in 0..2 {
            let store = a.clone();
            let i = mk("/api/auth", json!({"invite":token}), String::new());
            threads.push(std::thread::spawn(move || {
                store.lock().unwrap().request(i, 2).status
            }));
        }
        let mut codes = threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect::<Vec<_>>();
        codes.sort();
        assert_eq!(codes, vec![200, 401]);
        assert_eq!(
            a.lock()
                .unwrap()
                .room
                .sessions
                .iter()
                .filter(|x| x.slot == 1)
                .count(),
            1
        )
    }
    #[tokio::test]
    async fn arbitrary_forwarded_headers_cannot_spoof_ip() {
        use tower::ServiceExt;
        let d = TempDir::new().unwrap();
        let key = initialize(d.path(), "https://room.test", "Owner")
            .unwrap()
            .split("#key=")
            .nth(1)
            .unwrap()
            .to_string();
        let app = App {
            store: Arc::new(Mutex::new(Store::open(d.path()).unwrap())),
            proxy: None,
        };
        let r = router(app.clone());
        let out = r
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/auth")
                    .header("origin", "https://room.test")
                    .header("x-real-ip", "203.0.113.8")
                    .header("cf-connecting-ip", "203.0.113.8")
                    .body(axum::body::Body::from(
                        serde_json::to_vec(&json!({"owner":key})).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(out.status(), 200);
        assert_eq!(app.store.lock().unwrap().room.sessions[0].ip, "127.0.0.1")
    }
}

/// Offline operator recovery: server lock must be released first.
/// Revokes every device/grant because a stolen owner capability may have minted guests.
pub fn rotate_owner(dir: &Path) -> Result<(), String> {
    let mut store = Store::open(dir)?;
    let key = core::token();
    core::recover_owner(&mut store.room)?;
    let payload = core::seal(
        &serde_json::to_vec(&store.room).map_err(|_| "serialize")?,
        &store.key,
        &store.room.epoch,
    )?;
    let epoch = store.room.epoch.clone();
    insert(store.db.as_mut().unwrap(), &epoch, &payload)?;
    store.control.root_hash = core::hash(&key);
    store.control.name = store.room.members[0].name.clone();
    private_write(
        &dir.join("control.json"),
        &serde_json::to_vec(&store.control).unwrap(),
    )
    .map_err(|_| "control rotate")?;
    private_write(
        &dir.join("owner-link.txt"),
        format!("{}/host#key={key}", store.control.origin).as_bytes(),
    )
    .map_err(|_| "link rotate")?;
    Ok(())
}
#[cfg(test)]
mod owner_rotation_test {
    use super::*;
    #[test]
    fn rotation_retains_history_and_revokes_capabilities() {
        let dir = tempfile::TempDir::new().unwrap();
        let old = initialize(dir.path(), "https://room.test", "Owner").unwrap();
        let mut s = Store::open(dir.path()).unwrap();
        s.room.messages.push(core::Message {
            sealed: None,
            id: core::token(),
            slot: 0,
            created: 1,
            text: "history".into(),
            image: None,
        });
        let p = core::seal(&serde_json::to_vec(&s.room).unwrap(), &s.key, &s.room.epoch).unwrap();
        let epoch = s.room.epoch.clone();
        insert(s.db.as_mut().unwrap(), &epoch, &p).unwrap();
        drop(s);
        rotate_owner(dir.path()).unwrap();
        let new = fs::read_to_string(dir.path().join("owner-link.txt")).unwrap();
        assert_ne!(old, new);
        let s = Store::open(dir.path()).unwrap();
        assert_eq!(s.room.messages[0].text, "history");
        assert!(s.room.sessions.is_empty());
        assert!(s.room.invites.is_empty());
        assert_ne!(
            s.control.root_hash,
            core::hash(old.split("#key=").nth(1).unwrap())
        );
    }
}
