//! Opaque E2EE routing only. Private/master/room/access keys never enter Rust.
use super::*;
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Envelope {
    pub v: u8,
    pub iv: String,
    pub ciphertext: String,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Device {
    pub public_key: String,
    pub wrapped_master: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct OwnerVault {
    pub id: String,
    pub check: Envelope,
    pub devices: BTreeMap<String, Device>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Recipient {
    pub grant: String,
    pub key: Envelope,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct EpochKey {
    pub owner: Envelope,
    pub guests: BTreeMap<usize, Recipient>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct GuestAccess {
    pub grant: String,
    pub owner: Envelope,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct RoomCrypto {
    pub vault_id: String,
    pub current_epoch: String,
    pub membership: String,
    pub keys: BTreeMap<String, EpochKey>,
    pub guest_access: BTreeMap<usize, GuestAccess>,
    pub enabled_at: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct SealedMessage {
    pub epoch: String,
    pub text: Option<Envelope>,
    pub image_iv: Option<String>,
}
fn canonical(s: &str, min: usize, max: usize) -> bool {
    if s.len() > (max * 4).div_ceil(3) {
        return false;
    }
    B64.decode(s)
        .is_ok_and(|b| b.len() >= min && b.len() <= max && B64.encode(b) == s)
}
fn valid(e: &Envelope, max_plain: usize) -> bool {
    e.v == 1 && canonical(&e.iv, 12, 12) && canonical(&e.ciphertext, 16, max_plain + 16)
}
fn key_envelope(v: &Value) -> Result<Envelope, Output> {
    let e: Envelope = serde_json::from_value(v.clone())
        .map_err(|_| Output::error(400, "Gói khóa không hợp lệ"))?;
    if !valid(&e, 32) || !canonical(&e.ciphertext, 48, 48) {
        return Err(Output::error(400, "Gói khóa không hợp lệ"));
    }
    Ok(e)
}
pub(super) fn membership(r: &Room, now: i64) -> String {
    hash(
        &serde_json::to_string(
            &r.members
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, m)| m.until > now)
                .map(|(slot, m)| (slot, &m.grant, m.until))
                .collect::<Vec<_>>(),
        )
        .unwrap_or_default(),
    )
}
pub(super) fn needs_rekey(r: &Room, now: i64) -> bool {
    r.crypto
        .as_ref()
        .is_some_and(|c| c.membership != membership(r, now))
}
fn vault_ready(r: &Room) -> bool {
    r.owner_vault.as_ref().is_some_and(|v| {
        v.devices.len() == 2 && v.devices.values().all(|d| d.wrapped_master.is_some())
    })
}
pub(super) fn view(r: &Room, slot: usize, now: i64) -> Value {
    let Some(c) = &r.crypto else {
        return json!({"enabled":false,"required":r.e2ee_required});
    };
    let keys: BTreeMap<_, _> = c
        .keys
        .iter()
        .map(|(epoch, k)| {
            (
                epoch,
                if slot == 0 {
                    json!({"owner":k.owner})
                } else {
                    k.guests
                        .get(&slot)
                        .filter(|w| w.grant == r.members[slot].grant)
                        .map(|w| json!({"guest":w.key}))
                        .unwrap_or(Value::Null)
                },
            )
        })
        .collect();
    json!({"enabled":true,"required":true,"vault_id":c.vault_id,"current_epoch":c.current_epoch,"membership":membership(r,now),"needs_rekey":needs_rekey(r,now),"keys":keys,"guest_access":if slot==0{json!(c.guest_access)}else{Value::Null},"enabled_at":c.enabled_at})
}
pub(super) fn owner_api(r: &mut Room, i: &Input, s: &Session, b: &Value) -> Output {
    if i.path == "/api/owner/crypto/status" && i.method == "GET" {
        return Output::json(
            200,
            json!({"session":s.digest,"vault":r.owner_vault,"ready":vault_ready(r)}),
        );
    }
    if i.method != "POST" {
        return Output::error(404, "Không tìm thấy");
    }
    if i.path == "/api/owner/crypto/register" {
        let public = b["public_key"].as_str().unwrap_or("");
        if !canonical(public, 350, 800) {
            return Output::error(400, "Khóa công khai không hợp lệ");
        }
        if r.owner_vault.is_none() {
            let id = b["vault_id"].as_str().unwrap_or("");
            let wrapped = b["wrapped_master"].as_str().unwrap_or("");
            let check: Envelope = match serde_json::from_value(b["check"].clone()) {
                Ok(e) => e,
                Err(_) => return Output::error(400, "Thiếu bước khởi tạo khóa"),
            };
            if !valid_token(id) || !canonical(wrapped, 384, 384) || !valid(&check, 128) {
                return Output::error(400, "Gói khởi tạo không hợp lệ");
            }
            r.owner_vault = Some(OwnerVault {
                id: id.into(),
                check,
                devices: BTreeMap::from([(
                    s.digest.clone(),
                    Device {
                        public_key: public.into(),
                        wrapped_master: Some(wrapped.into()),
                    },
                )]),
            });
        } else if let Some(v) = r.owner_vault.as_mut() {
            if let Some(old) = v.devices.get(&s.digest) {
                if old.public_key != public {
                    return Output::error(
                        409,
                        "Phiên host đã gắn với khóa thiết bị khác; cần operator xử lý",
                    );
                }
            } else if let Some(old_id) = v
                .devices
                .iter()
                .find(|(_, d)| d.public_key == public)
                .map(|(id, _)| id.clone())
            {
                let old = v.devices.remove(&old_id).unwrap();
                v.devices.insert(s.digest.clone(), old);
            } else {
                if v.devices.len() >= 2 {
                    return Output::error(409, "Đã đủ hai thiết bị giữ khóa");
                }
                v.devices.insert(
                    s.digest.clone(),
                    Device {
                        public_key: public.into(),
                        wrapped_master: None,
                    },
                );
            }
        }
        return Output::json(200, json!({"ok":true}));
    }
    if i.path == "/api/owner/crypto/pair" {
        let Some(v) = r.owner_vault.as_mut() else {
            return Output::error(409, "Chưa khởi tạo khóa host");
        };
        if !v
            .devices
            .get(&s.digest)
            .is_some_and(|d| d.wrapped_master.is_some())
        {
            return Output::error(403, "Thiết bị hiện tại chưa được ghép khóa");
        }
        let target = b["session"].as_str().unwrap_or("");
        let wrapped = b["wrapped_master"].as_str().unwrap_or("");
        if b["vault_id"] != v.id || !canonical(wrapped, 384, 384) {
            return Output::error(400, "Gói ghép thiết bị không hợp lệ");
        }
        let Some(device) = v.devices.get_mut(target) else {
            return Output::error(404, "Chưa đăng ký thiết bị này");
        };
        if b["public_key"].as_str() != Some(device.public_key.as_str())
            || device.wrapped_master.is_some()
        {
            return Output::error(409, "Khóa thiết bị đã thay đổi hoặc đã ghép");
        }
        device.wrapped_master = Some(wrapped.into());
        return Output::json(200, json!({"ok":true}));
    }
    Output::error(404, "Không tìm thấy")
}
pub(super) fn room_api(r: &mut Room, b: &Value, action: &str, now: i64) -> Output {
    if !vault_ready(r) {
        return Output::error(409, "Cần ghép khóa PC và Host 2 trước khi bật E2EE");
    }
    let epoch = b["epoch"].as_str().unwrap_or("");
    if !valid_token(epoch) {
        return Output::error(400, "Thế hệ khóa không hợp lệ");
    }
    let owner = match key_envelope(&b["owner"]) {
        Ok(e) => e,
        Err(o) => return o,
    };
    let digest = membership(r, now);
    if action == "enable" {
        if r.crypto.is_some() {
            return Output::error(409, "Phòng đã bật E2EE");
        }
        let vault = &r.owner_vault.as_ref().unwrap().id;
        if b["vault_id"] != *vault || b["confirm"] != "ENABLE E2EE" {
            return Output::error(400, "Cần xác nhận bật E2EE và mời lại guest");
        }
        let vault = vault.clone();
        for m in &mut r.members[1..] {
            m.until = 0;
            m.grant = token();
        }
        r.sessions.retain(|s| s.slot == 0);
        r.invites.clear();
        r.guest_joined.clear();
        r.e2ee_required = true;
        r.crypto = Some(RoomCrypto {
            vault_id: vault,
            current_epoch: epoch.into(),
            membership: membership(r, now),
            keys: BTreeMap::from([(
                epoch.into(),
                EpochKey {
                    owner,
                    guests: BTreeMap::new(),
                },
            )]),
            guest_access: BTreeMap::new(),
            enabled_at: now,
        });
        return Output::json(200, json!({"ok":true}));
    }
    let Some(c) = &r.crypto else {
        return Output::error(409, "Phòng chưa bật E2EE");
    };
    if b["membership"] != digest
        || b["previous_epoch"] != c.current_epoch
        || c.keys.contains_key(epoch)
    {
        return Output::error(409, "Danh sách thành viên hoặc khóa đã đổi; tải lại");
    }
    let access: BTreeMap<usize, GuestAccess> =
        match serde_json::from_value(b["guest_access"].clone()) {
            Ok(v) => v,
            Err(_) => return Output::error(400, "Thiếu khóa truy cập guest"),
        };
    let guests: BTreeMap<usize, Recipient> = match serde_json::from_value(b["guests"].clone()) {
        Ok(v) => v,
        Err(_) => return Output::error(400, "Thiếu gói khóa guest"),
    };
    let active: Vec<_> = r
        .members
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, m)| m.until > now)
        .collect();
    if access.len() != active.len() || guests.len() != active.len() {
        return Output::error(400, "Gói khóa không khớp số guest đang được cấp quyền");
    }
    for (slot, m) in &active {
        let Some(a) = access.get(slot) else {
            return Output::error(400, "Thiếu khóa guest");
        };
        let Some(g) = guests.get(slot) else {
            return Output::error(400, "Thiếu gói khóa guest");
        };
        if a.grant != m.grant
            || g.grant != m.grant
            || !valid(&a.owner, 32)
            || !canonical(&a.owner.ciphertext, 48, 48)
            || !valid(&g.key, 32)
            || !canonical(&g.key.ciphertext, 48, 48)
        {
            return Output::error(400, "Khóa guest không khớp quyền hiện tại");
        }
        if c.guest_access
            .get(slot)
            .is_some_and(|old| old.grant == a.grant && old.owner != a.owner)
        {
            return Output::error(
                409,
                "Không được thay khóa truy cập của lượt guest đang dùng",
            );
        }
    }
    let history: BTreeMap<String, BTreeMap<usize, Recipient>> =
        match serde_json::from_value(b["history"].clone()) {
            Ok(v) => v,
            Err(_) => return Output::error(400, "Thiếu gói khóa lịch sử"),
        };
    if history.len() != c.keys.len() {
        return Output::error(400, "Thiếu thế hệ khóa lịch sử");
    }
    for (old_id, old_guests) in &history {
        if !c.keys.contains_key(old_id) || old_guests.len() != active.len() {
            return Output::error(400, "Gói lịch sử không khớp");
        }
        for (slot, m) in &active {
            if !old_guests.get(slot).is_some_and(|g| {
                g.grant == m.grant && valid(&g.key, 32) && canonical(&g.key.ciphertext, 48, 48)
            }) {
                return Output::error(400, "Gói lịch sử không khớp guest");
            }
        }
    }
    let c = r.crypto.as_mut().unwrap();
    for (old_id, old_guests) in history {
        c.keys.get_mut(&old_id).unwrap().guests = old_guests;
    }
    c.keys.retain(|id, _| {
        r.messages
            .iter()
            .any(|m| m.sealed.as_ref().is_some_and(|s| s.epoch == *id))
    });
    if c.keys.len() >= 256 {
        return Output::error(409, "Đã đủ thế hệ khóa; cần reset phòng trước");
    }
    c.keys.insert(epoch.into(), EpochKey { owner, guests });
    c.current_epoch = epoch.into();
    c.membership = digest;
    c.guest_access = access;
    Output::json(200, json!({"ok":true}))
}
pub(super) fn send(r: &mut Room, s: &Session, b: &Value, c: &Config, now: i64) -> Output {
    let Some(keys) = &r.crypto else {
        return Output::error(409, "Cần khởi tạo lại khóa E2EE sau reset");
    };
    if needs_rekey(r, now) {
        return Output::error(409, "Chờ host cập nhật khóa sau thay đổi quyền guest");
    }
    if b.get("text").is_some() || b.get("image").is_some() {
        return Output::error(400, "Phòng E2EE không nhận plaintext");
    }
    let id = b["id"].as_str().unwrap_or("");
    if !valid_token(id) || r.messages.iter().any(|m| m.id == id) {
        return Output::error(400, "ID tin nhắn không hợp lệ hoặc trùng");
    }
    let sealed: SealedMessage = match serde_json::from_value(b["sealed"].clone()) {
        Ok(v) => v,
        Err(_) => return Output::error(400, "Gói E2EE không hợp lệ"),
    };
    let image = b["cipher_image"].as_str();
    if sealed.epoch != keys.current_epoch
        || (sealed.text.is_none() && image.is_none())
        || sealed.text.as_ref().is_some_and(|e| !valid(e, 8000))
        || (image.is_some() != sealed.image_iv.is_some())
        || sealed
            .image_iv
            .as_ref()
            .is_some_and(|iv| !canonical(iv, 12, 12))
        || image.is_some_and(|p| !canonical(p, 16, c.max_image + 16))
    {
        return Output::error(400, "Gói E2EE hoặc thế hệ khóa không hợp lệ");
    }
    let nonces: Vec<_> = sealed
        .text
        .iter()
        .map(|e| &e.iv)
        .chain(sealed.image_iv.iter())
        .collect();
    if nonces.len() == 2 && nonces[0] == nonces[1] {
        return Output::error(400, "Không tái dùng nonce");
    }
    if r.messages
        .iter()
        .filter_map(|m| m.sealed.as_ref())
        .filter(|m| m.epoch == sealed.epoch)
        .any(|m| {
            m.text
                .iter()
                .map(|e| &e.iv)
                .chain(m.image_iv.iter())
                .any(|iv| nonces.contains(&iv))
        })
    {
        return Output::error(409, "Nonce đã dùng; gửi lại bằng nonce mới");
    }
    if !rate(r, format!("burst:{}", s.slot), 5, 10, now)
        || !rate(r, format!("send:{}", s.slot), 30, 60, now)
        || !rate(r, "room-send".into(), 60, 60, now)
    {
        return Output::error(429, "Gửi chậm lại một chút");
    }
    if image.is_some() && !rate(r, format!("image:{}", s.slot), 2, 60, now) {
        return Output::error(429, "Tối đa hai ảnh/phút");
    }
    r.messages.push(Message {
        id: id.into(),
        slot: s.slot,
        created: now,
        text: String::new(),
        image: image.map(str::to_string),
        sealed: Some(sealed),
    });
    Output::json(201, json!({"ok":true}))
}
