//! PC-approved replacement of one host slot. Handoff links never grant host access alone.
use super::*;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct HostDevice {
    pub id: String,
    pub name: String,
    pub session: String,
    pub public_key: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Candidate {
    pub session: String,
    pub public_key: String,
    pub ip: String,
    pub agent: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Repair {
    pub token_hash: String,
    pub creator: String,
    pub target: String,
    pub until: i64,
    pub candidate: Option<Candidate>,
    pub approved: bool,
    pub vault: Option<Value>,
}
fn encoded(s: &str, min: usize, max: usize) -> bool {
    s.len() <= (max * 4).div_ceil(3)
        && B64
            .decode(s)
            .is_ok_and(|v| v.len() >= min && v.len() <= max && B64.encode(v) == s)
}
pub(super) fn api(r: &mut Room, i: &Input, c: &Config, now: i64) -> Output {
    if i.body.len() > 8192 {
        return Output::error(413, "Yêu cầu ghép quá lớn");
    }
    let b: Value = serde_json::from_slice(&i.body).unwrap_or(Value::Null);
    let owner = auth(r, i, now).filter(|s| s.slot == 0);
    if r.owner_repair.as_ref().is_some_and(|v| v.until <= now) {
        r.owner_repair = None;
    }
    if i.path == "/api/host-repair/status" && i.method == "GET" {
        let digest = hash(session_token(&i.cookie));
        let Some(repair) = &r.owner_repair else {
            return Output::error(404, "Không có yêu cầu ghép còn hạn");
        };
        if !repair
            .candidate
            .as_ref()
            .is_some_and(|v| equal(&v.session, &digest))
        {
            return Output::error(403, "Không phải thiết bị đang ghép");
        }
        if repair.approved && owner.is_none() {
            return Output::error(401, "Phiên host đã được thu hồi");
        }
        return Output::json(
            200,
            json!({"approved":repair.approved,"until":repair.until,"vault":repair.vault,"request":repair.candidate.as_ref().map(|v|&v.session)}),
        );
    }
    if i.path == "/api/host-repair/request" && i.method == "POST" {
        if !rate(r, format!("host-repair:{}", i.ip), 5, 300, now)
            || !rate(r, "host-repair-all".into(), 30, 300, now)
        {
            return Output::error(429, "Hãy chờ trước khi ghép lại");
        }
        let secret = b["token"].as_str().unwrap_or("");
        let public = b["public_key"].as_str().unwrap_or("");
        if !valid_token(secret) || !encoded(public, 350, 800) {
            return Output::error(400, "Yêu cầu ghép không hợp lệ");
        }
        if r.sessions
            .iter()
            .any(|s| s.slot == 0 && equal(&s.digest, &hash(session_token(&i.cookie))))
        {
            return Output::error(409, "Thiết bị này đã là host");
        }
        let Some(repair) = r.owner_repair.as_mut() else {
            return Output::error(401, "Link ghép đã hết hạn");
        };
        if !equal(&repair.token_hash, &hash(secret)) {
            return Output::error(401, "Link ghép không hợp lệ");
        }
        if repair.candidate.is_some() {
            return Output::error(
                409,
                "Link ghép đã có thiết bị nhận; PC cần cấp link mới nếu nhận nhầm",
            );
        }
        let session = token();
        let request = hash(&session);
        repair.candidate = Some(Candidate {
            session: request.clone(),
            public_key: public.into(),
            ip: i.ip.clone(),
            agent: i.agent.chars().take(300).collect(),
        });
        let mut out = Output::json(
            200,
            json!({"pending":true,"until":repair.until,"vault":repair.vault,"request":request}),
        );
        out.cookie = Some(cookie(&session));
        return out;
    }
    let Some(owner) = owner else {
        return Output::error(403, "Cần host đang đăng nhập để quản lý ghép lại");
    };
    if i.path == "/api/owner/host-repair" && i.method == "GET" {
        let pending = r.owner_repair.as_ref().filter(|v| v.creator == owner.digest).map(|v| json!({"until":v.until,"approved":v.approved,"candidate":v.candidate,"target":v.target,"vault":v.vault}));
        return Output::json(200, json!({"pending":pending,"devices":r.owner_devices}));
    }
    if i.path == "/api/owner/host-repair/start" && i.method == "POST" {
        if !valid_token(b["owner"].as_str().unwrap_or(""))
            || !equal(&hash(b["owner"].as_str().unwrap_or("")), &c.root_hash)
        {
            return Output::error(403, "Cần khóa gốc của host");
        }
        let public = b["public_key"].as_str().unwrap_or("");
        if !encoded(public, 350, 800) {
            return Output::error(400, "Thiếu khóa thiết bị PC");
        }
        let pins = r.owner_lock.clone().unwrap_or_else(|| {
            r.sessions
                .iter()
                .filter(|s| s.slot == 0)
                .map(|s| s.digest.clone())
                .collect()
        });
        if pins.len() > 2 || r.owner_devices.len() > 2 || !pins.contains(&owner.digest) {
            return Output::error(409, "Cần operator kiểm tra danh sách host");
        }
        if let Some(device) = r
            .owner_vault
            .as_ref()
            .and_then(|v| v.devices.get(&owner.digest))
        {
            if device.public_key != public {
                return Output::error(409, "PC không giữ đúng khóa host đã ghép");
            }
        }
        if r.owner_devices.is_empty() {
            r.owner_devices = pins
                .iter()
                .map(|pin| HostDevice {
                    id: token(),
                    name: if *pin == owner.digest {
                        "PC".into()
                    } else {
                        "Host 2".into()
                    },
                    session: pin.clone(),
                    public_key: r
                        .owner_vault
                        .as_ref()
                        .and_then(|v| v.devices.get(pin))
                        .map(|d| d.public_key.clone())
                        .unwrap_or_default(),
                })
                .collect();
        }
        let Some(current) = r
            .owner_devices
            .iter_mut()
            .find(|d| d.session == owner.digest)
        else {
            return Output::error(409, "Không tìm thấy thiết bị PC đã ghim");
        };
        if !current.public_key.is_empty() && current.public_key != public {
            return Output::error(409, "Khóa PC đã thay đổi; cần operator xác minh");
        }
        current.public_key = public.into();
        let target = r
            .owner_devices
            .iter()
            .find(|d| d.session != owner.digest)
            .map(|d| d.id.clone())
            .unwrap_or_else(token);
        let secret = token();
        r.owner_lock = Some(pins);
        r.owner_repair = Some(Repair {
            token_hash: hash(&secret),
            creator: owner.digest.clone(),
            target,
            until: now + 300,
            candidate: None,
            approved: false,
            vault: r
                .owner_vault
                .as_ref()
                .map(|v| json!({"id":v.id,"check":v.check})),
        });
        event(r, 0, "host_repair_started", &i.ip, now);
        return Output::json(201, json!({"token":secret,"until":now+300}));
    }
    if i.path == "/api/owner/host-repair/cancel" && i.method == "POST" {
        if r.owner_repair
            .as_ref()
            .is_some_and(|v| v.creator != owner.digest)
        {
            return Output::error(403, "Chỉ PC tạo yêu cầu được hủy");
        }
        if r.owner_repair.as_ref().is_some_and(|v| v.approved) {
            return Output::error(409, "Yêu cầu đã hoàn tất; phiên host mới đã có hiệu lực");
        }
        r.owner_repair = None;
        return Output::json(200, json!({"ok":true}));
    }
    if i.path == "/api/owner/host-repair/approve" && i.method == "POST" {
        let Some(repair) = r.owner_repair.clone() else {
            return Output::error(409, "Yêu cầu ghép đã hết hạn");
        };
        if repair.creator != owner.digest || repair.approved {
            return Output::error(403, "Không được phê duyệt yêu cầu này");
        }
        let Some(candidate) = repair.candidate else {
            return Output::error(409, "Host 2 chưa yêu cầu ghép");
        };
        if b["session"] != candidate.session || b["public_key"] != candidate.public_key {
            return Output::error(409, "Thiết bị chờ ghép đã thay đổi");
        }
        let old = r
            .owner_devices
            .iter()
            .find(|d| d.id == repair.target)
            .map(|d| d.session.clone());
        if old.as_deref() == Some(&owner.digest) {
            return Output::error(403, "Không thay thiết bị PC đang phê duyệt");
        }
        let count = r
            .sessions
            .iter()
            .filter(|s| s.slot == 0 && Some(&s.digest) != old.as_ref())
            .count();
        if count >= 2 {
            return Output::error(409, "Đã đủ hai host; không được tạo host thứ ba");
        }
        if r.owner_devices
            .iter()
            .any(|d| d.id != repair.target && d.public_key == candidate.public_key)
            || (old.is_none() && r.owner_devices.len() >= 2)
        {
            return Output::error(409, "Không tạo thêm thiết bị host hoặc dùng lại khóa PC");
        }
        if let Some(vault) = &r.owner_vault {
            if !vault
                .devices
                .get(&owner.digest)
                .is_some_and(|d| d.wrapped_master.is_some())
                || b["vault_id"] != vault.id
                || !encoded(b["wrapped_master"].as_str().unwrap_or(""), 384, 384)
            {
                return Output::error(409, "PC cần giữ khóa E2EE và ghép khóa mới cho Host 2");
            }
            if vault
                .devices
                .iter()
                .any(|(id, d)| Some(id) != old.as_ref() && d.public_key == candidate.public_key)
            {
                return Output::error(409, "Không dùng cùng khóa cho hai host");
            }
        }
        if let Some(vault) = r.owner_vault.as_mut() {
            if let Some(old) = &old {
                vault.devices.remove(old);
            }
            vault.devices.insert(
                candidate.session.clone(),
                e2ee::Device {
                    public_key: candidate.public_key.clone(),
                    wrapped_master: Some(b["wrapped_master"].as_str().unwrap().into()),
                },
            );
        }
        r.sessions.retain(|s| Some(&s.digest) != old.as_ref());
        r.sessions.push(Session {
            digest: candidate.session.clone(),
            slot: 0,
            grant: String::new(),
            until: now + 315360000,
            ip: candidate.ip,
            agent: candidate.agent,
            created: now,
            seen: now,
        });
        if let Some(device) = r.owner_devices.iter_mut().find(|d| d.id == repair.target) {
            device.session = candidate.session.clone();
            device.public_key = candidate.public_key;
        } else {
            r.owner_devices.push(HostDevice {
                id: repair.target,
                name: "Host 2".into(),
                session: candidate.session.clone(),
                public_key: candidate.public_key,
            });
        }
        r.owner_lock = Some(
            r.sessions
                .iter()
                .filter(|s| s.slot == 0)
                .map(|s| s.digest.clone())
                .collect(),
        );
        r.owner_repair.as_mut().unwrap().approved = true;
        event(r, 0, "host_repaired", &i.ip, now);
        return Output::json(200, json!({"ok":true}));
    }
    Output::error(404, "Không tìm thấy")
}
