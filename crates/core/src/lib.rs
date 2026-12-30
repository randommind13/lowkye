mod e2ee;
mod host_repair;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Cursor};
use subtle::ConstantTimeEq;

pub const HTML: &str = include_str!("../../../web/index.html");
pub const JS: &str = include_str!("../../../web/app.js");
pub const UI_JS: &str = include_str!("../../../web/ui/lowkye_ui.js");
pub const UI_WASM: &[u8] = include_bytes!("../../../web/ui/lowkye_ui_bg.wasm");
pub const BRIDGE_JS: &str = include_str!("../../../web/bridge.mjs");
pub const E2EE_JS: &str = include_str!("../../../web/e2ee.mjs");
pub const IMAGES_JS: &str = include_str!("../../../web/images.mjs");
pub const KEYS_JS: &str = include_str!("../../../web/keys.mjs");
pub const CSS: &str = include_str!("../../../web/style.css");
pub const ICON: &str = include_str!("../../../web/favicon.svg");
pub fn token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    B64.encode(b)
}
pub fn hash(s: &str) -> String {
    B64.encode(Sha256::digest(s.as_bytes()))
}
pub fn valid_token(s: &str) -> bool {
    s.len() == 43 && B64.decode(s).is_ok_and(|x| x.len() == 32)
}
pub fn equal(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}
pub fn seal(plain: &[u8], key: &str, aad: &str) -> Result<Vec<u8>, String> {
    let k = B64.decode(key).map_err(|_| "key")?;
    let cipher = XChaCha20Poly1305::new_from_slice(&k).map_err(|_| "key")?;
    let mut nonce = [0u8; 24];
    OsRng.fill_bytes(&mut nonce);
    let mut out = nonce.to_vec();
    out.extend(
        cipher
            .encrypt(
                XNonce::from_slice(&nonce),
                Payload {
                    msg: plain,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| "encrypt")?,
    );
    Ok(out)
}
pub fn open(ciphertext: &[u8], key: &str, aad: &str) -> Result<Vec<u8>, String> {
    if ciphertext.len() < 40 {
        return Err("ciphertext".into());
    }
    let k = B64.decode(key).map_err(|_| "key")?;
    XChaCha20Poly1305::new_from_slice(&k)
        .map_err(|_| "key")?
        .decrypt(
            XNonce::from_slice(&ciphertext[..24]),
            Payload {
                msg: &ciphertext[24..],
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| "decrypt".into())
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Member {
    pub name: String,
    pub until: i64,
    pub grant: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Session {
    pub digest: String,
    pub slot: usize,
    pub grant: String,
    pub until: i64,
    pub ip: String,
    pub agent: String,
    pub created: i64,
    pub seen: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Invite {
    pub digest: String,
    pub slot: usize,
    pub grant: String,
    pub until: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Message {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<e2ee::SealedMessage>,
    pub id: String,
    pub slot: usize,
    pub created: i64,
    pub text: String,
    pub image: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Event {
    pub slot: usize,
    pub kind: String,
    pub ip: String,
    pub at: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Bucket {
    pub start: i64,
    pub count: u32,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct StoredRoom {
    pub name: String,
    pub key: String,
    pub epoch: String,
    pub cipher: Vec<u8>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Room {
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub owner_vault: Option<e2ee::OwnerVault>,
    #[serde(default)]
    pub crypto: Option<e2ee::RoomCrypto>,
    #[serde(default)]
    pub e2ee_required: bool,
    #[serde(default)]
    pub policy_version: u8,
    #[serde(default)]
    pub view_epoch: Option<String>,
    #[serde(default)]
    pub rooms: BTreeMap<String, StoredRoom>,
    #[serde(default)]
    pub owner_lock: Option<Vec<String>>,
    #[serde(default)]
    pub owner_devices: Vec<host_repair::HostDevice>,
    #[serde(default)]
    pub owner_repair: Option<host_repair::Repair>,
    #[serde(default)]
    pub destroyed: bool,
    #[serde(default = "default_room_name")]
    pub title: String,
    #[serde(default)]
    pub delete_requests: Vec<usize>,
    #[serde(default)]
    pub guest_joined: BTreeMap<usize, i64>,
    pub epoch: String,
    pub members: Vec<Member>,
    pub sessions: Vec<Session>,
    pub invites: Vec<Invite>,
    pub messages: Vec<Message>,
    pub events: Vec<Event>,
    pub rates: BTreeMap<String, Bucket>,
}
fn default_room_name() -> String {
    "Room 1".into()
}
impl Room {
    pub fn new(name: &str) -> Self {
        Self {
            epoch: token(),
            paused: false,
            owner_vault: None,
            crypto: None,
            e2ee_required: false,
            policy_version: 1,
            view_epoch: None,
            rooms: BTreeMap::new(),
            owner_lock: None,
            owner_devices: Vec::new(),
            owner_repair: None,
            destroyed: false,
            title: default_room_name(),
            delete_requests: vec![],
            guest_joined: BTreeMap::new(),
            members: vec![
                Member {
                    name: name.into(),
                    until: i64::MAX,
                    grant: String::new(),
                },
                Member {
                    name: "guest1".into(),
                    until: 0,
                    grant: String::new(),
                },
                Member {
                    name: "guest2".into(),
                    until: 0,
                    grant: String::new(),
                },
            ],
            sessions: vec![],
            invites: vec![],
            messages: vec![],
            events: vec![],
            rates: BTreeMap::new(),
        }
    }
}
pub struct Config {
    pub origin: String,
    pub root_hash: String,
    pub max_state: usize,
    pub max_image: usize,
    pub max_pixels: u64,
    pub wipe_level: String,
}
impl Config {
    pub fn native(origin: String, root_hash: String) -> Self {
        Self {
            origin,
            root_hash,
            max_state: 16 * 1024 * 1024,
            max_image: 5 * 1024 * 1024,
            max_pixels: 16_000_000,
            wipe_level: "native-encrypted-sqlite-replacement".into(),
        }
    }
}
#[derive(Clone)]
pub struct Input {
    pub method: String,
    pub path: String,
    pub origin: String,
    pub cookie: String,
    pub body: Vec<u8>,
    pub ip: String,
    pub agent: String,
}
pub struct Output {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: String,
    pub cookie: Option<String>,
    pub reset: bool,
}
impl Output {
    pub fn json(status: u16, v: Value) -> Self {
        Self {
            status,
            body: serde_json::to_vec(&v).unwrap_or_default(),
            content_type: "application/json; charset=utf-8".into(),
            cookie: None,
            reset: false,
        }
    }
    pub fn error(status: u16, s: &str) -> Self {
        Self::json(status, json!({"error":s}))
    }
    pub fn asset(s: &str, typ: &str) -> Self {
        Self {
            status: 200,
            body: s.as_bytes().to_vec(),
            content_type: typ.into(),
            cookie: None,
            reset: false,
        }
    }
}
/// Only these handoff requests may reach core without an existing session cookie.
pub fn is_host_repair_handoff(method: &str, path: &str) -> bool {
    matches!(
        (method, path),
        ("POST", "/api/host-repair/request") | ("GET", "/api/host-repair/status")
    )
}

pub fn security_headers() -> Vec<(&'static str, &'static str)> {
    vec![("Cache-Control","no-store"),("X-Content-Type-Options","nosniff"),("Referrer-Policy","no-referrer"),("Strict-Transport-Security","max-age=31536000"),("Permissions-Policy","camera=(), microphone=(), geolocation=()"),("Content-Security-Policy","default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'")]
}
fn cookie(t: &str) -> String {
    format!("__Host-lk={t}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=315360000")
}
fn session_token(s: &str) -> &str {
    s.split(';')
        .find_map(|x| x.trim().strip_prefix("__Host-lk="))
        .unwrap_or("")
}
fn event(r: &mut Room, slot: usize, kind: &str, ip: &str, now: i64) {
    r.events.push(Event {
        slot,
        kind: kind.into(),
        ip: ip.chars().take(80).collect(),
        at: now,
    });
    if r.events.len() > 200 {
        r.events.remove(0);
    }
}
fn rate(r: &mut Room, key: String, n: u32, window: i64, now: i64) -> bool {
    r.rates.retain(|_, v| v.start + 900 > now);
    if !r.rates.contains_key(&key) && r.rates.len() >= 2048 {
        return false;
    }
    let b = r.rates.entry(key).or_insert(Bucket {
        start: now,
        count: 0,
    });
    if b.start + window <= now {
        b.start = now;
        b.count = 0
    }
    b.count = b.count.saturating_add(1);
    b.count <= n
}
fn clean(r: &mut Room, now: i64) {
    // Backfill existing legitimate guest sessions without replacing credentials.
    // Keep the first admission after logout, revocation or session expiration.
    for session in &r.sessions {
        if session.slot > 0
            && r.members
                .get(session.slot)
                .is_some_and(|m| m.grant == session.grant)
        {
            r.guest_joined
                .entry(session.slot)
                .or_insert(session.created);
        }
    }
    r.sessions.retain(|s| s.until > now);
    r.invites.retain(|s| s.until > now);
}
const PRESENCE_TTL: i64 = 45;
const HEARTBEAT_INTERVAL: i64 = 15;
fn guest_presence(r: &Room, now: i64) -> Vec<Value> {
    r.members.iter().enumerate().skip(1).map(|(slot, member)| {
        let sessions: Vec<_> = r.sessions.iter().filter(|s| s.slot == slot && s.until > now && member.until > now && s.grant == member.grant).collect();
        let online = sessions.iter().filter(|s| s.seen > now - PRESENCE_TTL).count();
        let joined_at = r.guest_joined.get(&slot);
        let status = if member.until == 0 {
            if member.grant.is_empty() { "not_invited" } else { "locked" }
        } else if member.until <= now { "expired" }
        else if online > 0 { "online" }
        else if joined_at.is_some() { "offline" }
        else { "not_joined" };
        json!({"slot":slot,"name":member.name,"status":status,"joined":joined_at.is_some(),"joined_at":joined_at,"online":status=="online","online_devices":online,"devices":sessions.len(),"last_seen":sessions.iter().map(|s|s.seen).max()})
    }).collect()
}
fn name(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    if s.is_empty()
        || s.chars().count() > 64
        || s.chars().any(|c| {
            c.is_control()
                || ('\u{202a}'..='\u{202e}').contains(&c)
                || ('\u{2066}'..='\u{2069}').contains(&c)
        })
    {
        None
    } else {
        Some(s.into())
    }
}
fn auth(r: &Room, i: &Input, now: i64) -> Option<Session> {
    let t = session_token(&i.cookie);
    if !valid_token(t) {
        return None;
    }
    let h = hash(t);
    r.sessions
        .iter()
        .find(|s| {
            equal(&s.digest, &h)
                && s.until > now
                && ((s.slot == 0
                    && r.owner_lock
                        .as_ref()
                        .is_none_or(|pins| pins.contains(&s.digest)))
                    || (s.slot != 0
                        && r.members[s.slot].until > now
                        && s.grant == r.members[s.slot].grant))
        })
        .cloned()
}
fn image_bytes(data: &str, c: &Config) -> Result<String, String> {
    let raw = B64.decode(data).map_err(|_| "Ảnh không hợp lệ")?;
    if raw.len() > c.max_image {
        return Err("Ảnh vượt giới hạn dung lượng".into());
    }
    let format = image::guess_format(&raw).map_err(|_| "Định dạng ảnh không hợp lệ")?;
    if !matches!(
        format,
        image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP
    ) {
        return Err("Chỉ nhận JPEG, PNG hoặc WebP tĩnh".into());
    }
    // Reject animation chunks before decoding; chunk lengths are bounds-checked.
    if format == image::ImageFormat::Png {
        let mut p = 8;
        while p + 12 <= raw.len() {
            let len = u32::from_be_bytes(raw[p..p + 4].try_into().unwrap()) as usize;
            if &raw[p + 4..p + 8] == b"acTL" {
                return Err("Không nhận ảnh động".into());
            }
            p = p
                .checked_add(len)
                .and_then(|x| x.checked_add(12))
                .ok_or("Ảnh lỗi")?;
        }
    }
    if format == image::ImageFormat::WebP {
        let mut p = 12;
        while p + 8 <= raw.len() {
            let len = u32::from_le_bytes(raw[p + 4..p + 8].try_into().unwrap()) as usize;
            if &raw[p..p + 4] == b"ANIM" || &raw[p..p + 4] == b"ANMF" {
                return Err("Không nhận ảnh động".into());
            }
            p = p
                .checked_add(8)
                .and_then(|x| x.checked_add(len))
                .and_then(|x| x.checked_add(len % 2))
                .ok_or("Ảnh lỗi")?;
        }
    }
    let (w, h) = image::ImageReader::with_format(Cursor::new(&raw), format)
        .into_dimensions()
        .map_err(|_| "Ảnh lỗi")?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > c.max_pixels {
        return Err("Ảnh vượt giới hạn pixel".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(80 * 1024 * 1024);
    let mut reader = image::ImageReader::with_format(Cursor::new(&raw), format);
    reader.limits(limits);
    let img = reader
        .decode()
        .map_err(|_| "Ảnh lỗi")?
        .thumbnail(1280, 1280)
        .to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80)
        .encode_image(&image::DynamicImage::ImageRgb8(img))
        .map_err(|_| "Không xử lý được ảnh")?;
    if out.len() > c.max_image {
        return Err("Ảnh sau xử lý vượt giới hạn".into());
    }
    Ok(B64.encode(out))
}
// Room IDs are capabilities only for routing: every operation still requires a
// session belonging to that room, or a pinned global owner session.
pub fn execute(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    if !i.path.starts_with("/api/") {
        return execute_single(r, i, c, now);
    }
    if !matches!(i.method.as_str(), "GET" | "POST") {
        return Output::error(405, "Method không hỗ trợ");
    }
    if i.method == "POST" && i.origin != c.origin {
        return Output::error(403, "Origin không hợp lệ");
    }
    if i.body.len() > c.max_image * 2 + 8192 {
        return Output::error(413, "Request quá lớn");
    }
    // Backwards-compatible migration pins the EXISTING host sessions, even if
    // their previous 24-hour deadline elapsed. Never admit a replacement via URL.
    if r.policy_version == 0 {
        let owners: Vec<_> = r
            .sessions
            .iter()
            .filter(|s| s.slot == 0)
            .map(|s| s.digest.clone())
            .collect();
        if owners.len() > 2 {
            return Output::error(503, "Cần operator xác minh phiên host");
        }
        r.owner_lock = Some(owners);
        r.policy_version = 1;
        for s in r.sessions.iter_mut().filter(|s| s.slot == 0) {
            s.until = now + 315360000;
        }
    }
    let before = r.clone();
    let out = route(r, i, c, now);
    if serde_json::to_vec(r).map_or(true, |x| x.len() > c.max_state) {
        *r = before;
        return Output::error(507, "Kho đã đầy; thao tác chưa được lưu");
    }
    out
}
/// Offline recovery only: preserve history but revoke every room's grants.
pub fn recover_owner(r: &mut Room) -> Result<(), String> {
    r.sessions.clear();
    r.invites.clear();
    r.owner_lock = None;
    r.owner_devices.clear();
    r.owner_repair = None;
    r.policy_version = 1;
    for m in &mut r.members[1..] {
        m.until = 0;
        m.grant = token();
    }
    for stored in r.rooms.values_mut() {
        let mut child = room_load(stored)?;
        recover_owner(&mut child)?;
        *stored = room_store(&child, token())?;
    }
    Ok(())
}
fn room_load(s: &StoredRoom) -> Result<Room, String> {
    serde_json::from_slice(&open(&s.cipher, &s.key, &s.epoch)?).map_err(|_| "room".into())
}
fn room_store(r: &Room, key: String) -> Result<StoredRoom, String> {
    let raw = serde_json::to_vec(r).map_err(|_| "room")?;
    Ok(StoredRoom {
        name: r.title.clone(),
        key: key.clone(),
        epoch: r.epoch.clone(),
        cipher: seal(&raw, &key, &r.epoch)?,
    })
}
fn route(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    let owner = auth(r, i, now).filter(|s| s.slot == 0);
    let body: Value = serde_json::from_slice(&i.body).unwrap_or(Value::Null);
    if i.path.starts_with("/api/owner/host-repair")
        || matches!(
            i.path.as_str(),
            "/api/host-repair/request" | "/api/host-repair/status"
        )
    {
        return host_repair::api(r, i, c, now);
    }
    if i.path == "/api/owner/availability" {
        if owner.is_none() {
            return Output::error(403, "Chỉ host quản lý trạng thái instance");
        }
        if i.method == "GET" {
            return Output::json(200, json!({"paused":r.paused}));
        }
        if i.method != "POST" {
            return Output::error(405, "Method không hỗ trợ");
        }
        let Some(paused) = body["paused"].as_bool() else {
            return Output::error(400, "Thiếu trạng thái instance");
        };
        r.paused = paused;
        return Output::json(200, json!({"paused":r.paused}));
    }
    if r.paused {
        // Apply the global gate before routing a child room or serving media.
        let writes_content = i.method == "POST"
            && (i.path.ends_with("/send")
                || i.path.ends_with("/owner/invite")
                || i.path == "/api/rooms");
        if owner.is_none() || writes_content {
            return Output::json(
                503,
                json!({"error":"Ứng dụng chat đang tạm dừng.","code":"instance_offline"}),
            );
        }
    }
    if i.path.starts_with("/api/owner/crypto/") {
        let Some(session) = owner else {
            return Output::error(403, "Chỉ host quản lý khóa");
        };
        let before = r.clone();
        let out = e2ee::owner_api(r, i, &session, &body);
        if out.status >= 400 {
            *r = before;
        }
        return out;
    }
    if i.path == "/api/rooms" {
        if owner.is_none() {
            return Output::error(403, "Chỉ host quản lý phòng");
        }
        if i.method == "GET" {
            let mut rooms = vec![];
            if !r.destroyed {
                rooms.push(json!({"id":"main","name":r.title,"guests":r.members.len()-1,"e2ee":r.e2ee_required}));
            }
            for (id, s) in &r.rooms {
                let child = match room_load(s) {
                    Ok(v) => v,
                    Err(_) => return Output::error(503, "Không đọc được phòng"),
                };
                rooms.push(json!({"id":id,"name":s.name,"guests":child.members.len()-1,"e2ee":child.e2ee_required}));
            }
            return Output::json(200, json!({"rooms":rooms}));
        }
        if r.rooms.len() + usize::from(!r.destroyed) >= 10 {
            return Output::error(409, "Tối đa 10 phòng");
        }
        let Some(title) = name(&body["name"]) else {
            return Output::error(400, "Tên phòng không hợp lệ");
        };
        let Some(count @ 1..=3) = body["guests"].as_u64() else {
            return Output::error(400, "Tối đa 4 người: host và 3 guest");
        };
        let mut child = Room::new(&r.members[0].name);
        child.title = title;
        child.e2ee_required = r.owner_vault.is_some() || body["e2ee"] == true;
        child.members.truncate(1);
        for n in 1..=count {
            child.members.push(Member {
                name: format!("guest{n}"),
                until: 0,
                grant: String::new(),
            });
        }
        let stored = match room_store(&child, token()) {
            Ok(v) => v,
            Err(_) => return Output::error(503, "Không tạo được phòng"),
        };
        let id = token();
        r.rooms.insert(id.clone(), stored);
        return Output::json(201, json!({"id":id}));
    }
    if let Some(rest) = i.path.strip_prefix("/api/r/") {
        let Some((id, action)) = rest.split_once('/') else {
            return Output::error(404, "Không tìm thấy");
        };
        if action.starts_with("owner/host-repair") || action.starts_with("host-repair/") {
            return Output::error(403, "Ghép host chỉ dùng endpoint toàn instance");
        }
        if id == "main" {
            let mut local = i.clone();
            local.path = format!("/api/{action}");
            return route(r, &local, c, now);
        }
        let Some(stored) = r.rooms.get(id) else {
            return Output::error(404, "Phòng không khả dụng");
        };
        let mut child = match room_load(stored) {
            Ok(v) => v,
            Err(_) => return Output::error(503, "Không đọc được phòng"),
        };
        let old_key = stored.key.clone();
        let original = serde_json::to_vec(&child).unwrap_or_default();
        // Owner login is global only. Knowing the root link cannot mint a room
        // owner session through the room's guest auth endpoint.
        if owner.is_some() && action == "logout" {
            return route(
                r,
                &Input {
                    path: "/api/logout".into(),
                    ..i.clone()
                },
                c,
                now,
            );
        }
        if owner.is_some()
            && action == "revoke"
            && r.sessions
                .iter()
                .any(|s| s.slot == 0 && body["id"].as_str() == Some(s.digest.as_str()))
        {
            return route(
                r,
                &Input {
                    path: "/api/revoke".into(),
                    ..i.clone()
                },
                c,
                now,
            );
        }
        if action == "auth" && body.get("owner").is_some() {
            return Output::error(403, "Host đã khóa thiết bị");
        }
        if let Some(s) = &owner {
            child.sessions.push(s.clone());
        }
        child.owner_lock = r.owner_lock.clone();
        child.owner_vault = r.owner_vault.clone();
        let mut local = i.clone();
        local.path = format!("/api/{action}");
        let mut out = if action == "owner/destroy" {
            destroy(&mut child, &local, c, now)
        } else {
            execute_single(&mut child, &local, c, now)
        };
        if let Some(s) = &owner {
            if let Some(updated) = child.sessions.iter().find(|x| x.digest == s.digest) {
                if let Some(global) = r.sessions.iter_mut().find(|x| x.digest == s.digest) {
                    *global = updated.clone();
                }
            }
        }
        child.sessions.retain(|s| s.slot != 0);
        child.owner_vault = None;
        if action == "owner/destroy" && out.status == 200 {
            r.rooms.remove(id);
            if r.view_epoch.is_none() {
                r.view_epoch = Some(r.epoch.clone());
            }
            r.epoch = token();
        } else {
            let key = if out.reset { token() } else { old_key };
            let updated = match room_store(&child, key) {
                Ok(v) => v,
                Err(_) => return Output::error(503, "Không lưu được phòng"),
            };
            if out.reset || serde_json::to_vec(&child).unwrap_or_default() != original {
                r.rooms.insert(id.into(), updated);
            }
            if out.reset {
                if r.view_epoch.is_none() {
                    r.view_epoch = Some(r.epoch.clone());
                }
                r.epoch = token();
            }
        }
        if action == "owner/invite" && out.status == 201 {
            if let Ok(mut v) = serde_json::from_slice::<Value>(&out.body) {
                if let Some(link) = v["link"].as_str() {
                    v["link"] = json!(format!("{link}&room={id}"));
                }
                out.body = serde_json::to_vec(&v).unwrap_or_default();
            }
        }
        // Rewrite media to keep authorization scoped to the selected room.
        if action == "state" && out.status == 200 {
            if let Ok(mut v) = serde_json::from_slice::<Value>(&out.body) {
                if owner.is_some() {
                    let mut sessions = v["sessions"].as_array().cloned().unwrap_or_default();
                    sessions.retain(|x| x["slot"] != 0);
                    sessions.extend(r.sessions.iter().filter(|x|x.slot==0 && x.until>now).map(|x|json!({"id":x.digest,"slot":0,"name":r.members[0].name,"ip":x.ip,"agent":x.agent,"created":x.created,"seen":x.seen,"until":x.until,"current":owner.as_ref().is_some_and(|s|s.digest==x.digest)})));
                    v["sessions"] = json!(sessions);
                }
                if let Some(messages) = v["messages"].as_array_mut() {
                    for m in messages {
                        if let Some(url) = m["image"].as_str() {
                            m["image"] = json!(url.replacen("/api/", &format!("/api/r/{id}/"), 1));
                        }
                    }
                }
                out.body = serde_json::to_vec(&v).unwrap_or_default();
            }
        }
        if owner.is_some() && out.status < 400 {
            out.cookie = Some(cookie(session_token(&i.cookie)));
        }
        return out;
    }
    if i.path == "/api/owner/destroy" {
        return destroy(r, i, c, now);
    }
    if r.destroyed && owner.is_none() && !(i.path == "/api/auth" && body.get("owner").is_some()) {
        return Output::error(404, "Phòng không khả dụng");
    }
    if r.destroyed
        && matches!(
            i.path.as_str(),
            "/api/send" | "/api/owner/invite" | "/api/owner/reset"
        )
    {
        return Output::error(409, "Phòng đã hủy; hãy tạo phòng mới");
    }
    let mut out = execute_single(r, i, c, now);
    // Refresh the long-lived cookie for migrated owner sessions without changing
    // its bearer value. Revocation and the pinned set are checked server-side.
    if i.path == "/api/state" && out.status == 200 && owner.is_some() {
        out.cookie = Some(cookie(session_token(&i.cookie)));
    }
    out
}
fn destroy(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    if i.method != "POST" {
        return Output::error(404, "Không tìm thấy");
    }
    if auth(r, i, now).is_none_or(|s| s.slot != 0) {
        return Output::error(403, "Chỉ host hủy phòng");
    }
    let b: Value = serde_json::from_slice(&i.body).unwrap_or(Value::Null);
    let key = b["owner"].as_str().unwrap_or("");
    if b["confirm"] != "DESTROY ROOM" || !valid_token(key) || !equal(&hash(key), &c.root_hash) {
        return Output::error(403, "Cần khóa host và gõ DESTROY ROOM");
    }
    let mut fresh = Room::new(&r.members[0].name);
    fresh.sessions = r.sessions.iter().filter(|s| s.slot == 0).cloned().collect();
    fresh.owner_lock = r.owner_lock.clone();
    fresh.owner_devices = r.owner_devices.clone();
    fresh.owner_vault = r.owner_vault.clone();
    fresh.paused = r.paused;
    fresh.rooms = std::mem::take(&mut r.rooms);
    fresh.destroyed = true;
    *r = fresh;
    let mut out = Output::json(200, json!({"ok":true,"physical_bit_erasure":false}));
    out.reset = true;
    out
}

// All authorization and room mutation is Rust. Adapters persist the candidate atomically.
fn execute_single(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    // Public assets and unauthenticated requests must not clone an entire media snapshot.
    if !matches!(i.method.as_str(), "GET" | "POST") {
        return Output::error(405, "Method không hỗ trợ");
    }
    if !i.path.starts_with("/api/") {
        return handle(r, i, c, now);
    }
    if i.path != "/api/auth" && auth(r, i, now).is_none() {
        return Output::error(401, "Mở link riêng để đăng nhập");
    }
    let before = r.clone();
    let out = handle(r, i, c, now);
    if out.status >= 400 {
        let rates = std::mem::take(&mut r.rates);
        let events = std::mem::take(&mut r.events);
        *r = before;
        r.rates = rates;
        r.events = events;
        return out;
    }
    if serde_json::to_vec(r).map_or(true, |x| x.len() > c.max_state) {
        *r = before;
        return Output::error(507, "Room đã đầy; chủ room cần xóa dữ liệu hoặc tăng quota");
    }
    out
}
fn handle(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    if !matches!(i.method.as_str(), "GET" | "POST") {
        return Output::error(405, "Method không hỗ trợ");
    }
    if i.method == "GET" {
        if i.path.strip_prefix("/host/pair/").is_some_and(|tag| {
            tag.len() == 8
                && tag
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        }) {
            return Output::asset(HTML, "text/html; charset=utf-8");
        }

        match i.path.as_str() {
            "/" | "/host" => return Output::asset(HTML, "text/html; charset=utf-8"),
            "/e2ee.mjs" => return Output::asset(E2EE_JS, "text/javascript; charset=utf-8"),
            "/images.mjs" => return Output::asset(IMAGES_JS, "text/javascript; charset=utf-8"),
            "/keys.mjs" => return Output::asset(KEYS_JS, "text/javascript; charset=utf-8"),
            "/app.js" => return Output::asset(JS, "text/javascript; charset=utf-8"),
            "/ui.js" => return Output::asset(UI_JS, "text/javascript; charset=utf-8"),
            "/bridge.mjs" => return Output::asset(BRIDGE_JS, "text/javascript; charset=utf-8"),
            "/lowkye_ui_bg.wasm" => {
                return Output {
                    status: 200,
                    body: UI_WASM.to_vec(),
                    content_type: "application/wasm".into(),
                    cookie: None,
                    reset: false,
                }
            }
            "/style.css" => return Output::asset(CSS, "text/css; charset=utf-8"),
            "/favicon.svg" => return Output::asset(ICON, "image/svg+xml"),
            "/healthz" => return Output::json(200, json!({"ok":true,"backend":"Rust"})),
            _ => {}
        }
    }
    if !i.path.starts_with("/api/") {
        return Output::error(404, "Không tìm thấy");
    }
    if i.method == "POST" && i.origin != c.origin {
        return Output::error(403, "Origin không hợp lệ");
    }
    if i.body.len() > c.max_image * 2 + 8192 {
        return Output::error(413, "Request quá lớn");
    }
    let b: Value = if i.method == "POST" {
        match serde_json::from_slice::<Value>(&i.body) {
            Ok(x) if x.is_object() => x,
            _ => return Output::error(400, "JSON không hợp lệ"),
        }
    } else {
        json!({})
    };
    clean(r, now);
    if i.path == "/api/auth" && i.method == "POST" {
        if !rate(r, format!("auth:{}", i.ip), 10, 900, now)
            || !rate(r, "auth-all".into(), 100, 60, now)
        {
            return Output::error(429, "Quá nhiều lần thử; hãy chờ");
        }
        let owner = b["owner"].as_str().unwrap_or("");
        let guest = b["invite"].as_str().unwrap_or("");
        let (slot, until, grant, claim) = if valid_token(owner) && equal(&hash(owner), &c.root_hash)
        {
            {
                if r.owner_lock.is_some() {
                    return Output::error(
                        403,
                        "Host đã khóa thiết bị; owner link không cấp thêm phiên",
                    );
                }
                (0, now + 315360000, String::new(), None)
            }
        } else if valid_token(guest) {
            let d = hash(guest);
            match r.invites.iter().position(|x| {
                equal(&x.digest, &d)
                    && x.until > now
                    && x.grant == r.members[x.slot].grant
                    && r.members[x.slot].until > now
            }) {
                Some(p) => {
                    let v = &r.invites[p];
                    (v.slot, v.until, v.grant.clone(), Some(p))
                }
                None => return Output::error(401, "Link đã dùng, hết hạn hoặc không hợp lệ"),
            }
        } else {
            return Output::error(401, "Link không hợp lệ");
        };
        if slot > 0 && e2ee::needs_rekey(r, now) {
            return Output::error(409, "Chờ host cập nhật khóa E2EE trước");
        }
        if r.sessions.iter().filter(|s| s.slot == slot).count() >= 2 {
            return Output::error(409, "Đã đủ hai thiết bị; thu hồi phiên cũ trước");
        }
        if let Some(p) = claim {
            r.invites.remove(p);
        }
        let t = token();
        r.sessions.push(Session {
            digest: hash(&t),
            slot,
            grant,
            until,
            ip: i.ip.clone(),
            agent: i.agent.chars().take(300).collect(),
            created: now,
            seen: now,
        });
        if slot == 0 && r.sessions.iter().filter(|x| x.slot == 0).count() == 2 {
            r.owner_lock = Some(
                r.sessions
                    .iter()
                    .filter(|x| x.slot == 0)
                    .map(|x| x.digest.clone())
                    .collect(),
            );
        }
        if slot > 0 {
            r.guest_joined.entry(slot).or_insert(now);
        }
        event(r, slot, "login", &i.ip, now);
        let mut out = Output::json(
            200,
            json!({"ok":true,"role":if slot==0{"owner"}else{"guest"}}),
        );
        out.cookie = Some(cookie(&t));
        return out;
    }
    let s = match auth(r, i, now) {
        Some(x) => x,
        None => return Output::error(401, "Mở link riêng để đăng nhập"),
    };
    if now - s.seen >= HEARTBEAT_INTERVAL || s.ip != i.ip {
        if let Some(x) = r.sessions.iter_mut().find(|x| x.digest == s.digest) {
            x.seen = now;
            x.ip = i.ip.clone();
            x.agent = i.agent.chars().take(300).collect()
        }
        if s.ip != i.ip {
            event(r, s.slot, "ip_changed", &i.ip, now)
        }
    }
    if i.path.starts_with("/api/owner/") && s.slot != 0 {
        return Output::error(403, "Chỉ chủ room có quyền");
    }
    match (i.method.as_str(), i.path.as_str()) {
        ("GET", "/api/state") => {
            let msgs:Vec<_>=r.messages.iter().rev().take(200).rev().map(|m|json!({"id":m.id,"slot":m.slot,"name":r.members[m.slot].name,"created":m.created,"text":m.text,"sealed":m.sealed,"image":m.image.as_ref().map(|_|format!("/api/media/{}",m.id))})).collect();
            let sessions:Vec<_>=r.sessions.iter().filter(|_|s.slot==0).map(|x|json!({"id":x.digest,"slot":x.slot,"name":r.members[x.slot].name,"ip":x.ip,"agent":x.agent,"created":x.created,"seen":x.seen,"until":x.until,"current":x.digest==s.digest})).collect();
            let ev: Vec<_> = r
                .events
                .iter()
                .rev()
                .filter(|_| s.slot == 0)
                .take(50)
                .collect();
            Output::json(
                200,
                json!({"me":{"slot":s.slot,"name":r.members[s.slot].name,"owner":s.slot==0,"until":s.until,"grant":s.grant},"epoch":r.view_epoch.as_ref().unwrap_or(&r.epoch),"messages":msgs,"sessions":sessions,"events":ev,"members":if s.slot==0{json!(r.members)}else{Value::Null},"presence":if s.slot==0{json!(guest_presence(r,now))}else{Value::Null},"max_image":c.max_image,"wipe_level":c.wipe_level,"room_name":r.title,"delete_requests":if s.slot==0{json!(r.delete_requests)}else{Value::Null},"owner_locked":r.owner_lock.is_some(),"room_destroyed":r.destroyed,"crypto":e2ee::view(r,s.slot,now),"server_time":now}),
            )
        }
        ("POST", "/api/owner/e2ee/enable") => e2ee::room_api(r, &b, "enable", now),
        ("POST", "/api/owner/e2ee/rekey") => e2ee::room_api(r, &b, "rekey", now),
        ("POST", "/api/send") => {
            if r.e2ee_required {
                return e2ee::send(r, &s, &b, c, now);
            }
            let text = b["text"].as_str().unwrap_or("").trim();
            let pic = b["image"].as_str();
            if text.chars().count() > 2000 || (text.is_empty() && pic.is_none()) {
                return Output::error(400, "Tin nhắn cần text hoặc ảnh, tối đa 2.000 ký tự");
            }
            if !rate(r, format!("burst:{}", s.slot), 5, 10, now)
                || !rate(r, format!("send:{}", s.slot), 30, 60, now)
                || !rate(r, "room-send".into(), 60, 60, now)
            {
                return Output::error(429, "Gửi chậm lại một chút");
            }
            let image = if let Some(p) = pic {
                if !rate(r, format!("image:{}", s.slot), 2, 60, now) {
                    return Output::error(429, "Tối đa hai ảnh/phút");
                }
                match image_bytes(p, c) {
                    Ok(x) => Some(x),
                    Err(e) => return Output::error(400, &e),
                }
            } else {
                None
            };
            r.messages.push(Message {
                sealed: None,
                id: token(),
                slot: s.slot,
                created: now,
                text: text.into(),
                image,
            });
            Output::json(201, json!({"ok":true}))
        }
        ("POST", "/api/owner/invite") => {
            if r.e2ee_required && (r.crypto.is_none() || b["e2ee"] != true) {
                return Output::error(409, "Cần giao diện và khóa E2EE mới trước khi cấp link");
            }
            let slot = match b["slot"].as_u64() {
                Some(x) if x > 0 && x < r.members.len() as u64 => x as usize,
                _ => return Output::error(400, "Vị trí khách không hợp lệ"),
            };
            if !rate(r, "issue".into(), 12, 3600, now) {
                return Output::error(429, "Quá nhiều lần cấp link");
            }
            if b["device"].as_bool().unwrap_or(false) {
                if r.members[slot].until <= now {
                    return Output::error(409, "Cần cấp lượt mới trước");
                }
                if r.sessions.iter().filter(|x| x.slot == slot).count()
                    + r.invites.iter().filter(|x| x.slot == slot).count()
                    >= 2
                {
                    return Output::error(409, "Đã đủ link/phiên thiết bị");
                }
            } else {
                r.sessions.retain(|x| x.slot != slot);
                r.invites.retain(|x| x.slot != slot);
                r.members[slot].grant = token();
                r.guest_joined.remove(&slot);
                let days = b["days"].as_i64().unwrap_or(1);
                if !matches!(days, 1 | 3 | 7) {
                    return Output::error(400, "Chỉ cấp link 1, 3 hoặc 7 ngày");
                }
                r.members[slot].until = now + days * 86400;
            }
            let t = token();
            let until = r.members[slot].until;
            r.invites.push(Invite {
                digest: hash(&t),
                slot,
                grant: r.members[slot].grant.clone(),
                until,
            });
            event(r, slot, "invite_issued", &i.ip, now);
            Output::json(
                201,
                json!({"link":format!("{}/#k={}",c.origin,t),"until":until,"slot":slot,"name":r.members[slot].name,"grant":r.members[slot].grant,"e2ee":r.e2ee_required}),
            )
        }
        ("POST", "/api/owner/name") => {
            let slot = match b["slot"].as_u64() {
                Some(x) if x < r.members.len() as u64 => x as usize,
                _ => return Output::error(400, "Vị trí không hợp lệ"),
            };
            let v = match name(&b["name"]) {
                Some(x) => x,
                None => return Output::error(400, "Tên không hợp lệ"),
            };
            r.members[slot].name = v;
            Output::json(200, json!({"ok":true}))
        }
        ("POST", "/api/owner/lock") => {
            let slot = match b["slot"].as_u64() {
                Some(x) if x > 0 && x < r.members.len() as u64 => x as usize,
                _ => return Output::error(400, "Vị trí không hợp lệ"),
            };
            r.members[slot].until = 0;
            r.members[slot].grant = token();
            r.sessions.retain(|x| x.slot != slot);
            r.invites.retain(|x| x.slot != slot);
            event(r, slot, "locked", &i.ip, now);
            Output::json(200, json!({"ok":true}))
        }
        ("POST", "/api/revoke") => {
            if s.slot != 0 {
                return Output::error(403, "Chỉ host quản lý phiên");
            }
            let id = b["id"].as_str().unwrap_or("");
            let pos = r
                .sessions
                .iter()
                .position(|x| x.digest == id && (s.slot == 0 || x.slot == s.slot));
            match pos {
                Some(p) => {
                    let slot = r.sessions[p].slot;
                    if slot == 0 && r.owner_vault.is_some() {
                        return Output::error(409,"Host giữ khóa E2EE; cần operator thực hiện đổi khóa thiết bị trước khi thu hồi");
                    }
                    if slot > 0 && r.e2ee_required {
                        r.members[slot].until = 0;
                        r.members[slot].grant = token();
                        r.sessions.retain(|x| x.slot != slot);
                        r.invites.retain(|x| x.slot != slot);
                    } else {
                        r.sessions.remove(p);
                    }
                    Output::json(200, json!({"ok":true}))
                }
                None => Output::error(404, "Không có phiên này"),
            }
        }
        ("POST", "/api/logout") => {
            r.sessions.retain(|x| x.digest != s.digest);
            let mut o = Output::json(200, json!({"ok":true}));
            o.cookie =
                Some("__Host-lk=; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=0".into());
            o
        }
        ("POST", "/api/delete-request") => {
            if s.slot == 0 {
                return Output::error(400, "Host có thể quản lý trực tiếp");
            }
            if !r.delete_requests.contains(&s.slot) {
                r.delete_requests.push(s.slot);
            }
            Output::json(200, json!({"ok":true}))
        }
        ("POST", "/api/owner/dismiss-request") => {
            r.delete_requests.clear();
            Output::json(200, json!({"ok":true}))
        }
        ("POST", "/api/owner/reset") => {
            let key = b["owner"].as_str().unwrap_or("");
            if b["confirm"] != "DELETE ROOM"
                || !valid_token(key)
                || !equal(&hash(key), &c.root_hash)
            {
                return Output::error(403, "Cần khóa chủ room và gõ DELETE ROOM");
            }
            let mut fresh = Room::new(&r.members[0].name);
            fresh.members = r
                .members
                .iter()
                .map(|m| Member {
                    name: m.name.clone(),
                    until: 0,
                    grant: String::new(),
                })
                .collect();
            fresh.members[0].until = i64::MAX;
            fresh.sessions = r.sessions.iter().filter(|x| x.slot == 0).cloned().collect();
            fresh.owner_lock = r.owner_lock.clone();
            fresh.owner_devices = r.owner_devices.clone();
            fresh.owner_vault = r.owner_vault.clone();
            fresh.paused = r.paused;
            fresh.e2ee_required = r.e2ee_required;
            fresh.rooms = std::mem::take(&mut r.rooms);
            fresh.title = r.title.clone();
            *r = fresh;
            let mut out = Output::json(
                200,
                json!({"ok":true,"wipe_level":c.wipe_level,"physical_bit_erasure":false}),
            );
            out.reset = true;
            out
        }
        _ => {
            if i.method == "GET" && i.path.starts_with("/api/media/") {
                let id = &i.path[11..];
                if let Some(data) = r
                    .messages
                    .iter()
                    .find(|m| m.id == id)
                    .and_then(|m| m.image.as_ref())
                {
                    if let Ok(bytes) = B64.decode(data) {
                        return Output {
                            status: 200,
                            body: bytes,
                            content_type: if r
                                .messages
                                .iter()
                                .any(|m| m.id == id && m.sealed.is_some())
                            {
                                "application/octet-stream"
                            } else {
                                "image/jpeg"
                            }
                            .into(),
                            cookie: None,
                            reset: false,
                        };
                    }
                }
            }
            Output::error(404, "Không tìm thấy")
        }
    }
}
