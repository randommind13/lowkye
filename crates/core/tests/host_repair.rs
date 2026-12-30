use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use lowkye_core::*;
use serde_json::{json, Value};

struct Rig {
    room: Room,
    config: Config,
    key: String,
    pc: String,
    peer: String,
    now: i64,
}
fn public(n: u8) -> String {
    B64.encode([n; 422])
}
fn value(out: &Output) -> Value {
    serde_json::from_slice(&out.body).unwrap()
}
fn cookie(out: Output) -> String {
    out.cookie
        .expect("cookie required")
        .split(';')
        .next()
        .unwrap()
        .into()
}
fn digest(cookie: &str) -> String {
    hash(cookie.split('=').nth(1).unwrap())
}
impl Rig {
    fn new() -> Self {
        let key = token();
        let config = Config::native("https://room.test".into(), hash(&key));
        let mut r = Self {
            room: Room::new("Host"),
            config,
            key,
            pc: String::new(),
            peer: String::new(),
            now: 1000,
        };
        r.pc = cookie(r.call("POST", "/api/auth", json!({"owner":r.key}), ""));
        r.peer = cookie(r.call("POST", "/api/auth", json!({"owner":r.key}), ""));
        r
    }
    fn call(&mut self, method: &str, path: &str, body: Value, cookie: &str) -> Output {
        execute(
            &mut self.room,
            &Input {
                method: method.into(),
                path: path.into(),
                origin: self.config.origin.clone(),
                cookie: cookie.into(),
                body: serde_json::to_vec(&body).unwrap(),
                ip: "192.0.2.1".into(),
                agent: "Disposable device".into(),
            },
            &self.config,
            self.now,
        )
    }
    fn pc(&mut self, path: &str, body: Value) -> Output {
        self.call("POST", path, body, &self.pc.clone())
    }
    fn start(&mut self) -> String {
        let out = self.pc(
            "/api/owner/host-repair/start",
            json!({"owner":self.key,"public_key":public(1)}),
        );
        assert_eq!(out.status, 201);
        value(&out)["token"].as_str().unwrap().into()
    }
    fn request(&mut self, token: &str) -> String {
        let out = self.call(
            "POST",
            "/api/host-repair/request",
            json!({"token":token,"public_key":public(3)}),
            "",
        );
        assert_eq!(out.status, 200);
        cookie(out)
    }
    fn approval(&self) -> Value {
        let c = self
            .room
            .owner_repair
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap();
        json!({"session":c.session,"public_key":c.public_key})
    }
    fn state(&mut self, cookie: &str) -> u16 {
        self.call("GET", "/api/state", json!({}), cookie).status
    }
}
#[test]
fn repair_requires_pc_proof_and_approval_never_a_third_host() {
    let mut r = Rig::new();
    assert_eq!(
        r.pc(
            "/api/owner/host-repair/start",
            json!({"owner":token(),"public_key":public(1)})
        )
        .status,
        403
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/host-repair/start",
            json!({"owner":r.key,"public_key":public(1)}),
            ""
        )
        .status,
        403
    );
    let link = r.start();
    let candidate = r.request(&link);
    assert_eq!(r.state(&candidate), 401);
    for path in [
        "/api/rooms",
        "/api/owner/crypto/status",
        "/api/owner/host-repair",
    ] {
        assert_eq!(r.call("GET", path, json!({}), &candidate).status, 403);
    }
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/host-repair/approve",
            r.approval(),
            &candidate
        )
        .status,
        403
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/host-repair/approve",
            r.approval(),
            &r.peer.clone()
        )
        .status,
        403
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/host-repair/request",
            json!({"token":link,"public_key":public(4)}),
            ""
        )
        .status,
        409
    );
    let mut changed = r.approval();
    changed["public_key"] = json!(public(4));
    assert_eq!(r.pc("/api/owner/host-repair/approve", changed).status, 409);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        200
    );
    assert_eq!(r.state(&candidate), 200);
    assert_eq!(r.state(&r.pc.clone()), 200);
    assert_eq!(r.state(&r.peer.clone()), 401);
    assert_eq!(r.room.sessions.iter().filter(|s| s.slot == 0).count(), 2);
    assert_eq!(r.room.owner_devices.len(), 2);
    assert_eq!(r.room.owner_lock.as_ref().unwrap().len(), 2);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"owner":r.key}), "")
            .status,
        403
    );
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        403
    );
}
#[test]
fn deleted_host_session_can_be_replaced_without_reopening_owner_link() {
    let mut r = Rig::new();
    let old = digest(&r.peer);
    assert_eq!(r.pc("/api/revoke", json!({"id":old})).status, 200);
    assert_eq!(r.state(&r.peer.clone()), 401);
    let link = r.start();
    let candidate = r.request(&link);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        200
    );
    assert_eq!(r.state(&candidate), 200);
    assert_eq!(r.state(&r.pc.clone()), 200);
    assert_eq!(r.room.sessions.iter().filter(|s| s.slot == 0).count(), 2);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"owner":r.key}), "")
            .status,
        403
    );
}
#[test]
fn pending_repair_survives_serialization_but_expires_and_cancels() {
    let mut r = Rig::new();
    let link = r.start();
    let candidate = r.request(&link);
    r.room = serde_json::from_slice(&serde_json::to_vec(&r.room).unwrap()).unwrap();
    let status = r.call("GET", "/api/host-repair/status", json!({}), &candidate);
    assert_eq!(status.status, 200);
    assert_eq!(value(&status)["approved"], false);
    assert_eq!(
        r.call("GET", "/api/host-repair/status", json!({}), "")
            .status,
        403
    );
    r.now += 301;
    assert_eq!(
        r.call("GET", "/api/host-repair/status", json!({}), &candidate)
            .status,
        404
    );
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", json!({})).status,
        409
    );
    assert_eq!(r.state(&r.peer.clone()), 200);
    let link = r.start();
    assert_eq!(r.pc("/api/owner/host-repair/cancel", json!({})).status, 200);
    assert_eq!(
        r.call(
            "POST",
            "/api/host-repair/request",
            json!({"token":link,"public_key":public(3)}),
            ""
        )
        .status,
        401
    );
}
#[test]
fn e2ee_repair_preserves_vault_pc_wrap_rooms_and_history() {
    let mut r = Rig::new();
    let id = token();
    let pcwrap = B64.encode([5; 384]);
    let oldwrap = B64.encode([6; 384]);
    let check = json!({"v":1,"iv":B64.encode([0;12]),"ciphertext":B64.encode([1;48])});
    assert_eq!(
        r.pc(
            "/api/owner/crypto/register",
            json!({"public_key":public(1),"vault_id":id,"wrapped_master":pcwrap,"check":check})
        )
        .status,
        200
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/crypto/register",
            json!({"public_key":public(2)}),
            &r.peer.clone()
        )
        .status,
        200
    );
    assert_eq!(r.pc("/api/owner/crypto/pair",json!({"session":digest(&r.peer),"public_key":public(2),"vault_id":id,"wrapped_master":oldwrap})).status,200);
    let members = serde_json::to_value(&r.room.members).unwrap();
    let rooms = serde_json::to_value(&r.room.rooms).unwrap();
    let link = r.start();
    let candidate = r.request(&link);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        409
    );
    assert_eq!(r.state(&r.peer.clone()), 200);
    let mut approval = r.approval();
    approval["vault_id"] = json!(id);
    approval["wrapped_master"] = json!(B64.encode([7; 384]));
    assert_eq!(r.pc("/api/owner/host-repair/approve", approval).status, 200);
    let vault = r.room.owner_vault.as_ref().unwrap();
    assert_eq!(vault.id, id);
    assert_eq!(serde_json::to_value(&vault.check).unwrap(), check);
    assert_eq!(
        vault
            .devices
            .get(&digest(&r.pc))
            .unwrap()
            .wrapped_master
            .as_ref()
            .unwrap(),
        &pcwrap
    );
    assert!(!vault.devices.contains_key(&digest(&r.peer)));
    assert!(vault.devices.contains_key(&digest(&candidate)));
    assert_eq!(serde_json::to_value(&r.room.members).unwrap(), members);
    assert_eq!(serde_json::to_value(&r.room.rooms).unwrap(), rooms);
    assert_eq!(r.state(&candidate), 200);
}
#[test]
fn repair_cannot_clone_pc_key_or_replace_pc_cookie() {
    let mut r = Rig::new();
    let link = r.start();
    let out = r.call(
        "POST",
        "/api/host-repair/request",
        json!({"token":link,"public_key":public(3)}),
        &r.pc.clone(),
    );
    assert_eq!(out.status, 409);
    assert!(out.cookie.is_none());
    let out = r.call(
        "POST",
        "/api/host-repair/request",
        json!({"token":link,"public_key":public(1)}),
        "",
    );
    assert_eq!(out.status, 200);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        409
    );
    assert_eq!(r.state(&r.pc.clone()), 200);
    assert_eq!(r.state(&r.peer.clone()), 200);
}
#[test]
fn revoked_approved_candidate_does_not_resume_from_status() {
    let mut r = Rig::new();
    let link = r.start();
    let candidate = r.request(&link);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        200
    );
    let peer_id = r
        .room
        .owner_devices
        .iter()
        .find(|d| d.name == "Host 2")
        .unwrap()
        .id
        .clone();
    assert_eq!(
        r.pc("/api/revoke", json!({"id":digest(&candidate)})).status,
        200
    );
    assert_eq!(
        r.call("GET", "/api/host-repair/status", json!({}), &candidate)
            .status,
        401
    );
    let link = r.start();
    let next = r.request(&link);
    assert_eq!(
        r.pc("/api/owner/host-repair/approve", r.approval()).status,
        200
    );
    assert_eq!(r.room.owner_devices.len(), 2);
    assert!(r
        .room
        .owner_devices
        .iter()
        .any(|d| d.id == peer_id && d.session == digest(&next)));
}
#[test]
fn repair_post_origin_is_enforced_before_any_state_change() {
    let mut r = Rig::new();
    let link = r.start();
    let before = serde_json::to_vec(&r.room).unwrap();
    let out = execute(
        &mut r.room,
        &Input {
            method: "POST".into(),
            path: "/api/host-repair/request".into(),
            origin: "https://other.test".into(),
            cookie: String::new(),
            body: serde_json::to_vec(&json!({"token":link,"public_key":public(3)})).unwrap(),
            ip: "192.0.2.9".into(),
            agent: "Test".into(),
        },
        &r.config,
        r.now,
    );
    assert_eq!(out.status, 403);
    assert!(serde_json::to_vec(&r.room).unwrap() == before);
}

#[test]
fn repair_endpoints_are_global_and_cannot_enroll_room_owners() {
    let mut r = Rig::new();
    for id in ["main", "unknown"] {
        for action in [
            "owner/host-repair/start",
            "owner/host-repair/approve",
            "host-repair/request",
        ] {
            assert_eq!(
                r.pc(
                    &format!("/api/r/{id}/{action}"),
                    json!({"owner":r.key,"public_key":public(1)})
                )
                .status,
                403
            );
        }
    }
    assert!(r.room.owner_repair.is_none());
    assert_eq!(r.room.sessions.iter().filter(|s| s.slot == 0).count(), 2);
}
#[test]
fn legacy_state_defaults_and_reset_preserve_only_trusted_device_records() {
    let mut r = Rig::new();
    let mut legacy = serde_json::to_value(&r.room).unwrap();
    legacy.as_object_mut().unwrap().remove("owner_devices");
    legacy.as_object_mut().unwrap().remove("owner_repair");
    let legacy: Room = serde_json::from_value(legacy).unwrap();
    assert!(legacy.owner_devices.is_empty());
    assert!(legacy.owner_repair.is_none());
    r.start();
    let devices = serde_json::to_value(&r.room.owner_devices).unwrap();
    assert_eq!(
        r.pc(
            "/api/owner/reset",
            json!({"owner":r.key,"confirm":"DELETE ROOM"})
        )
        .status,
        200
    );
    assert!(r.room.owner_repair.is_none());
    assert_eq!(
        serde_json::to_value(&r.room.owner_devices).unwrap(),
        devices
    );
    assert_eq!(r.state(&r.pc.clone()), 200);
}

#[test]
fn handoff_entry_and_worker_prefilter_are_narrowly_scoped() {
    let mut r = Rig::new();
    assert_eq!(
        r.call("GET", "/host/pair/abCD_123", json!({}), "").status,
        200
    );
    for path in [
        "/host/pair/short",
        "/host/pair/123456789",
        "/host/pair/abcd/123",
    ] {
        assert_eq!(r.call("GET", path, json!({}), "").status, 404);
    }
    assert!(is_host_repair_handoff("POST", "/api/host-repair/request"));
    assert!(is_host_repair_handoff("GET", "/api/host-repair/status"));
    assert!(!is_host_repair_handoff("GET", "/api/host-repair/request"));
    assert!(!is_host_repair_handoff("POST", "/api/host-repair/status"));
    assert!(!is_host_repair_handoff(
        "POST",
        "/api/owner/host-repair/approve"
    ));
    assert!(!is_host_repair_handoff("GET", "/api/state"));
}
