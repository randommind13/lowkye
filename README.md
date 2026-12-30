# Lowkye

A small, self-hosted web chat for private rooms.

One host controls who can join. Guests open a private link in a browser. They do not need an email address, phone number, or public account.

Lowkye is experimental and has not had an independent security audit. It is built for a few people, not a company-wide chat service.

## Features

- One host can manage up to 10 separate rooms.
- Each room has the host and 1 to 3 guests: at most 4 people.
- The same guest slot in two rooms has separate access and history.
- Guest links work once and expire after 1, 3, or 7 days.
- A guest gets one browser session by default. The host can allow a second device.
- The host has two pinned browser sessions. After enrollment closes, the owner link alone cannot create a third session or replace a lost one. Replacement requires approval from the surviving host.
- The host can see recent guest activity, lock guests, and remove sessions.
- Guests have a simple chat screen and can request deletion. Only the host can reset or destroy a room.
- Text and static photos are supported. There is no data export UI or API.
- Browser end-to-end encryption (E2EE) is available for new messages after setup.

This is a small, host-managed chat. It is not a federated messenger, a peer-to-peer service, or an anonymous network. There are no calls, public directories, bots, or contact discovery.

## How it works

The server is Rust. The browser interface is written in Rust with Leptos and compiled to WebAssembly. CSS controls its appearance. A small JavaScript bridge keeps the existing WebCrypto and browser key storage. Node.js is not needed to run the server; it is used for developer tests.

| Part | Job |
| --- | --- |
| Rust core | Sessions, roles, invitations, rooms, limits, and reset rules |
| Native server | Axum HTTP server and encrypted SQLite storage |
| Cloud adapter | Rust/Wasm on Cloudflare Workers, D1 metadata, and private R2 snapshots |
| Rust/Leptos browser UI | Screens, forms, navigation, polling, and interaction state |
| Browser capability bridge | WebCrypto, IndexedDB keys, file handling, and API transport |

Room separation is logical and uses separate encrypted room snapshots. There is not a separate provider database for each room. Each change rewrites a small, bounded encrypted snapshot.

## Run on your own server

You need a current stable Rust toolchain, a C compiler for bundled SQLite, and an HTTPS reverse proxy. On Debian or Ubuntu, install build-essential, pkg-config, and ca-certificates first.

```bash
bash scripts/build-ui.sh
cargo build --locked --release -p lowkye
./target/release/lowkye init --data ./data --origin https://chat.example.com --owner-name Owner
./target/release/lowkye serve --data ./data --bind 127.0.0.1:8080
```

Use your own HTTPS domain instead of chat.example.com. Configure the reverse proxy before opening the chat. Keep port 8080 private.

Initialization creates `data/owner-link.txt`. Read it privately on your server. Do not commit it, send it to a URL shortener, or put it in logs. Open it in the two host browsers you want to keep. Cookies are bearer credentials, not hardware-bound identities. Clearing browser data can lose a pinned session.

For Cloudflare setup, read [CLOUDFLARE.md](docs/CLOUDFLARE.md). Every deployment needs its own resources, origin, and fresh credentials. No working owner link or live configuration is included.

Docker and Compose examples are included. Container execution and ARM64 support still need verification; included files are not proof that they were tested.

```bash
cp .env.example .env
# Set CHAT_DOMAIN in .env and configure DNS for your own domain.
docker compose build
docker compose run --rm app init --origin https://chat.example.com --owner-name Owner
docker compose up -d
```

The example proxy uses a fixed private container network. If you change it, also update LOWKYE_PROXY_IP. Only trust forwarded client-IP headers from the configured proxy.

The first frontend build installs the matching wasm-bindgen CLI if needed. Building from source needs internet access to download Rust dependencies. Operators do not need Node.js to run the compiled app. See [FRONTEND.md](docs/FRONTEND.md) for architecture and UI checks.

## Set up E2EE

1. Open the two pinned host browsers and initialize a device key on each.
2. Copy the public fingerprint from the second browser. Verify it in the first browser before pairing.
3. Enable E2EE for the selected room. Issue new guest links after activation.

The interface currently uses Vietnamese labels. Open **Quản lý phòng**, then **Mã hóa & thiết bị host**. The main buttons are **Khởi tạo khóa thiết bị này**, **Sao chép mã đối chiếu**, **Ghép khóa với thiết bị đã xác minh**, and **Bật E2EE từ tin mới**.

New text and photos are encrypted in the browser with AES-256-GCM. The server keeps ciphertext and encrypted key copies. Private host keys stay in the two browsers. Guest links carry a separate access secret after #; the application does not send it to its authentication API. Keep the whole invitation private.

Old messages are not converted. They remain server-readable under storage encryption and have a legacy label. There is no recovery code or private-key export. **If both host browsers lose their keys, the application cannot recover their E2EE history.** A guest may still have content already shared with them.

There is no per-message forward secrecy or post-compromise security. Metadata, such as names, times, IP addresses, activity, and sizes, is not E2EE. A compromised device, XSS, or malicious JavaScript served by the host can expose content. Read [E2EE.md](docs/E2EE.md) before relying on it.

## Pause the whole instance

Use **Tạm dừng chat** in the host header to pause all rooms. Guests lose API access until a pinned host chooses **Bật lại chat**. Data and existing session deadlines are kept. This is an application pause, not a shutdown of the server or Git repository. See [AVAILABILITY.md](docs/AVAILABILITY.md).

Photo context menus and drag-saving are disabled in the UI. This cannot prevent screenshots or extraction by a recipient who can view the photo.

## Remove access or room data

Locking a guest revokes their active sessions and unused links in that room. The server rejects later requests after the change is saved. An active guest screen normally notices on its next 3-second poll; background browsers may take longer. Already delivered content cannot be recalled.

In an E2EE room, revoking one guest device invalidates that guest's whole grant, including its other device. A host browser must create a fresh room key after membership changes. Sending can pause while both hosts are offline. Direct removal of a key-holding host session is blocked; use the approved [host browser replacement procedure](docs/HOST_RECOVERY.md).

**Reset** empties one room and keeps its structure, both host sessions, and other rooms. **Destroy** removes the selected room; host management remains. Both require host authorization, owner proof, and a typed confirmation.

Neither action guarantees physical erasure. Backups, provider snapshots, old storage keys, browser caches, downloads, and screenshots may remain. Never drop the shared D1 database to remove one room. See [IMPLEMENTATION.md](docs/IMPLEMENTATION.md).

## Limits

- Text: up to 2,000 Unicode characters per message.
- E2EE photo input: static JPEG, PNG, or WebP, up to 2 MiB and 4 megapixels. The browser converts it to JPEG with a maximum side of 1,280 pixels before encryption. Original filenames and EXIF bytes are not sent.
- Encrypted state: 16 MiB on the native server; 4 MiB on the cloud adapter. Photos count toward the limit.
- No public sign-up, password login, passkeys, MFA, scheduled backups, or automatic retention.
- The native rotate-owner command changes access credentials. It does not recover lost E2EE keys or provide automatic E2EE host-device replacement.

## Development

Use Rust with the Wasm target, Python 3 for release checks, and a recent Node.js with WebCrypto support for browser-module tests.

```bash
bash scripts/check.sh
python3 -m unittest discover -s scripts -p test_privacy.py
python3 scripts/privacy_check.py
cargo audit
```

Destructive tests must use temporary data. Do not run them against real conversations. Read [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), and [TEST_PLAN.md](docs/TEST_PLAN.md).

The previous candidate validation passed 83 Rust tests, 8 Node tests, 13 Python release tests, and 31 real-browser acceptance criteria. See [FRONTEND_QA.md](docs/FRONTEND_QA.md) for scope and limits. These results are not a security certification. The earlier source-release review is in [PUBLIC_RELEASE.md](docs/PUBLIC_RELEASE.md). Dependency warnings and untested areas are listed in [RUST_SECURITY_REVIEW.md](docs/RUST_SECURITY_REVIEW.md).

## Similar projects

Self-hosted messaging already exists. Snikket, SimpleX, Chitchatter, Element/Matrix, and hack.chat solve related problems. Lowkye focuses on a small browser room with one host, short-lived access, and strict session limits. It does not claim to be the first or more secure than those projects. See [RELATED_PROJECTS.md](docs/RELATED_PROJECTS.md).

## Source release

Do not make the old development repository public: its history contains private deployment details. Export reviewed source and start a new, non-fork repository with a new history. Do not copy old branches, tags, runtime data, or credentials. Read [PUBLIC_RELEASE.md](docs/PUBLIC_RELEASE.md).

Licensed under [MIT](LICENSE). Dependency licenses remain their own; preserve required third-party notices when distributing binaries.


## Versions and maintenance

See [release procedure](docs/RELEASING.md), [release records](docs/RELEASES.md),
[changelog](CHANGELOG.md), and [roadmap](docs/ROADMAP.md).

If a host browser loses its login, see [host browser recovery](docs/HOST_RECOVERY.md).
Keep the surviving browser and the original owner access link.

Before publishing or accepting changes, read [supply-chain controls](docs/SUPPLY_CHAIN.md) and the [self-host guide](docs/SELF_HOST.md).
