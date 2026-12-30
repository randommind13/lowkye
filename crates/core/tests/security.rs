use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use lowkye_core::*;
use serde_json::{json, Value};
use std::io::Cursor;

#[test]
fn rust_frontend_assets_are_public_but_carry_no_authority() {
    let mut rig = Rig::new();
    for (path, mime) in [
        ("/ui.js", "text/javascript"),
        ("/bridge.mjs", "text/javascript"),
        ("/lowkye_ui_bg.wasm", "application/wasm"),
    ] {
        let response = rig.call("GET", path, json!({}), "");
        assert_eq!(response.status, 200);
        assert!(response.content_type.starts_with(mime));
        assert!(!response
            .body
            .windows(rig.key.len())
            .any(|chunk| chunk == rig.key.as_bytes()));
        if path.ends_with(".wasm") {
            assert!(response.body.starts_with(b"\0asm"));
        }
    }
    let csp = security_headers()
        .into_iter()
        .find(|(key, _)| *key == "Content-Security-Policy")
        .unwrap()
        .1;
    assert!(csp.contains("'wasm-unsafe-eval'"));
    assert!(!csp.contains("'unsafe-eval'"));
    assert!(!csp.contains("'unsafe-inline'"));
    assert_eq!(rig.call("GET", "/api/state", json!({}), "").status, 401);
}

struct Rig {
    room: Room,
    c: Config,
    key: String,
    owner: String,
    now: i64,
}
impl Rig {
    fn new() -> Self {
        let key = token();
        let c = Config::native("https://room.test".into(), hash(&key));
        let mut r = Self {
            room: Room::new("Owner"),
            c,
            key,
            owner: String::new(),
            now: 1000,
        };
        let o = r.call("POST", "/api/auth", json!({"owner":r.key}), "");
        assert_eq!(o.status, 200);
        r.owner = o.cookie.unwrap().split(';').next().unwrap().into();
        r
    }
    fn call(&mut self, method: &str, path: &str, b: Value, cookie: &str) -> Output {
        execute(
            &mut self.room,
            &Input {
                method: method.into(),
                path: path.into(),
                origin: self.c.origin.clone(),
                cookie: cookie.into(),
                body: serde_json::to_vec(&b).unwrap(),
                ip: "192.0.2.1".into(),
                agent: "test".into(),
            },
            &self.c,
            self.now,
        )
    }
    fn own(&mut self, path: &str, b: Value) -> Output {
        self.call("POST", path, b, &self.owner.clone())
    }
    fn invite(&mut self, slot: u8) -> String {
        let o = self.own("/api/owner/invite", json!({"slot":slot}));
        assert_eq!(o.status, 201);
        let j: Value = serde_json::from_slice(&o.body).unwrap();
        j["link"]
            .as_str()
            .unwrap()
            .split("#k=")
            .nth(1)
            .unwrap()
            .into()
    }
    fn login(&mut self, t: &str) -> String {
        let o = self.call("POST", "/api/auth", json!({"invite":t}), "");
        assert_eq!(o.status, 200);
        o.cookie.unwrap().split(';').next().unwrap().into()
    }
    fn get(&mut self, c: &str) -> Output {
        self.call("GET", "/api/state", json!({}), c)
    }
}
#[test]
fn anonymous_cannot_read_or_write() {
    let mut r = Rig::new();
    for path in ["/api/state", "/api/export", "/api/media/nope"] {
        assert_eq!(r.call("GET", path, json!({}), "").status, 401)
    }
    assert_eq!(
        r.call("POST", "/api/send", json!({"text":"hi"}), "").status,
        401
    )
}
#[test]
fn origin_and_method_are_enforced() {
    let mut r = Rig::new();
    let i = Input {
        method: "POST".into(),
        path: "/api/owner/reset".into(),
        origin: "https://evil.test".into(),
        cookie: r.owner.clone(),
        body: serde_json::to_vec(&json!({"owner":r.key,"confirm":"DELETE ROOM"})).unwrap(),
        ip: "x".into(),
        agent: "x".into(),
    };
    assert_eq!(execute(&mut r.room, &i, &r.c, r.now).status, 403);
    assert_eq!(
        r.call("DELETE", "/api/owner/reset", json!({}), "").status,
        405
    );
    assert_eq!(
        r.call("GET", "/api/owner/reset", json!({}), &r.owner.clone())
            .status,
        404
    )
}
#[test]
fn only_two_guest_slots() {
    let mut r = Rig::new();
    for n in [0, 3, 4, 999] {
        assert_eq!(r.own("/api/owner/invite", json!({"slot":n})).status, 400)
    }
    assert_eq!(r.room.members.len(), 3)
}
#[test]
fn guest_cannot_become_owner() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    for path in [
        "/api/owner/name",
        "/api/owner/invite",
        "/api/owner/lock",
        "/api/owner/reset",
    ] {
        assert_eq!(r.call("POST",path,json!({"slot":0,"role":"owner","name":"root","owner":r.key,"confirm":"DELETE ROOM"}),&g).status,403)
    }
}
#[test]
fn invite_is_single_use() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let _ = r.login(&t);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":t}), "").status,
        401
    )
}
#[test]
fn get_does_not_consume_invite() {
    let mut r = Rig::new();
    let t = r.invite(1);
    assert_eq!(r.call("GET", "/", json!({}), "").status, 200);
    assert_eq!(r.room.invites.len(), 1);
    r.login(&t);
}
#[test]
fn invalid_and_malformed_tokens_fail() {
    let mut r = Rig::new();
    for t in ["' OR 1=1 --", "root", "", "../../../control.json"] {
        assert_eq!(
            r.call("POST", "/api/auth", json!({"invite":t}), "").status,
            401
        )
    }
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":token()}), "")
            .status,
        401
    )
}
#[test]
fn late_redemption_does_not_extend_access() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let until = r.room.members[1].until;
    r.now = until - 1;
    let g = r.login(&t);
    assert_eq!(
        r.room.sessions.iter().find(|x| x.slot == 1).unwrap().until,
        until
    );
    r.now = until;
    assert_eq!(r.get(&g).status, 401)
}
#[test]
fn expired_invite_fails() {
    let mut r = Rig::new();
    let t = r.invite(1);
    r.now += 86400;
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":t}), "").status,
        401
    )
}
#[test]
fn renewal_revokes_old_link_and_session() {
    let mut r = Rig::new();
    let old = r.invite(1);
    let g = r.login(&old);
    let new = r.invite(1);
    assert_eq!(r.get(&g).status, 401);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":old}), "")
            .status,
        401
    );
    r.login(&new);
}
#[test]
fn additional_device_has_same_deadline_and_cap() {
    let mut r = Rig::new();
    let t = r.invite(1);
    r.login(&t);
    let until = r.room.members[1].until;
    r.now += 100;
    let out = r.own("/api/owner/invite", json!({"slot":1,"device":true}));
    assert_eq!(out.status, 201);
    let v: Value = serde_json::from_slice(&out.body).unwrap();
    assert_eq!(v["until"], until);
    assert_eq!(
        r.own("/api/owner/invite", json!({"slot":1,"device":true}))
            .status,
        409
    )
}
#[test]
fn guest_cannot_revoke_other_guest() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let a = r.login(&t);
    let t2 = r.invite(2);
    let b = r.login(&t2);
    let digest = r
        .room
        .sessions
        .iter()
        .find(|x| x.slot == 1)
        .unwrap()
        .digest
        .clone();
    assert_eq!(
        r.call("POST", "/api/revoke", json!({"id":digest}), &b)
            .status,
        403
    );
    assert_eq!(r.get(&a).status, 200)
}
#[test]
fn owner_can_revoke_guest_session() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    let id = r
        .room
        .sessions
        .iter()
        .find(|x| x.slot == 1)
        .unwrap()
        .digest
        .clone();
    assert_eq!(r.own("/api/revoke", json!({"id":id})).status, 200);
    assert_eq!(r.get(&g).status, 401)
}
#[test]
fn locking_revokes_all_access() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    r.own("/api/owner/lock", json!({"slot":1}));
    assert_eq!(r.get(&g).status, 401);
    assert!(r.room.invites.iter().all(|x| x.slot != 1))
}
#[test]
fn rename_preserves_ids_and_history() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    r.call("POST", "/api/send", json!({"text":"old history"}), &g);
    r.own("/api/owner/name", json!({"slot":1,"name":"new name"}));
    let o = r.get(&g);
    let v: Value = serde_json::from_slice(&o.body).unwrap();
    assert_eq!(v["messages"][0]["slot"], 1);
    assert_eq!(v["messages"][0]["name"], "new name");
    assert_eq!(v["messages"][0]["text"], "old history")
}
#[test]
fn text_sql_and_commands_are_inert() {
    let mut r = Rig::new();
    let payload = "<script>alert(1)</script>'; DROP TABLE snapshot; -- /bin/sh";
    assert_eq!(r.own("/api/send", json!({"text":payload})).status, 201);
    assert_eq!(r.room.messages[0].text, payload)
}
#[test]
fn malformed_names_and_text_are_rejected() {
    let mut r = Rig::new();
    for n in ["", "x\u{202e}abc", "a\ncmd"] {
        assert_eq!(
            r.own("/api/owner/name", json!({"slot":0,"name":n})).status,
            400
        )
    }
    assert_eq!(
        r.own("/api/send", json!({"text":"x".repeat(2001)})).status,
        400
    )
}
#[test]
fn burst_limit_is_per_identity() {
    let mut r = Rig::new();
    for _ in 0..5 {
        assert_eq!(r.own("/api/send", json!({"text":"hi"})).status, 201)
    }
    assert_eq!(r.own("/api/send", json!({"text":"six"})).status, 429);
    r.now += 10;
    assert_eq!(r.own("/api/send", json!({"text":"next"})).status, 201)
}
#[test]
fn invalid_attempts_are_throttled() {
    let mut r = Rig::new();
    for _ in 0..9 {
        assert_eq!(
            r.call("POST", "/api/auth", json!({"invite":token()}), "")
                .status,
            401
        )
    }
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":token()}), "")
            .status,
        429
    )
}
#[test]
fn valid_png_is_reencoded_and_metadata_not_retained() {
    let mut r = Rig::new();
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes
        .get_mut()
        .extend_from_slice(b"<script>TRACKING_METADATA</script>");
    let o = r.own("/api/send", json!({"image":B64.encode(bytes.into_inner())}));
    assert_eq!(o.status, 201);
    let m = &r.room.messages[0];
    let data = B64.decode(m.image.as_ref().unwrap()).unwrap();
    assert_eq!(&data[..2], &[0xff, 0xd8]);
    assert!(!String::from_utf8_lossy(&data).contains("TRACKING_METADATA"));
    let path = format!("/api/media/{}", m.id);
    let owner = r.owner.clone();
    assert_eq!(
        r.call("GET", &path, json!({}), &owner).content_type,
        "image/jpeg"
    );
    assert_eq!(r.call("GET", &path, json!({}), "").status, 401)
}
#[test]
fn svg_html_and_gif_are_rejected() {
    for raw in [
        b"<svg onload='alert(1)'/>".as_slice(),
        b"<html>evil</html>".as_slice(),
        b"GIF89a\x01\0\x01\0".as_slice(),
    ] {
        let mut r = Rig::new();
        assert_eq!(
            r.own("/api/send", json!({"image":B64.encode(raw)})).status,
            400
        );
        assert!(r.room.messages.is_empty())
    }
}
#[test]
fn oversized_input_rejected() {
    let mut r = Rig::new();
    r.c.max_image = 10;
    assert_eq!(
        r.own("/api/send", json!({"image":B64.encode([0u8;11])}))
            .status,
        400
    )
}
#[test]
fn quota_does_not_commit_message() {
    let mut r = Rig::new();
    r.c.max_state = serde_json::to_vec(&r.room).unwrap().len() + 100;
    let o = r.own("/api/send", json!({"text":"a".repeat(2000)}));
    assert_eq!(o.status, 507);
    assert!(r.room.messages.is_empty())
}
#[test]
fn reset_requires_fresh_proof_and_confirmation() {
    let mut r = Rig::new();
    for b in [
        json!({"confirm":"DELETE ROOM"}),
        json!({"owner":r.key,"confirm":"yes"}),
        json!({"owner":token(),"confirm":"DELETE ROOM"}),
    ] {
        let e = r.room.epoch.clone();
        assert_eq!(r.own("/api/owner/reset", b).status, 403);
        assert_eq!(r.room.epoch, e)
    }
}
#[test]
fn reset_clears_room_and_preserves_pinned_host_sessions() {
    let mut r = Rig::new();
    r.own("/api/owner/name", json!({"slot":0,"name":"Owner"}));
    let t = r.invite(1);
    let g = r.login(&t);
    r.own("/api/send", json!({"text":"secret"}));
    let old_epoch = r.room.epoch.clone();
    let old_root = r.owner.clone();
    let o = r.own(
        "/api/owner/reset",
        json!({"owner":r.key,"confirm":"DELETE ROOM"}),
    );
    assert_eq!(o.status, 200);
    assert!(o.reset);
    assert_ne!(r.room.epoch, old_epoch);
    assert!(r.room.messages.is_empty());
    assert!(r.room.events.is_empty());
    assert!(r.room.invites.is_empty());
    assert_eq!(r.room.members[0].name, "Owner");
    assert_eq!(r.room.members[1].until, 0);
    assert_eq!(r.get(&g).status, 401);
    assert_eq!(r.get(&old_root).status, 200)
}
#[test]
fn logout_revokes_session() {
    let mut r = Rig::new();
    let owner = r.owner.clone();
    assert_eq!(r.call("POST", "/api/logout", json!({}), &owner).status, 200);
    assert_eq!(r.get(&owner).status, 401)
}
#[test]
fn session_digest_is_not_a_bearer_token() {
    let mut r = Rig::new();
    let fake = format!("__Host-lk={}", r.room.sessions[0].digest);
    assert_eq!(r.get(&fake).status, 401)
}
#[test]
fn token_and_encryption_roundtrip() {
    let key = token();
    let c = seal(b"secret content", &key, "epoch1").unwrap();
    assert_ne!(c, b"secret content");
    assert_eq!(open(&c, &key, "epoch1").unwrap(), b"secret content");
    assert!(open(&c, &key, "epoch2").is_err());
    assert!(open(&c, &token(), "epoch1").is_err());
}
#[test]
fn malformed_json_and_oversized_body_fail() {
    let mut r = Rig::new();
    let mut i = Input {
        method: "POST".into(),
        path: "/api/auth".into(),
        origin: r.c.origin.clone(),
        cookie: String::new(),
        body: b"[1,2]".to_vec(),
        ip: "x".into(),
        agent: String::new(),
    };
    assert_eq!(execute(&mut r.room, &i, &r.c, r.now).status, 400);
    i.body = vec![0; 11 * 1024 * 1024];
    assert_eq!(execute(&mut r.room, &i, &r.c, r.now).status, 413)
}
#[test]
fn client_script_uses_text_sinks() {
    assert!(!JS.contains("innerHTML"));
    assert!(JS.contains("textContent"));
    let h = security_headers();
    assert!(h.iter().any(|(k, v)| *k == "Content-Security-Policy"
        && v.contains("script-src 'self' 'wasm-unsafe-eval';")));
    assert!(!HTML.contains("circle"));
}

fn value(o: &Output) -> Value {
    serde_json::from_slice(&o.body).unwrap()
}
fn create_room(r: &mut Rig, count: u64) -> String {
    let o = r.own("/api/rooms", json!({"name":"Private B","guests":count}));
    assert_eq!(o.status, 201);
    value(&o)["id"].as_str().unwrap().into()
}
fn room_invite(r: &mut Rig, id: &str, slot: u8) -> String {
    let o = r.own(
        &format!("/api/r/{id}/owner/invite"),
        json!({"slot":slot,"days":7}),
    );
    assert_eq!(o.status, 201);
    let link = value(&o)["link"].as_str().unwrap().to_string();
    assert!(link.ends_with(&format!("&room={id}")));
    link.split("#k=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .into()
}
#[test]
fn legacy_migration_pins_both_devices_and_cannot_replace_revoked_host() {
    let mut r = Rig::new();
    let second = r
        .call("POST", "/api/auth", json!({"owner":r.key}), "")
        .cookie
        .unwrap();
    r.room.policy_version = 0;
    r.room.owner_lock = None;
    r.now += 90000;
    assert_eq!(r.get(&r.owner.clone()).status, 200);
    assert_eq!(r.get(&second).status, 200);
    assert_eq!(r.room.owner_lock.as_ref().unwrap().len(), 2);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"owner":r.key}), "")
            .status,
        403
    );
    let id = r
        .room
        .sessions
        .iter()
        .rfind(|s| s.slot == 0)
        .unwrap()
        .digest
        .clone();
    assert_eq!(r.own("/api/revoke", json!({"id":id})).status, 200);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"owner":r.key}), "")
            .status,
        403
    );
}
#[test]
fn empty_legacy_owner_set_fails_closed() {
    let mut r = Rig::new();
    r.room.policy_version = 0;
    r.room.sessions.clear();
    assert_eq!(
        r.call("POST", "/api/auth", json!({"owner":r.key}), "")
            .status,
        403
    );
}
#[test]
fn owner_link_cannot_bypass_pins_via_child_auth() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 3);
    assert_eq!(
        r.call(
            "POST",
            &format!("/api/r/{id}/auth"),
            json!({"owner":r.key}),
            ""
        )
        .status,
        403
    );
}
#[test]
fn room_guests_are_isolated_even_when_slots_match() {
    let mut r = Rig::new();
    let a = r.invite(1);
    let ga = r.login(&a);
    let id = create_room(&mut r, 3);
    let b = room_invite(&mut r, &id, 1);
    let o = r.call(
        "POST",
        &format!("/api/r/{id}/auth"),
        json!({"invite":b}),
        "",
    );
    assert_eq!(o.status, 200);
    let gb = o.cookie.unwrap();
    assert_eq!(
        r.call("POST", "/api/send", json!({"text":"ONLY_A"}), &ga)
            .status,
        201
    );
    assert_eq!(
        r.call(
            "POST",
            &format!("/api/r/{id}/send"),
            json!({"text":"ONLY_B"}),
            &gb
        )
        .status,
        201
    );
    assert_eq!(
        r.call("GET", &format!("/api/r/{id}/state"), json!({}), &ga)
            .status,
        401
    );
    assert_eq!(r.get(&gb).status, 401);
    let state = r.call("GET", &format!("/api/r/{id}/state"), json!({}), &gb);
    assert_eq!(value(&state)["messages"][0]["text"], "ONLY_B");
    assert!(value(&state)["sessions"].as_array().unwrap().is_empty());
    assert!(value(&state)["events"].as_array().unwrap().is_empty());
    assert_eq!(r.call("GET", "/api/rooms", json!({}), &gb).status, 403);
    assert_eq!(
        r.call("GET", &format!("/api/r/{id}/export"), json!({}), &gb)
            .status,
        404
    );
    assert_eq!(r.call("GET", "/api/export", json!({}), &ga).status, 404);
}
#[test]
fn seven_day_grants_and_extra_device_need_separate_invitation() {
    let mut r = Rig::new();
    let out = r.own("/api/owner/invite", json!({"slot":1,"days":7}));
    assert_eq!(value(&out)["until"], r.now + 7 * 86400);
    let t = value(&out)["link"]
        .as_str()
        .unwrap()
        .split("#k=")
        .nth(1)
        .unwrap()
        .to_string();
    let g = r.login(&t);
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":t}), "").status,
        401
    );
    let second = r.own("/api/owner/invite", json!({"slot":1,"device":true}));
    assert_eq!(second.status, 201);
    let t = value(&second)["link"]
        .as_str()
        .unwrap()
        .split("#k=")
        .nth(1)
        .unwrap()
        .to_string();
    r.login(&t);
    assert_eq!(
        r.own("/api/owner/invite", json!({"slot":1,"device":true}))
            .status,
        409
    );
    r.now += 3 * 86400;
    assert_eq!(r.get(&g).status, 200);
    r.now += 4 * 86400;
    assert_eq!(r.get(&g).status, 401);
}
#[test]
fn room_capacity_and_invalid_duration_are_checked_server_side() {
    let mut r = Rig::new();
    for count in [0, 4, 99] {
        assert_eq!(
            r.own("/api/rooms", json!({"name":"X","guests":count}))
                .status,
            400
        );
    }
    let id = create_room(&mut r, 3);
    assert_eq!(
        r.own(&format!("/api/r/{id}/owner/invite"), json!({"slot":3}))
            .status,
        201
    );
    assert_eq!(
        r.own(&format!("/api/r/{id}/owner/invite"), json!({"slot":4}))
            .status,
        400
    );
    let previous = r.room.members[1].grant.clone();
    assert_eq!(
        r.own("/api/owner/invite", json!({"slot":1,"days":99}))
            .status,
        400
    );
    assert_eq!(r.room.members[1].grant, previous);
}
#[test]
fn reset_and_destroy_leave_other_rooms_and_host_sessions_intact() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 2);
    r.own("/api/send", json!({"text":"KEEP_MAIN"}));
    r.own(&format!("/api/r/{id}/send"), json!({"text":"ERASE_CHILD"}));
    let t = room_invite(&mut r, &id, 1);
    let o = r.call(
        "POST",
        &format!("/api/r/{id}/auth"),
        json!({"invite":t}),
        "",
    );
    let g = o.cookie.unwrap();
    let key_before = r.room.rooms[&id].key.clone();
    let out = r.own(
        &format!("/api/r/{id}/owner/reset"),
        json!({"owner":r.key,"confirm":"DELETE ROOM"}),
    );
    assert_eq!(out.status, 200);
    assert!(out.reset);
    assert_ne!(key_before, r.room.rooms[&id].key);
    assert_eq!(r.room.messages[0].text, "KEEP_MAIN");
    assert_eq!(
        r.call("GET", &format!("/api/r/{id}/state"), json!({}), &g)
            .status,
        401
    );
    assert_eq!(r.get(&r.owner.clone()).status, 200);
    let destroy = r.own(
        &format!("/api/r/{id}/owner/destroy"),
        json!({"owner":r.key,"confirm":"DESTROY ROOM"}),
    );
    assert_eq!(destroy.status, 200);
    assert!(!r.room.rooms.contains_key(&id));
    assert_eq!(r.room.messages[0].text, "KEEP_MAIN");
    assert_eq!(
        r.call(
            "GET",
            &format!("/api/r/{id}/state"),
            json!({}),
            &r.owner.clone()
        )
        .status,
        404
    );
}
#[test]
fn destroying_main_retains_host_console_and_other_room() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 1);
    let t = r.invite(1);
    let g = r.login(&t);
    let out = r.own(
        "/api/owner/destroy",
        json!({"owner":r.key,"confirm":"DESTROY ROOM"}),
    );
    assert_eq!(out.status, 200);
    assert!(r.room.destroyed);
    assert_eq!(r.get(&g).status, 404);
    assert_eq!(
        r.call(
            "GET",
            &format!("/api/r/{id}/state"),
            json!({}),
            &r.owner.clone()
        )
        .status,
        200
    );
    assert_eq!(
        r.call("GET", "/api/rooms", json!({}), &r.owner.clone())
            .status,
        200
    );
    assert_eq!(r.own("/api/owner/invite", json!({"slot":1})).status, 409);
    create_room(&mut r, 1);
}
#[test]
fn deletion_request_is_only_a_request_and_is_room_scoped() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    let id = create_room(&mut r, 1);
    r.own("/api/send", json!({"text":"KEEP"}));
    for _ in 0..2 {
        assert_eq!(
            r.call("POST", "/api/delete-request", json!({}), &g).status,
            200
        );
    }
    assert_eq!(r.room.delete_requests, vec![1]);
    assert_eq!(r.room.messages.len(), 1);
    let child = r.call(
        "GET",
        &format!("/api/r/{id}/state"),
        json!({}),
        &r.owner.clone(),
    );
    assert!(value(&child)["delete_requests"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/destroy",
            json!({"owner":r.key,"confirm":"DESTROY ROOM"}),
            &g
        )
        .status,
        403
    );
    assert_eq!(r.own("/api/owner/dismiss-request", json!({})).status, 200);
    assert!(r.room.delete_requests.is_empty());
}
#[test]
fn legacy_snapshot_loads_without_new_fields_or_history_loss() {
    let mut r = Rig::new();
    r.own("/api/send", json!({"text":"PRESERVE"}));
    let mut old = serde_json::to_value(&r.room).unwrap();
    for field in [
        "rooms",
        "owner_lock",
        "policy_version",
        "view_epoch",
        "destroyed",
        "title",
        "delete_requests",
    ] {
        old.as_object_mut().unwrap().remove(field);
    }
    r.room = serde_json::from_value(old).unwrap();
    assert_eq!(r.get(&r.owner.clone()).status, 200);
    assert_eq!(r.room.messages[0].text, "PRESERVE");
    assert!(r.room.owner_lock.is_some());
}

#[test]
fn media_is_scoped_and_other_room_cannot_download_it() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 1);
    let t = room_invite(&mut r, &id, 1);
    let out = r.call(
        "POST",
        &format!("/api/r/{id}/auth"),
        json!({"invite":t}),
        "",
    );
    let guest = out.cookie.unwrap();
    // Image content validation is covered separately; this tests media routing
    // against a normalized image already stored by the engine.
    r.room.messages.push(Message {
        sealed: None,
        id: "private-media".into(),
        slot: 0,
        created: r.now,
        text: String::new(),
        image: Some(B64.encode(b"jpeg")),
    });
    assert_eq!(
        r.call("GET", "/api/media/private-media", json!({}), &guest)
            .status,
        401
    );
    assert_eq!(
        r.call(
            "GET",
            &format!("/api/r/{id}/media/private-media"),
            json!({}),
            &guest
        )
        .status,
        404
    );
}
#[test]
fn outer_quota_rolls_back_room_creation_and_room_deletion_needs_proof() {
    let mut r = Rig::new();
    r.c.max_state = serde_json::to_vec(&r.room).unwrap().len() + 40;
    assert_eq!(
        r.own("/api/rooms", json!({"name":"too big","guests":3}))
            .status,
        507
    );
    assert!(r.room.rooms.is_empty());
    r.c.max_state = 16 * 1024 * 1024;
    let id = create_room(&mut r, 1);
    for body in [
        json!({"confirm":"DESTROY ROOM"}),
        json!({"owner":r.key,"confirm":"DELETE ROOM"}),
    ] {
        assert_eq!(
            r.own(&format!("/api/r/{id}/owner/destroy"), body).status,
            403
        );
        assert!(r.room.rooms.contains_key(&id));
    }
}
#[test]
fn offline_recovery_revokes_child_devices_but_preserves_history() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 1);
    let t = room_invite(&mut r, &id, 1);
    let out = r.call(
        "POST",
        &format!("/api/r/{id}/auth"),
        json!({"invite":t}),
        "",
    );
    let g = out.cookie.unwrap();
    r.own(&format!("/api/r/{id}/send"), json!({"text":"HISTORY"}));
    recover_owner(&mut r.room).unwrap();
    assert_eq!(r.get(&r.owner.clone()).status, 401);
    assert_eq!(
        r.call("GET", &format!("/api/r/{id}/state"), json!({}), &g)
            .status,
        401
    );
    let out = r.call("POST", "/api/auth", json!({"owner":r.key}), "");
    r.owner = out.cookie.unwrap();
    let state = r.call(
        "GET",
        &format!("/api/r/{id}/state"),
        json!({}),
        &r.owner.clone(),
    );
    assert_eq!(value(&state)["messages"][0]["text"], "HISTORY");
}

#[test]
fn child_reset_keeps_main_display_generation_and_destroyed_console_can_recover() {
    let mut r = Rig::new();
    let id = create_room(&mut r, 1);
    let before = value(&r.get(&r.owner.clone()))["epoch"].clone();
    r.own(
        &format!("/api/r/{id}/owner/reset"),
        json!({"owner":r.key,"confirm":"DELETE ROOM"}),
    );
    assert_eq!(value(&r.get(&r.owner.clone()))["epoch"], before);
    r.own(
        "/api/owner/destroy",
        json!({"owner":r.key,"confirm":"DESTROY ROOM"}),
    );
    recover_owner(&mut r.room).unwrap();
    let out = r.call("POST", "/api/auth", json!({"owner":r.key}), "");
    assert_eq!(out.status, 200);
    r.owner = out.cookie.unwrap();
    create_room(&mut r, 1);
}

fn presence_for(r: &mut Rig, slot: usize) -> Value {
    let out = r.get(&r.owner.clone());
    assert_eq!(out.status, 200);
    value(&out)["presence"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["slot"] == slot)
        .unwrap()
        .clone()
}
#[test]
fn guest_presence_tracks_invitation_admission_heartbeat_and_disconnect() {
    let mut r = Rig::new();
    assert_eq!(presence_for(&mut r, 1)["status"], "not_invited");
    let t = r.invite(1);
    assert_eq!(presence_for(&mut r, 1)["status"], "not_joined");
    let g = r.login(&t);
    let p = presence_for(&mut r, 1);
    assert_eq!(p["status"], "online");
    assert_eq!(p["joined_at"], 1000);
    assert_eq!(p["online_devices"], 1);
    r.now += 44;
    assert_eq!(presence_for(&mut r, 1)["status"], "online");
    r.now += 1;
    assert_eq!(presence_for(&mut r, 1)["status"], "offline");
    let state = r.get(&g);
    assert_eq!(state.status, 200);
    assert!(value(&state)["presence"].is_null());
    assert_eq!(presence_for(&mut r, 1)["status"], "online");
    assert_eq!(presence_for(&mut r, 1)["last_seen"], r.now);
    assert_eq!(r.call("POST", "/api/logout", json!({}), &g).status, 200);
    let p = presence_for(&mut r, 1);
    assert_eq!(p["status"], "offline");
    assert_eq!(p["joined"], true);
    assert_eq!(p["devices"], 0);
}
#[test]
fn heartbeat_is_throttled_and_host_polling_does_not_mark_guest_online() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    r.now += 14;
    r.get(&g);
    assert_eq!(presence_for(&mut r, 1)["last_seen"], 1000);
    r.now += 1;
    r.get(&g);
    assert_eq!(presence_for(&mut r, 1)["last_seen"], 1015);
    r.now += 45;
    assert_eq!(presence_for(&mut r, 1)["status"], "offline");
    r.now += 10;
    assert_eq!(presence_for(&mut r, 1)["status"], "offline");
}
#[test]
fn guest_presence_aggregates_two_devices_and_excludes_revoked_sessions() {
    let mut r = Rig::new();
    let t = r.invite(1);
    r.login(&t);
    let out = r.own("/api/owner/invite", json!({"slot":1,"device":true}));
    let t = value(&out)["link"]
        .as_str()
        .unwrap()
        .split("#k=")
        .nth(1)
        .unwrap()
        .to_string();
    r.now += 10;
    r.login(&t);
    assert_eq!(presence_for(&mut r, 1)["online_devices"], 2);
    r.now += 35;
    assert_eq!(presence_for(&mut r, 1)["online_devices"], 1);
    let id = r
        .room
        .sessions
        .iter()
        .filter(|s| s.slot == 1)
        .max_by_key(|s| s.created)
        .unwrap()
        .digest
        .clone();
    r.own("/api/revoke", json!({"id":id}));
    assert_eq!(presence_for(&mut r, 1)["status"], "offline");
}
#[test]
fn new_grant_reset_lock_and_expiry_have_clear_presence_states() {
    let mut r = Rig::new();
    let t = r.invite(1);
    r.login(&t);
    r.invite(1);
    let p = presence_for(&mut r, 1);
    assert_eq!(p["status"], "not_joined");
    assert_eq!(p["joined"], false);
    r.own("/api/owner/lock", json!({"slot":1}));
    assert_eq!(presence_for(&mut r, 1)["status"], "locked");
    let t = r.invite(1);
    r.login(&t);
    r.now += 86400;
    assert_eq!(presence_for(&mut r, 1)["status"], "expired");
    r.own(
        "/api/owner/reset",
        json!({"owner":r.key,"confirm":"DELETE ROOM"}),
    );
    let p = presence_for(&mut r, 1);
    assert_eq!(p["status"], "not_invited");
    assert_eq!(p["joined"], false);
    assert!(r.room.guest_joined.is_empty());
}
#[test]
fn guest_presence_is_private_and_scoped_to_its_room() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    let id = create_room(&mut r, 1);
    room_invite(&mut r, &id, 1);
    assert_eq!(presence_for(&mut r, 1)["status"], "online");
    let out = r.call(
        "GET",
        &format!("/api/r/{id}/state"),
        json!({}),
        &r.owner.clone(),
    );
    assert_eq!(value(&out)["presence"][0]["status"], "not_joined");
    assert!(value(&r.get(&g))["presence"].is_null());
    assert_eq!(
        r.call("GET", &format!("/api/r/{id}/state"), json!({}), &g)
            .status,
        401
    );
}
#[test]
fn presence_backfills_old_sessions_and_survives_serialization_without_tokens_changing() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    let mut old = serde_json::to_value(&r.room).unwrap();
    old.as_object_mut().unwrap().remove("guest_joined");
    r.room = serde_json::from_value(old).unwrap();
    assert!(r.room.guest_joined.is_empty());
    assert_eq!(presence_for(&mut r, 1)["joined_at"], 1000);
    assert_eq!(r.get(&g).status, 200);
    r.call("POST", "/api/logout", json!({}), &g);
    r.room = serde_json::from_slice(&serde_json::to_vec(&r.room).unwrap()).unwrap();
    assert_eq!(presence_for(&mut r, 1)["status"], "offline");
}

fn opaque_key() -> Value {
    json!({"v":1,"iv":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([7u8;12]),"ciphertext":base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([3u8;48])})
}
fn crypto_ready(r: &mut Rig) {
    let second = r.call("POST", "/api/auth", json!({"owner":r.key}), "");
    assert_eq!(second.status, 200);
    let cookie = second.cookie.unwrap();
    let id = token();
    let public = B64.encode([1u8; 400]);
    let wrapped = B64.encode([2u8; 384]);
    assert_eq!(
        r.own(
            "/api/owner/crypto/register",
            json!({"public_key":public,"vault_id":id,"wrapped_master":wrapped,"check":opaque_key()})
        )
        .status,
        200
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/crypto/register",
            json!({"public_key":B64.encode([4u8;400])}),
            &cookie
        )
        .status,
        200
    );
    let status = r.call(
        "GET",
        "/api/owner/crypto/status",
        json!({}),
        &r.owner.clone(),
    );
    let state = value(&status);
    let sid = state["session"].as_str().unwrap();
    let (other, entry) = state["vault"]["devices"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(k, _)| k.as_str() != sid)
        .unwrap();
    assert_eq!(r.own("/api/owner/crypto/pair",json!({"session":other,"public_key":entry["public_key"],"vault_id":id,"wrapped_master":wrapped})).status,200);
    let enabled = r.own(
        "/api/owner/e2ee/enable",
        json!({"confirm":"ENABLE E2EE","vault_id":id,"epoch":token(),"owner":opaque_key()}),
    );
    assert_eq!(enabled.status, 200);
}
#[test]
fn e2ee_enable_requires_two_hosts_and_preserves_legacy_history() {
    let mut r = Rig::new();
    let before = r.room.epoch.clone();
    assert_eq!(
        r.own(
            "/api/owner/e2ee/enable",
            json!({"epoch":token(),"owner":opaque_key()})
        )
        .status,
        409
    );
    assert_eq!(r.room.epoch, before);
    r.own("/api/send", json!({"text":"LEGACY"}));
    let t = r.invite(1);
    let old = r.login(&t);
    crypto_ready(&mut r);
    assert_eq!(r.room.messages[0].text, "LEGACY");
    assert!(r.room.messages[0].sealed.is_none());
    assert_eq!(r.get(&old).status, 401);
    assert_eq!(r.own("/api/send", json!({"text":"PLAINTEXT"})).status, 400);
    assert_eq!(r.own("/api/send", json!({"image":"abc"})).status, 400);
    assert_eq!(r.own("/api/owner/invite", json!({"slot":1})).status, 409);
}
#[test]
fn e2ee_server_stores_only_opaque_content_and_rejects_duplicate_nonces_and_wrong_epochs() {
    let mut r = Rig::new();
    crypto_ready(&mut r);
    let s = value(&r.get(&r.owner.clone()));
    let epoch = s["crypto"]["current_epoch"].clone();
    let body = json!({"id":token(),"sealed":{"epoch":epoch,"text":opaque_key(),"image_iv":null}});
    assert_eq!(r.own("/api/send", body).status, 201);
    assert_eq!(r.room.messages[0].text, "");
    assert!(r.room.messages[0].sealed.is_some());
    assert_eq!(
        r.own(
            "/api/send",
            json!({"id":token(),"sealed":{"epoch":epoch,"text":opaque_key(),"image_iv":null}})
        )
        .status,
        409
    );
    assert_eq!(
        r.own(
            "/api/send",
            json!({"id":token(),"sealed":{"epoch":token(),"text":opaque_key(),"image_iv":null}})
        )
        .status,
        400
    );
    let mut bad = opaque_key();
    bad["iv"] = json!("bad");
    assert_eq!(
        r.own(
            "/api/send",
            json!({"id":token(),"sealed":{"epoch":epoch,"text":bad,"image_iv":null}})
        )
        .status,
        400
    );
}
#[test]
fn e2ee_membership_change_blocks_writes_until_rekey_and_reset_cannot_downgrade() {
    let mut r = Rig::new();
    crypto_ready(&mut r);
    let issued = r.own("/api/owner/invite", json!({"slot":1,"e2ee":true}));
    assert_eq!(issued.status, 201);
    let s = value(&r.get(&r.owner.clone()));
    assert_eq!(s["crypto"]["needs_rekey"], true);
    assert_eq!(r.own("/api/send",json!({"id":token(),"sealed":{"epoch":s["crypto"]["current_epoch"],"text":opaque_key(),"image_iv":null}})).status,409);
    let t = value(&issued)["link"]
        .as_str()
        .unwrap()
        .split("#k=")
        .nth(1)
        .unwrap()
        .to_string();
    assert_eq!(
        r.call("POST", "/api/auth", json!({"invite":t}), "").status,
        409
    );
    assert_eq!(r.room.invites.len(), 1);
    let previous = value(&r.call(
        "GET",
        "/api/owner/crypto/status",
        json!({}),
        &r.owner.clone(),
    ))["vault"]
        .clone();
    assert_eq!(
        r.own(
            "/api/owner/reset",
            json!({"owner":r.key,"confirm":"DELETE ROOM"})
        )
        .status,
        200
    );
    let current = value(&r.call(
        "GET",
        "/api/owner/crypto/status",
        json!({}),
        &r.owner.clone(),
    ))["vault"]
        .clone();
    assert_eq!(previous, current);
    assert_eq!(
        r.own("/api/send", json!({"text":"NO FALLBACK"})).status,
        409
    );
    assert_eq!(value(&r.get(&r.owner.clone()))["crypto"]["required"], true);
}
#[test]
fn guest_cannot_access_host_crypto_registry_and_host_key_replacement_fails_closed() {
    let mut r = Rig::new();
    let t = r.invite(1);
    let g = r.login(&t);
    assert_eq!(
        r.call("GET", "/api/owner/crypto/status", json!({}), &g)
            .status,
        403
    );
    assert_eq!(
        r.call(
            "POST",
            "/api/owner/crypto/register",
            json!({"public_key":B64.encode([1u8;400])}),
            &g
        )
        .status,
        403
    );
    crypto_ready(&mut r);
    assert_eq!(
        r.own(
            "/api/owner/crypto/register",
            json!({"public_key":B64.encode([9u8;400])})
        )
        .status,
        409
    );
    let s = value(&r.get(&r.owner.clone()));
    let other = s["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["slot"] == 0 && !x["current"].as_bool().unwrap())
        .unwrap()["id"]
        .clone();
    assert_eq!(r.own("/api/revoke", json!({"id":other})).status, 409);
}

#[test]
fn only_pinned_host_can_change_instance_availability() {
    let mut r = Rig::new();
    let invitation = r.invite(1);
    let guest = r.login(&invitation);
    let endpoint = "/api/owner/availability";
    assert_eq!(
        r.call("POST", endpoint, json!({"paused":true}), "").status,
        403
    );
    assert_eq!(
        r.call("POST", endpoint, json!({"paused":true}), &guest)
            .status,
        403
    );
    assert_eq!(r.own(endpoint, json!({})).status, 400);
    assert!(!r.room.paused);
    assert_eq!(r.own(endpoint, json!({"paused":true})).status, 200);
    assert!(r.room.paused);
    assert_eq!(
        r.call("POST", endpoint, json!({"paused":false}), &guest)
            .status,
        403
    );
    assert!(r.room.paused);
    assert_eq!(r.own(endpoint, json!({"paused":false})).status, 200);
    assert!(!r.room.paused);
}

#[test]
fn pause_blocks_all_guest_rooms_links_and_media_but_preserves_host_recovery() {
    let mut r = Rig::new();
    let child = create_room(&mut r, 1);
    let invite = r.invite(1);
    let guest = r.login(&invite);
    let unused = r.invite(2);
    assert_eq!(
        r.own("/api/send", json!({"text":"KEEP_HISTORY"})).status,
        201
    );
    assert_eq!(
        r.own("/api/owner/availability", json!({"paused":true}))
            .status,
        200
    );
    for (method, path, body) in [
        ("GET", "/api/state".to_owned(), json!({})),
        ("POST", "/api/send".to_owned(), json!({"text":"blocked"})),
        ("GET", "/api/media/not-a-media-id".to_owned(), json!({})),
        ("GET", format!("/api/r/{child}/state"), json!({})),
        ("POST", "/api/auth".to_owned(), json!({"invite":unused})),
    ] {
        let result = r.call(method, &path, body, &guest);
        assert_eq!(result.status, 503);
        assert_eq!(value(&result)["code"], "instance_offline");
    }
    assert_eq!(
        r.own("/api/send", json!({"text":"also blocked"})).status,
        503
    );
    assert_eq!(r.own("/api/owner/invite", json!({"slot":1})).status, 503);
    assert_eq!(
        r.call("GET", "/api/state", json!({}), &r.owner.clone())
            .status,
        200
    );
    assert_eq!(
        r.call(
            "GET",
            "/api/owner/availability",
            json!({}),
            &r.owner.clone()
        )
        .status,
        200
    );
    assert_eq!(r.room.messages.len(), 1);
    assert_eq!(
        r.own("/api/owner/availability", json!({"paused":false}))
            .status,
        200
    );
    assert_eq!(r.call("GET", "/api/state", json!({}), &guest).status, 200);
    assert_eq!(r.room.messages[0].text, "KEEP_HISTORY");
    assert_eq!(r.room.rooms.len(), 1);
}

#[test]
fn offline_flag_survives_serialization_reset_and_destroy() {
    let mut r = Rig::new();
    assert_eq!(
        r.own("/api/owner/availability", json!({"paused":true}))
            .status,
        200
    );
    r.room = serde_json::from_slice(&serde_json::to_vec(&r.room).unwrap()).unwrap();
    assert!(r.room.paused);
    assert_eq!(
        r.own(
            "/api/owner/reset",
            json!({"owner":r.key,"confirm":"DELETE ROOM"})
        )
        .status,
        200
    );
    assert!(r.room.paused);
    assert_eq!(
        r.own(
            "/api/owner/destroy",
            json!({"owner":r.key,"confirm":"DESTROY ROOM"})
        )
        .status,
        200
    );
    assert!(r.room.paused);
    assert_eq!(
        r.own("/api/owner/availability", json!({"paused":false}))
            .status,
        200
    );
    assert!(!r.room.paused);
    let mut legacy = serde_json::to_value(&r.room).unwrap();
    legacy.as_object_mut().unwrap().remove("paused");
    assert!(!serde_json::from_value::<Room>(legacy).unwrap().paused);
}
