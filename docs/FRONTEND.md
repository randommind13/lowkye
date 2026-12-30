# Rust browser interface

The interface is written in Rust with Leptos CSR and compiled to WebAssembly. The visual design uses a quiet dark background, readable text, a room list, and a separate management panel. Guests see the conversation and a deletion-request action. No paid service, analytics, external fonts, or public sign-up is added.

## Code boundaries

- `crates/ui/src/lib.rs`: components, reactive state, forms, navigation, polling, feedback, and native dialog behavior.
- `web/style.css`: responsive layout, colors, focus states, and reduced-motion support.
- `web/app.js`: loads the compiled UI and installs its browser bridge.
- `web/bridge.mjs`: same-origin API transport, browser file/clipboard capabilities, and existing E2EE operations. It does not render the interface.
- `web/e2ee.mjs`, `web/keys.mjs`, and `web/images.mjs`: existing WebCrypto, IndexedDB, and photo modules. Their key protocol and storage names are preserved.
- `crates/core`: all server authority and access rules. UI visibility does not grant access.

This is a Rust UI, not a claim that every browser capability is rewritten in Rust. HTML and CSS are still the browser's display model. Key operations remain on the device; there are no server-rendered plaintext messages or private keys.

## Build

```bash
bash scripts/build-ui.sh
cargo build --locked -p lowkye
```

The script installs the Wasm target and the wasm-bindgen CLI matching Cargo.lock. It writes generated assets to `web/ui`, which is ignored by Git and source-release packaging. Build the frontend before the server because the Rust core embeds the generated assets. Cloud, Docker, and main check scripts include this step.

Only the build needs the Rust frontend toolchain. A deployed native binary embeds its assets; there is no separate Node server. The browser needs JavaScript, WebAssembly, IndexedDB, and WebCrypto. E2EE requires an HTTPS secure context; loopback is used only for local tests.

The CSP permits same-origin scripts and `wasm-unsafe-eval` for WebAssembly compilation. It still rejects inline scripts and JavaScript eval. UI assets carry no cookies or credentials and do not bypass API authorization.

## Existing users

The origin, cookies, API endpoints, host pins, URL fragments, IndexedDB database, and key names stay the same. There is no data or key migration. Do not clear browser storage when updating. The two host devices must still pair before enabling E2EE. Lost keys are not recovered by changing the UI.

Old content remains labeled. Reset and Destroy keep their existing authorization and deletion limits. Switching rooms clears the draft and invitation display. A revoked guest returns to the entry screen and the rendered conversation is removed. This does not recall recipient copies.

## Browser checks

Install Playwright as optional developer tooling and provide a compatible Chromium executable:

```bash
python3 scripts/test_ui_browser.py --browser /path/to/chromium --output outputs/ui-qa
```

The script starts a real native server on loopback with a new temporary store. It accepts no production store or URL. It creates two host browser contexts and a guest, pairs actual browser keys, exchanges encrypted text and a normalized photo, checks room isolation, and resets only its disposable room. Screenshots contain synthetic conversation data. Credentials are redacted from failure reports.

The acceptance report is written to `outputs/ui-qa/ui-qa.json`, outside source distributions. A successful build alone does not pass browser acceptance. See the change's QA report for actual results and limitations.

The review is performed by one agent in separate implementation and browser-check passes, not an independent security audit. Actual mobile-device performance, Safari/Firefox coverage, Docker execution, and ARM64 runtime remain separate validation work.

## Room navigation

The host can use the sidebar or the **← Phòng** button in the conversation
header. The button opens a room picker on desktop and mobile. Background polling
does not disable room buttons or replace an unchanged room list. A room choice
made while loading is applied after the in-flight request finishes. Guest views
do not include this navigation.

Background state refresh has its own transport flag. It does not set the foreground
loading flag used by buttons. A user action selected during refresh is queued and
serialized after that request; authentication loss discards it. Initial entry and
room navigation still use foreground loading, and writes still have a busy state.

Host room management shows the compiled frontend package version. Use it to
distinguish a refreshed old deployment from the current release candidate. It is
a UI version, not a provider deployment ID or proof of source commit.

Room selectors change their selected color immediately. They have no color
transition or hover fill, so pointer/touch hover does not flash another fill
while switching rooms. Keyboard focus outlines remain visible.

The global pause control is not disabled by foreground room navigation. A pause
selected during a room load is serialized after that load. Room-scoped content
and management actions still respect foreground loading and explicit busy state.
