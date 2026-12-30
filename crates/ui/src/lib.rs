use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wasm_bindgen::{prelude::*, JsCast};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = lowkyeBridge)]
    async fn dispatch(action: &str, payload: &str) -> Result<JsValue, JsValue>;
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Message {
    id: String,
    name: String,
    time: String,
    text: String,
    image: String,
    mine: bool,
    encrypted: bool,
    failed: bool,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Snapshot {
    room: String,
    state: Value,
    rooms: Vec<Value>,
    messages: Vec<Message>,
    key_ui: Value,
    can_send: bool,
    notice: String,
    warning: String,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Boot {
    room: String,
    has_link: bool,
    host_path: bool,
    repair: bool,
    repair_pending: bool,
    repair_fingerprint: String,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Failure {
    code: String,
    status: u16,
    message: String,
    created_room: String,
}
fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}
fn list(value: &Value, key: &str) -> Vec<Value> {
    value[key].as_array().cloned().unwrap_or_default()
}
fn yes(value: &Value, key: &str) -> bool {
    value[key].as_bool().unwrap_or(false)
}
fn date(value: &Value) -> String {
    value
        .as_f64()
        .map(|n| {
            String::from(
                js_sys::Date::new(&JsValue::from_f64(n * 1000.0))
                    .to_locale_string("vi-VN", &JsValue::UNDEFINED),
            )
        })
        .unwrap_or_default()
}
fn confirm(message: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.confirm_with_message(message).ok())
        .unwrap_or(false)
}
async fn call<T: for<'de> Deserialize<'de>>(action: &str, payload: Value) -> Result<T, Failure> {
    match dispatch(action, &payload.to_string()).await {
        Ok(raw) => {
            serde_json::from_str(&raw.as_string().unwrap_or_default()).map_err(|_| Failure {
                message: "Không đọc được phản hồi. Hãy thử tải lại trang.".into(),
                ..Default::default()
            })
        }
        Err(raw) => Err(
            serde_json::from_str(&raw.as_string().unwrap_or_default()).unwrap_or(Failure {
                message: "Không kết nối được. Kiểm tra mạng rồi thử lại.".into(),
                ..Default::default()
            }),
        ),
    }
}

#[derive(Clone, Copy)]
struct Client {
    snapshot: RwSignal<Snapshot>,
    boot: RwSignal<Boot>,
    room: RwSignal<String>,
    authenticated: RwSignal<bool>,
    loading: RwSignal<bool>,
    fetching: RwSignal<bool>,
    pending_action: RwSignal<Option<(&'static str, Value)>>,
    busy: RwSignal<bool>,
    generation: RwSignal<u32>,
    panel: RwSignal<bool>,
    rooms_open: RwSignal<bool>,
    rooms: RwSignal<Vec<Value>>,
    pending_room: RwSignal<Option<String>>,
    error: RwSignal<String>,
    notice: RwSignal<String>,
    draft: RwSignal<String>,
    filename: RwSignal<String>,
    invite: RwSignal<String>,
    invite_note: RwSignal<String>,
    repair_link: RwSignal<String>,
    days: RwSignal<u64>,
    proof: RwSignal<String>,
    confirmation: RwSignal<String>,
}
impl Client {
    fn new() -> Self {
        Self {
            snapshot: RwSignal::new(Snapshot::default()),
            boot: RwSignal::new(Boot::default()),
            room: RwSignal::new("main".into()),
            authenticated: RwSignal::new(false),
            loading: RwSignal::new(true),
            fetching: RwSignal::new(false),
            pending_action: RwSignal::new(None),
            busy: RwSignal::new(false),
            generation: RwSignal::new(0),
            panel: RwSignal::new(false),
            rooms_open: RwSignal::new(false),
            rooms: RwSignal::new(Vec::new()),
            pending_room: RwSignal::new(None),
            error: RwSignal::new(String::new()),
            notice: RwSignal::new(String::new()),
            draft: RwSignal::new(String::new()),
            filename: RwSignal::new(String::new()),
            invite: RwSignal::new(String::new()),
            invite_note: RwSignal::new(String::new()),
            repair_link: RwSignal::new(String::new()),
            days: RwSignal::new(7),
            proof: RwSignal::new(String::new()),
            confirmation: RwSignal::new(String::new()),
        }
    }
    fn owner(self) -> bool {
        yes(&self.snapshot.get().state["me"], "owner")
    }
    fn close_panel(self) {
        self.panel.set(false);
        self.proof.set(String::new());
        self.confirmation.set(String::new());
        self.repair_link.set(String::new());
    }
    fn clear_draft(self) {
        self.draft.set(String::new());
        self.filename.set(String::new());
        self.invite.set(String::new());
        self.invite_note.set(String::new());
        self.proof.set(String::new());
        self.confirmation.set(String::new());
    }
    fn fail(self, failure: Failure) {
        if failure.status == 401 || failure.code == "instance_offline" {
            self.authenticated.set(false);
            self.panel.set(false);
            self.rooms_open.set(false);
            self.rooms.set(Vec::new());
            self.pending_room.set(None);
            self.pending_action.set(None);
            self.clear_draft();
            self.snapshot.set(Snapshot::default());
        }
        if !failure.created_room.is_empty() {
            self.room.set(failure.created_room);
        }
        self.error.set(failure.message);
    }
    fn refresh(self) {
        self.load(false);
    }
    fn load(self, foreground: bool) {
        if self.fetching.get_untracked() || self.busy.get_untracked() {
            return;
        }
        self.fetching.set(true);
        self.loading.set(
            foreground
                || !self.authenticated.get_untracked()
                || self.snapshot.get_untracked().state.is_null(),
        );
        let generation = self.generation.get_untracked();
        let room = self.room.get_untracked();
        let near_bottom = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("messages"))
            .map(|el| el.scroll_height() - el.scroll_top() - el.client_height() < 100)
            .unwrap_or(true);
        wasm_bindgen_futures::spawn_local(async move {
            let result = call::<Snapshot>("load", json!({"room":room})).await;
            if generation == self.generation.get_untracked() {
                match result {
                    Ok(snapshot)
                        if self.boot.get_untracked().host_path
                            && self.boot.get_untracked().has_link
                            && !yes(&snapshot.state["me"], "owner") =>
                    {
                        self.authenticated.set(false);
                    }
                    Ok(snapshot) => {
                        if !self.authenticated.get_untracked() {
                            self.error.set(String::new());
                        }
                        if self.boot.get_untracked().host_path {
                            self.boot.update(|b| b.has_link = false);
                        }
                        let reset =
                            self.snapshot.get_untracked().state["epoch"] != snapshot.state["epoch"];
                        let changed =
                            self.snapshot.get_untracked().messages.len() != snapshot.messages.len();
                        if reset {
                            self.clear_draft();
                        }
                        if self.rooms.get_untracked() != snapshot.rooms {
                            self.rooms.set(snapshot.rooms.clone());
                        }
                        self.room.set(snapshot.room.clone());
                        if !snapshot.warning.is_empty() {
                            self.error.set(snapshot.warning.clone());
                        }
                        self.snapshot.set(snapshot);
                        self.authenticated.set(true);
                        if near_bottom && (changed || reset) {
                            leptos::leptos_dom::helpers::request_animation_frame(move || {
                                if let Some(el) = web_sys::window()
                                    .and_then(|w| w.document())
                                    .and_then(|d| d.get_element_by_id("messages"))
                                {
                                    el.set_scroll_top(el.scroll_height());
                                }
                            });
                        }
                    }
                    Err(failure) => {
                        if failure.status == 401 && !self.authenticated.get_untracked() {
                            self.authenticated.set(false);
                        } else if failure.status == 404
                            && self.boot.get_untracked().host_path
                            && self.room.get_untracked() != "main"
                        {
                            self.room.set("main".into());
                            self.snapshot.set(Snapshot::default());
                        } else {
                            self.fail(failure);
                        }
                    }
                }
            }
            self.fetching.set(false);
            self.loading.set(false);
            if let Some((action, payload)) = self.pending_action.get_untracked() {
                self.pending_action.set(None);
                self.busy.set(false);
                if self.authenticated.get_untracked() {
                    self.action(action, payload);
                    return;
                }
            } else {
                // An authorization failure clears a queued action as well.
                self.busy.set(false);
            }
            if let Some(room) = self.pending_room.get_untracked() {
                self.pending_room.set(None);
                if self.authenticated.get_untracked() {
                    self.switch(room);
                }
            }
        });
    }
    fn switch(self, room: String) {
        if self.busy.get_untracked() {
            return;
        }
        if self.fetching.get_untracked() {
            self.pending_room.set(Some(room));
            return;
        }
        self.rooms_open.set(false);
        if room == self.room.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        self.room.set(room);
        self.clear_draft();
        self.snapshot.update(|snapshot| {
            snapshot.messages.clear();
            snapshot.can_send = false;
        });
        self.load(true);
    }
    fn action(self, action: &'static str, payload: Value) {
        // Instance availability is global, so it can queue during room navigation.
        if self.busy.get_untracked() || (self.loading.get_untracked() && action != "availability") {
            return;
        }
        if self.fetching.get_untracked() {
            self.pending_action.set(Some((action, payload)));
            self.busy.set(true);
            return;
        }
        self.busy.set(true);
        self.error.set(String::new());
        self.notice.set(String::new());
        wasm_bindgen_futures::spawn_local(async move {
            match call::<Value>(action, payload).await {
                Ok(result) => {
                    if let Some(room) = result["room"].as_str() {
                        self.room.set(room.to_owned());
                        self.generation.update(|n| *n += 1);
                        self.clear_draft();
                        self.snapshot.set(Snapshot::default());
                    }
                    match action {
                        "login" => self.boot.update(|b| b.has_link = false),
                        "repair-request" => self.boot.update(|b| {
                            b.repair_pending = true;
                            b.repair_fingerprint = text(&result, "repair_fingerprint");
                        }),
                        "repair-start" => self.repair_link.set(text(&result, "repair_link")),
                        "repair-approve" => {
                            self.repair_link.set(String::new());
                            self.notice
                                .set("Đã ghép lại host. Phiên Host 2 cũ đã bị thay thế.".into());
                        }
                        "repair-cancel" => self.repair_link.set(String::new()),
                        "availability" => self.notice.set(
                            if result["paused"] == true {
                                "Đã tạm dừng tất cả phòng. Dữ liệu được giữ lại."
                            } else {
                                "Đã bật lại ứng dụng chat."
                            }
                            .into(),
                        ),
                        "send" => {
                            self.draft.set(String::new());
                            self.filename.set(String::new());
                        }
                        "choose-image" => self.filename.set(text(&result, "filename")),
                        "remove-image" => self.filename.set(String::new()),
                        "invite" => {
                            self.invite.set(text(&result, "link"));
                            self.invite_note.set(format!(
                                "{} · hết hạn {} · dùng một lần",
                                text(&result, "name"),
                                text(&result, "until")
                            ));
                        }
                        "copy-invite" | "copy-fingerprint" => {
                            self.notice.set("Đã sao chép.".into())
                        }
                        "lock" | "revoke" => {
                            self.invite.set(String::new());
                            self.notice.set("Đã thu hồi quyền truy cập.".into());
                        }
                        "request-delete" => self.notice.set("Đã gửi đề nghị cho host.".into()),
                        "reset" | "destroy" => {
                            self.clear_draft();
                            self.panel.set(false);
                            self.notice.set(
                                if action == "reset" {
                                    "Đã reset phòng. Hai phiên host được giữ lại."
                                } else {
                                    "Đã hủy phòng."
                                }
                                .into(),
                            );
                        }
                        "logout" => {
                            self.authenticated.set(false);
                            self.rooms_open.set(false);
                            self.rooms.set(Vec::new());
                            self.pending_room.set(None);
                            self.pending_action.set(None);
                            self.snapshot.set(Snapshot::default());
                            self.clear_draft();
                            self.panel.set(false);
                        }
                        _ => {}
                    }
                    if let Some(warning) = result["warning"].as_str() {
                        self.notice.set(warning.into());
                    }
                }
                Err(failure) => self.fail(failure),
            }
            self.busy.set(false);
            if action != "logout" && action != "repair-request" {
                self.refresh();
            }
        });
    }
    fn check_repair(self) {
        if self.fetching.get_untracked() || self.busy.get_untracked() {
            return;
        }
        self.fetching.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match call::<Value>("repair-status", json!({})).await {
                Ok(status) if yes(&status, "approved") => {
                    self.boot.update(|b| {
                        b.repair = false;
                        b.repair_pending = false;
                        b.has_link = false;
                    });
                    self.room.set("main".into());
                    self.notice
                        .set("PC đã phê duyệt. Thiết bị host đã được ghép lại.".into());
                }
                Ok(_) => {}
                Err(failure) => {
                    self.boot.update(|b| {
                        b.repair_pending = false;
                        b.repair = false;
                    });
                    self.error.set(failure.message);
                }
            }
            self.fetching.set(false);
            if !self.boot.get_untracked().repair {
                self.refresh();
            }
        });
    }
    fn send(self) {
        if self.snapshot.get_untracked().can_send
            && (!self.draft.get_untracked().trim().is_empty()
                || !self.filename.get_untracked().is_empty())
        {
            self.action("send", json!({"text":self.draft.get_untracked()}));
        }
    }
}

#[component]
fn RoomList(client: Client) -> impl IntoView {
    view! {
        <nav class="room-list" aria-label="Phòng của bạn">
            <For each=move || client.rooms.get() key=|r| text(r,"id") children=move |room| {
                let id=text(&room,"id"); let active=id.clone(); let name=text(&room,"name");
                let count=room["guests"].as_u64().unwrap_or(0);
                view! { <button class="room-link" class:active=move || client.room.get()==active on:click=move |_|client.switch(id.clone()) disabled=move ||client.busy.get()>
                    <span class="room-symbol" aria-hidden="true">"#"</span><span><strong>{name}</strong><small>{format!("Bạn + {count} khách")}</small></span>
                </button> }
            }/>
        </nav>
    }
}

#[component]
fn RoomPicker(client: Client) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    Effect::new(move |_| {
        if let Some(el) = dialog.get() {
            if client.rooms_open.get() {
                if !el.open() {
                    let _ = el.show_modal();
                }
            } else if el.open() {
                el.close();
            }
        }
    });
    view! {
        <dialog id="roomPicker" node_ref=dialog class="room-picker" aria-labelledby="roomPickerTitle" on:cancel=move |_: web_sys::Event|client.rooms_open.set(false) on:close=move |_: web_sys::Event|{if dialog.get_untracked().is_some_and(|el|!el.open()){client.rooms_open.set(false);}}>
            <header class="sheet-header"><h2 id="roomPickerTitle">"Chọn phòng"</h2><button class="icon-button" aria-label="Đóng danh sách phòng" on:click=move |_|client.rooms_open.set(false)>"×"</button></header>
            <RoomList client/>
        </dialog>
    }
}

#[component]
fn MessageRow(message: Message, client: Client) -> impl IntoView {
    let image = message.image.clone();
    view! {
        <article class="message" class:mine=message.mine class:message-failed=message.failed>
            <div class="message-meta"><strong>{message.name}</strong><time>{message.time}</time>
                <span class="message-label">{move ||if message.encrypted {"E2EE"} else if yes(&client.snapshot.get().state["crypto"],"required") {"Cũ · chưa E2EE"} else {"Chưa E2EE"}}</span>
            </div>
            <div class="message-body"><p>{message.text}</p>
                {(!image.is_empty()).then(||view!{<img src=image alt="Ảnh trong cuộc trò chuyện" loading="lazy" draggable="false" on:contextmenu=|ev|ev.prevent_default() on:dragstart=|ev|ev.prevent_default()/>})}
            </div>
        </article>
    }
}

#[component]
fn Conversation(client: Client) -> impl IntoView {
    let owner = move || client.owner();
    view! {
        <section class="conversation" aria-label="Cuộc trò chuyện">
            <header class="conversation-header">
                <div><Show when=owner><button id="backToRooms" class="text-button back-to-rooms" on:click=move |_|client.rooms_open.set(true)>"← Phòng"</button></Show><p class="eyebrow">"CUỘC TRÒ CHUYỆN"</p><h1>{move ||text(&client.snapshot.get().state,"room_name")}</h1></div>
                <div class="conversation-actions"><span class="mode-label">{move ||if yes(&client.snapshot.get().state["crypto"],"enabled") {"Mã hóa đầu cuối"} else {"Phòng riêng"}}</span>
                <Show when=owner><button id="pauseInstance" class="secondary" disabled=move ||client.busy.get() on:click=move |_|{
                    let paused=yes(&client.snapshot.get_untracked().state,"instance_paused");
                    if paused || confirm("Tạm dừng tất cả phòng? Khách sẽ không đọc/gửi tin hoặc tải ảnh mới. Dữ liệu được giữ lại; host có thể bật lại."){client.action("availability",json!({"paused":!paused}));}
                }>{move ||if yes(&client.snapshot.get().state,"instance_paused"){"Bật lại chat"}else{"Tạm dừng chat"}}</button><button class="secondary" on:click=move |_|client.panel.set(true)>"Quản lý phòng"</button></Show></div>
            </header>
            <div id="messages" class="messages" role="log" aria-live="polite" aria-label="Tin nhắn" tabindex="0">
                <Show when=move ||client.snapshot.get().messages.is_empty()>
                    <div class="empty-state"><span class="empty-mark" aria-hidden="true">"…"</span><h2>{move ||if yes(&client.snapshot.get().state,"room_destroyed") {"Chọn một phòng để bắt đầu"}else{"Bắt đầu câu chuyện"}}</h2><p>"Gửi lời chào hoặc chia sẻ một tấm ảnh."</p></div>
                </Show>
                <For each=move ||client.snapshot.get().messages key=|m|format!("{}:{}:{}:{}",m.id,m.image,m.failed,m.text) children=move |message|view!{<MessageRow message client/>}/>
            </div>
            <div class="compose-area" hidden=move ||yes(&client.snapshot.get().state,"room_destroyed")>
                <form id="compose" on:submit=move |ev|{ev.prevent_default();client.send();}>
                    <label class="sr-only" for="text">"Tin nhắn"</label>
                    <textarea id="text" rows="2" maxlength="2000" placeholder="Viết gì đó…" prop:value=move ||client.draft.get()
                        on:input=move |ev|client.draft.set(event_target_value(&ev))
                        on:keydown=move |ev| {if ev.key()=="Enter"&&!ev.shift_key()&&!ev.is_composing(){ev.prevent_default();if !ev.repeat(){client.send();}}}/>
                    <div class="compose-toolbar"><label class="attach" for="picture"><span aria-hidden="true">"+"</span>" Thêm ảnh"</label>
                        <input id="picture" class="sr-only" type="file" accept="image/jpeg,image/png,image/webp" on:change=move |_|client.action("choose-image",json!({})) disabled=move ||client.busy.get()||client.loading.get()/>
                        <span class="compose-hint">"Enter để gửi"</span>
                        <button id="send" class="primary" type="submit" disabled=move ||client.busy.get()||client.loading.get()||!client.snapshot.get().can_send||(client.draft.get().trim().is_empty()&&client.filename.get().is_empty())>{move ||if client.busy.get(){"Đang xử lý…"}else{"Gửi tin"}}<span aria-hidden="true">" ↗"</span></button>
                    </div>
                </form>
                <Show when=move ||!client.filename.get().is_empty()><div class="attachment"><span>{move ||client.filename.get()}</span><button class="text-button" on:click=move |_|client.action("remove-image",json!({}))>"Bỏ ảnh"</button></div></Show>
                <div class="conversation-footer"><p id="cryptoNotice">{move ||client.snapshot.get().notice}</p>
                    <Show when=move ||!client.owner()><button id="requestDelete" class="text-button" on:click=move |_|client.action("request-delete",json!({})) disabled=move ||client.busy.get()||client.loading.get()>"Đề nghị xóa"</button></Show>
                </div>
            </div>
        </section>
    }
}

#[component]
fn Member(client: Client, member: Value, index: usize) -> impl IntoView {
    let slot = index;
    let name = RwSignal::new(text(&member, "name"));
    view! {
        <div class="member">
            <label for=format!("member-{slot}")>{if slot==0{"Tên của bạn".into()}else{format!("Khách {slot}")}}</label>
            <form class="inline-form" on:submit=move |ev|{ev.prevent_default();client.action("name",json!({"slot":slot,"name":name.get_untracked()}));}>
                <input id=format!("member-{slot}") maxlength="64" required prop:value=move ||name.get() on:input=move |ev|name.set(event_target_value(&ev))/><button type="submit" class="secondary" disabled=move ||client.busy.get()||client.loading.get()>"Lưu tên"</button>
            </form>
            {(slot>0).then(move ||view!{<div class="member-actions">
                <button class="secondary" on:click=move |_|client.action("invite",json!({"slot":slot,"device":false,"days":client.days.get_untracked()})) disabled=move ||client.busy.get()||client.loading.get()>"Cấp link mới"</button>
                <button class="text-button" on:click=move |_|client.action("invite",json!({"slot":slot,"device":true,"days":client.days.get_untracked()})) disabled=move ||client.busy.get()||client.loading.get()>"Thêm thiết bị"</button>
                <button class="text-button danger-text" on:click=move |_|{if confirm("Khóa khách này? Các phiên và link mời của khách trong phòng sẽ bị thu hồi."){client.action("lock",json!({"slot":slot}));}} disabled=move ||client.busy.get()||client.loading.get()>"Khóa khách"</button>
            </div>})}
        </div>
    }
}

#[component]
fn KeySettings(client: Client) -> impl IntoView {
    let code = RwSignal::new(String::new());
    view! {
        <details id="cryptoDevices" class="settings-section"><summary>"Mã hóa & thiết bị host"</summary>
            <p class="help">"Khởi tạo khóa trên hai trình duyệt host, rồi đối chiếu mã để ghép. Không có mã khôi phục. Giữ dữ liệu trang web trên cả hai thiết bị."</p>
            <p id="keyStatus" class="status-note">{move ||{
                let key=client.snapshot.get().key_ui;
                if yes(&key,"ready"){"Hai thiết bị đã ghép khóa."}else if yes(&key,"master"){"Thiết bị này giữ khóa. Khởi tạo trên thiết bị còn lại để ghép."}else if yes(&key,"registered"){"Đã đăng ký thiết bị. Chờ ghép khóa từ host còn lại."}else{"Chưa khởi tạo khóa trên trình duyệt này."}
            }}</p>
            <button id="setupKeys" class="secondary" hidden=move ||yes(&client.snapshot.get().key_ui,"registered") on:click=move |_|client.action("setup-keys",json!({})) disabled=move ||client.busy.get()||client.loading.get()>"Khởi tạo khóa thiết bị này"</button>
            <label for="deviceFingerprint">"Mã đối chiếu công khai"</label>
            <input id="deviceFingerprint" class="mono" readonly prop:value=move ||text(&client.snapshot.get().key_ui,"fingerprint")/>
            <button id="copyFingerprint" class="text-button" on:click=move |_|client.action("copy-fingerprint",json!({})) disabled=move ||text(&client.snapshot.get().key_ui,"fingerprint").is_empty()||client.busy.get()||client.loading.get()>"Sao chép mã đối chiếu"</button>
            <For each=move ||list(&client.snapshot.get().key_ui,"peers") key=|v|v.as_str().unwrap_or_default().to_owned() children=move |peer|{
                let id=peer.as_str().unwrap_or_default().to_owned();
                view!{<form class="pair-form" on:submit=move |ev|{ev.prevent_default();client.action("pair",json!({"session":id,"code":code.get_untracked()}));}>
                    <label for="pairCode">"Mã từ thiết bị host còn lại"</label><input id="pairCode" class="mono" required autocomplete="off" prop:value=move ||code.get() on:input=move |ev|code.set(event_target_value(&ev))/>
                    <button class="secondary" type="submit" disabled=move ||client.busy.get()||client.loading.get()>"Ghép khóa với thiết bị đã xác minh"</button>
                </form>}
            }/>
            <button id="enableE2EE" class="primary" hidden=move ||yes(&client.snapshot.get().state["crypto"],"enabled")||yes(&client.snapshot.get().state,"room_destroyed") disabled=move ||!yes(&client.snapshot.get().key_ui,"ready")||client.busy.get()||client.loading.get() on:click=move |_|{if confirm("Bật E2EE từ tin mới? Lịch sử cũ giữ nguyên và có nhãn. Khách cần link mời mới."){client.action("enable-e2ee",json!({}));}}>"Bật E2EE từ tin mới"</button>
        </details>
    }
}

#[component]
fn HostRepairSettings(client: Client) -> impl IntoView {
    let proof = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    Effect::new(move |_| {
        if !client.panel.get() {
            proof.set(String::new());
            code.set(String::new());
        }
    });
    view! {
        <details id="hostRepair" class="settings-section"><summary>"Ghép lại thiết bị host"</summary>
            <p class="help">"Dùng khi Host 2 mất cookie hoặc khóa. PC tạo link 5 phút; Host 2 nhận link rồi PC đối chiếu mã và phê duyệt. Chỉ thay slot host còn lại, không thêm host thứ ba."</p>
            <For each=move ||list(&client.snapshot.get().state["host_repair"],"devices") key=|d|text(d,"id") children=move |device|{
                let id=text(&device,"id");let name=text(&device,"name");
                view!{<p class="presence-row"><strong>{name}</strong><span>{move ||{
                    let state=client.snapshot.get().state;
                    let device=list(&state["host_repair"],"devices").into_iter().find(|d|text(d,"id")==id);
                    if device.is_some_and(|d|list(&state,"sessions").iter().any(|s|s["slot"]==0&&text(s,"id")==text(&d,"session"))){"Phiên đang hoạt động"}else{"Đã ngắt phiên; có thể ghép lại"}
                }}</span></p>}
            }/>
            <label for="hostRepairProof">"Khóa gốc hoặc link host"</label><input id="hostRepairProof" type="password" autocomplete="off" prop:value=move ||proof.get() on:input=move |ev|proof.set(event_target_value(&ev))/>
            <button id="startHostRepair" class="secondary" disabled=move ||client.busy.get()||client.loading.get() on:click=move |_|{client.action("repair-start",json!({"proof":proof.get_untracked()}));proof.set(String::new());}>"Tạo link ghép lại"</button>
            <Show when=move ||!client.repair_link.get().is_empty()><label for="hostRepairLink">"Mở link này trên Host 2"</label><textarea id="hostRepairLink" readonly rows="3" prop:value=move ||client.repair_link.get()/><button class="text-button" on:click=move |_|client.action("copy-invite",json!({"link":client.repair_link.get_untracked()}))>"Sao chép link ghép"</button></Show>
            <Show when=move ||!client.snapshot.get().state["host_repair"]["pending"]["candidate"].is_null()&&!yes(&client.snapshot.get().state["host_repair"]["pending"],"approved")>
                <p class="help">"Thiết bị chờ: "{move ||text(&client.snapshot.get().state["host_repair"]["pending"]["candidate"],"agent")}</p>
                <p id="pendingHostFingerprint" class="mono">{move ||text(&client.snapshot.get().state["host_repair"]["pending"],"fingerprint")}</p>
                <label for="approveHostCode">"Nhập mã đang hiện trên Host 2"</label><input id="approveHostCode" autocomplete="off" autocapitalize="none" spellcheck="false" prop:value=move ||code.get() on:input=move |ev|code.set(event_target_value(&ev))/>
                <button id="approveHostRepair" class="primary" disabled=move ||client.busy.get()||client.loading.get() on:click=move |_|{client.action("repair-approve",json!({"code":code.get_untracked()}));code.set(String::new());}>"Phê duyệt và thay phiên Host 2"</button>
            </Show>
            <Show when=move ||!client.snapshot.get().state["host_repair"]["pending"].is_null()&&!yes(&client.snapshot.get().state["host_repair"]["pending"],"approved")><button class="text-button danger-text" on:click=move |_|client.action("repair-cancel",json!({})) disabled=move ||client.busy.get()||client.loading.get()>"Hủy yêu cầu ghép"</button></Show>
        </details>
    }
}

#[component]
fn Management(client: Client) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let room_name = RwSignal::new(String::new());
    let guests = RwSignal::new(2_u64);
    Effect::new(move |_| {
        if let Some(el) = dialog.get() {
            if client.panel.get() {
                if !el.open() {
                    let _ = el.show_modal();
                }
            } else if el.open() {
                el.close();
            }
        }
    });
    view! {
        <dialog node_ref=dialog class="management" aria-labelledby="managementTitle" on:cancel=move |_: web_sys::Event|client.close_panel() on:close=move |_: web_sys::Event|{if dialog.get_untracked().is_some_and(|el|!el.open()){client.close_panel();}}>
            <header class="sheet-header"><div><p class="eyebrow">"DÀNH CHO HOST"</p><h2 id="managementTitle">"Quản lý phòng"</h2><p class="build-version">"Giao diện v"{env!("CARGO_PKG_VERSION")}</p></div><button class="icon-button" aria-label="Đóng quản lý phòng" on:click=move |_|client.close_panel()>"×"</button></header>
            <div class="sheet-content">
                <section class="settings-section"><h3>"Khách trong phòng"</h3>
                    <div id="guestPresence"><For each=move ||list(&client.snapshot.get().state,"presence") key=|p|p["slot"].to_string() children=move |p|{
                        let status=text(&p,"status");let online=status=="online";
                        let label=match status.as_str(){"online"=>"Đang online","offline"=>"Đã vào · offline","not_invited"=>"Chưa cấp link","not_joined"=>"Chưa vào phòng","expired"=>"Hết hạn","locked"=>"Đã khóa",_=>"Chưa rõ"};
                        view!{<div class="presence-row"><strong>{text(&p,"name")}</strong><span class:online=online><i aria-hidden="true"></i>{label}</span></div>}
                    }/></div>
                    <p class="help">"Trạng thái dựa trên hoạt động gần đây; offline có thể trễ khoảng 45 giây."</p>
                    <Show when=move ||!list(&client.snapshot.get().state,"delete_requests").is_empty()><div class="request-note"><p>"Có khách đề nghị xóa dữ liệu phòng."</p><button class="text-button" on:click=move |_|client.action("dismiss-request",json!({}))>"Bỏ qua đề nghị"</button></div></Show>
                </section>
                <section class="settings-section" hidden=move ||yes(&client.snapshot.get().state,"room_destroyed")><h3>"Tên & lời mời"</h3>
                    <label for="inviteDays">"Thời hạn link"</label><select id="inviteDays" prop:value=move ||client.days.get().to_string() on:change=move |ev|client.days.set(event_target_value(&ev).parse().unwrap_or(7))><option value="1">"24 giờ"</option><option value="3">"3 ngày"</option><option value="7">"7 ngày"</option></select>
                    <p class="help">"Link mới thay thế quyền cũ của khách. Thiết bị bổ sung dùng chung thời hạn."</p>
                    <For each={move ||list(&client.snapshot.get().state,"members").into_iter().enumerate().collect::<Vec<_>>()} key=|(slot,_)|*slot children=move |(slot,member)|view!{<Member client member index=slot/>}/>
                    <Show when=move ||!client.invite.get().is_empty()><div class="invite-result"><label for="inviteLink">"Link mời vừa tạo"</label><textarea id="inviteLink" rows="3" readonly prop:value=move ||client.invite.get()/><p class="help">{move ||client.invite_note.get()}</p><button class="primary" on:click=move |_|client.action("copy-invite",json!({"link":client.invite.get_untracked()}))>"Sao chép link"</button><p class="help">"Giữ kín toàn bộ link, kể cả phần sau dấu #."</p></div></Show>
                </section>
                <KeySettings client/>
                <HostRepairSettings client/>
                <details class="settings-section"><summary>"Tạo phòng khác"</summary><p class="help">"Lịch sử và quyền khách được tách riêng. Mỗi phòng tối đa 4 người."</p>
                    <form id="createRoom" on:submit=move |ev|{ev.prevent_default();client.action("create-room",json!({"name":room_name.get_untracked(),"guests":guests.get_untracked()}));}>
                        <label for="roomName">"Tên phòng"</label><input id="roomName" required maxlength="64" placeholder="Ví dụ: Bạn bè" prop:value=move ||room_name.get() on:input=move |ev|room_name.set(event_target_value(&ev))/>
                        <label for="guestCount">"Số khách"</label><select id="guestCount" prop:value=move ||guests.get().to_string() on:change=move |ev|guests.set(event_target_value(&ev).parse().unwrap_or(2))><option value="1">"1 khách + bạn"</option><option value="2">"2 khách + bạn"</option><option value="3">"3 khách + bạn"</option></select>
                        <button class="secondary" type="submit" disabled=move ||client.busy.get()||client.loading.get()>"Tạo phòng riêng"</button>
                    </form>
                </details>
                <details class="settings-section"><summary>"Thiết bị đang đăng nhập"</summary><p class="help">"Host giữ tối đa hai phiên. Trong phòng E2EE, thu hồi một thiết bị guest sẽ khóa cả lượt guest đó."</p>
                    <For each=move ||list(&client.snapshot.get().state,"sessions") key=|s|text(s,"id") children=move |session|{
                        let id=text(&session,"id");let slot=session["slot"].as_u64().unwrap_or(0);let name=text(&session,"name");let current=yes(&session,"current");
                        view!{<div class="device"><strong>{name}{if current{" · thiết bị này"}else{""}}</strong><p>{text(&session,"agent")}</p><small>{text(&session,"ip")}" · "{date(&session["seen"])}</small><button class="text-button danger-text" disabled=move ||client.busy.get()||client.loading.get()||(slot==0&&yes(&client.snapshot.get().key_ui,"registered")) on:click=move |_|{if confirm("Thu hồi phiên này? Với guest E2EE, cả hai thiết bị của guest sẽ mất quyền."){client.action("revoke",json!({"id":id,"slot":slot}));}}>"Thu hồi phiên"</button></div>}
                    }/>
                </details>
                <details class="settings-section"><summary>"Nhật ký truy cập"</summary><div class="events"><For each={move ||list(&client.snapshot.get().state,"events").into_iter().enumerate().collect::<Vec<_>>()} key=|(index,_)|*index children=|( _,event)|view!{<p><time>{date(&event["at"])}</time>" · "{text(&event,"kind")}" · "{text(&event,"ip")}</p>}/></div></details>
                <details class="settings-section danger-section" hidden=move ||yes(&client.snapshot.get().state,"room_destroyed")><summary>"Reset hoặc hủy phòng"</summary>
                    <p class="help">"Reset xóa dữ liệu phòng và quyền guest, giữ phòng cùng hai phiên host. Hủy phòng sẽ bỏ cả phòng. Không thể hoàn tác trong ứng dụng; backup và bản sao trên thiết bị có thể còn."</p>
                    <label for="rootProof">"Khóa gốc hoặc link host"</label><input id="rootProof" type="password" autocomplete="off" prop:value=move ||client.proof.get() on:input=move |ev|client.proof.set(event_target_value(&ev))/>
                    <label for="resetConfirm">"Nhập DELETE ROOM hoặc DESTROY ROOM"</label><input id="resetConfirm" autocomplete="off" prop:value=move ||client.confirmation.get() on:input=move |ev|client.confirmation.set(event_target_value(&ev))/>
                    <div class="danger-actions"><button id="reset" class="danger-button" disabled=move ||client.busy.get()||client.loading.get()||client.confirmation.get()!="DELETE ROOM" on:click=move |_|client.action("reset",json!({"proof":client.proof.get_untracked(),"confirm":client.confirmation.get_untracked()}))>"Reset · giữ phòng"</button><button id="destroy" class="danger-button" disabled=move ||client.busy.get()||client.loading.get()||client.confirmation.get()!="DESTROY ROOM" on:click=move |_|client.action("destroy",json!({"proof":client.proof.get_untracked(),"confirm":client.confirmation.get_untracked()}))>"Hủy phòng"</button></div>
                </details>
                <div class="sheet-feedback" aria-live="polite"><p class="success">{move ||client.notice.get()}</p><p role="alert">{move ||client.error.get()}</p></div>
            </div>
        </dialog>
    }
}

#[component]
fn App() -> impl IntoView {
    let client = Client::new();
    wasm_bindgen_futures::spawn_local(async move {
        match call::<Boot>("boot", json!({})).await {
            Ok(boot) => {
                client.room.set(boot.room.clone());
                let resume = !boot.repair && (!boot.has_link || boot.host_path);
                client.boot.set(boot);
                client.loading.set(false);
                if resume {
                    client.refresh();
                }
            }
            Err(failure) => {
                client.fail(failure);
                client.loading.set(false);
            }
        }
    });
    let poll = Closure::<dyn Fn()>::new(move || {
        if client.authenticated.get_untracked() {
            client.refresh();
        } else if client.boot.get_untracked().repair_pending {
            client.check_repair();
        }
    });
    if let Some(window) = web_sys::window() {
        let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
            poll.as_ref().unchecked_ref(),
            3000,
        );
    }
    poll.forget();
    view! {
        <main class="app-shell" class:is-guest=move ||!client.owner()>
            <header class="app-header"><a class="brand" href=move ||if client.boot.get().host_path{"/host"}else{"/"} aria-label="lowkye, trang chính">"lowkye"<span>"."</span></a><span class="brand-note">"Một chỗ để trò chuyện."</span>
                <Show when=move ||client.authenticated.get()><div id="identity" class="identity"><span class="avatar">{move ||text(&client.snapshot.get().state["me"],"name").chars().next().unwrap_or('·').to_uppercase().to_string()}</span><span>{move ||text(&client.snapshot.get().state["me"],"name")}</span><Show when=move ||!client.owner()><button id="logout" class="text-button" on:click=move |_|client.action("logout",json!({})) disabled=move ||client.busy.get()||client.loading.get()>"Rời phiên"</button></Show></div></Show>
            </header>
            <Show when=move ||client.authenticated.get() fallback=move ||view!{
                <section id="gate" class="gate"><span class="gate-mark" aria-hidden="true">"l."</span><p class="eyebrow">"LOWKYE / PHÒNG RIÊNG"</p><h1>"Chào bạn."</h1><p id="gateNote">{move ||if client.boot.get().repair {"Ghép lại host: dùng tab thường, đối chiếu mã trên Host 2 và phê duyệt tại PC. Link một mình chưa cấp quyền host."} else if client.boot.get().host_path {"Nếu phiên host đã mất, dùng PC còn đăng nhập để tạo link ghép lại. Link host cũ không mở thêm phiên sau khi đã ghim thiết bị."} else if client.boot.get().has_link{"Lời mời đã sẵn sàng. Vào phòng để bắt đầu trò chuyện."}else{"Mở link riêng của bạn để vào phòng trên thiết bị này."}}</p>
                    <button id="enter" class="primary" hidden=move ||!client.boot.get().has_link||client.boot.get().repair disabled=move ||client.busy.get()||client.loading.get() on:click=move |_|client.action("login",json!({}))>{move ||if client.busy.get(){"Đang vào phòng…"}else{"Vào phòng ↗"}}</button>
                    <button class="secondary" hidden=move ||client.boot.get().has_link||client.error.get().is_empty() disabled=move ||client.busy.get()||client.loading.get() on:click=move |_|client.refresh()>"Kiểm tra lại"</button>
                    <Show when=move ||client.boot.get().repair><button id="requestHostRepair" class="primary" hidden=move ||client.boot.get().repair_pending disabled=move ||client.busy.get()||client.loading.get() on:click=move |_|client.action("repair-request",json!({}))>"Yêu cầu ghép lại host"</button><Show when=move ||client.boot.get().repair_pending><p class="help">"Đang chờ PC phê duyệt. Mã trên thiết bị này:"</p><p id="repairFingerprint" class="mono">{move ||client.boot.get().repair_fingerprint}</p></Show></Show>
                    <Show when=move ||client.boot.get().host_path><p class="build-version">"Giao diện v"{env!("CARGO_PKG_VERSION")}</p></Show>
                    <p class="help gate-footnote">"Một cuộc trò chuyện nhỏ, trên máy chủ do chủ phòng chọn."</p>
                </section>
            }>
                <div id="room" class="workspace">
                    <Show when=move ||client.owner()><aside class="sidebar"><div class="sidebar-heading"><span>"PHÒNG CỦA BẠN"</span><button class="icon-button" aria-label="Mở quản lý và tạo phòng" on:click=move |_|client.panel.set(true)>"+"</button></div><RoomList client/><p class="sidebar-footnote">"Mỗi phòng là một cuộc trò chuyện riêng."</p></aside></Show>
                    <Conversation client/>
                </div>
                <Show when=move ||client.owner()><Management client/><RoomPicker client/></Show>
            </Show>
            <div class="feedback" aria-live="polite"><p class="success" hidden=move ||client.notice.get().is_empty()>{move ||client.notice.get()}</p><p id="error" role="alert" hidden=move ||client.error.get().is_empty()>{move ||client.error.get()}</p></div>
            <Show when=move ||client.busy.get()><div class="working" role="status">"Đang xử lý…"</div></Show>
        </main>
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    leptos::mount::mount_to_body(App);
    if let Some(loading) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("startup"))
    {
        loading.remove();
    }
}
