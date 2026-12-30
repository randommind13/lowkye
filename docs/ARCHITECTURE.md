# Architecture

Lowkye is one small chat service with one host and several private rooms. It is not a general messaging network.

## Components

| Component | Responsibility |
| --- | --- |
| crates/core | Roles, sessions, invitations, grants, room separation, limits, E2EE envelopes, and reset rules |
| crates/server | Native Axum HTTP, SQLite storage, initialization, and offline access-credential rotation |
| crates/edge | Workers Rust/Wasm adapter with D1 metadata and R2 snapshots |
| crates/ui | Leptos Rust/Wasm components, forms, navigation, and UI state |
| web | CSS, generated Wasm loader, WebCrypto/browser capability bridge, and photo processing |
| Reverse proxy | HTTPS; only an explicitly trusted proxy can supply client-IP headers |

The Rust core decides permissions on every protected request. The browser cannot choose its own role. Display names do not grant rights.

## Identity and rooms

The host uses two pinned browser sessions. These are cookie credentials, not hardware attestation. After enrollment closes, the owner link cannot create a replacement or third host session.

A room has the host and 1 to 3 guest slots. Each slot has a separate grant and deadline. A single-use invite creates a guest session. The host may allow a second guest device under the same grant and deadline. A new grant revokes old links and sessions.

The same slot number in different rooms is a different room identity. Guests cannot list other rooms or see host-only member, session, or activity data. Polling gives recent activity, not proof of reading.

## Storage

Native storage contains a bounded encrypted serialized catalog in SQLite. Additional rooms have their own encrypted inner snapshots and keys. Keys and control files require private filesystem access.

The cloud adapter stores catalog metadata and outer storage keys in D1, and encrypted snapshots in a private R2 bucket. It checks revisions before commit or response. Concurrent mutations use compare-and-swap and retry authorization after a conflict. Crashes can leave unreferenced encrypted objects for later cleanup.

There is no separate provider database per room. Every update rewrites a bounded snapshot. This design favors a small deployment over high throughput.

## Content and keys

Storage encryption uses XChaCha20-Poly1305. It is separate from E2EE and does not prevent a server with storage keys from reading legacy content.

After explicit activation, new text and photos use browser AES-256-GCM. The server stores opaque ciphertext and encrypted room-key envelopes. Host private keys remain in IndexedDB. Guest access secrets travel in private URL fragments. See E2EE.md for pairing, membership rekeying, and trust limits.

Static photos are normalized before E2EE. The server cannot inspect encrypted photo contents; recipients decrypt and validate locally. This is not antivirus scanning.

## Deletion and recovery

Reset replaces one room's active content, grants, media, and history. Host sessions, the host key vault, and other rooms survive. Encrypted-only rooms do not fall back to plaintext. Destroy removes the selected room while preserving host management.

Native reset uses a durable reset intent; restart completes it or refuses unsafe access. Cloud reset replaces active metadata and snapshots and deletes referenced old objects. Neither guarantees erasure of physical blocks, provider backups, external copies, or received content.

Access-credential rotation does not recover lost E2EE private keys. Replacing a key-holding host requires separate operator work. No recovery code is provided.

## Trust limits

The host controls access. The infrastructure operator controls deployment and serves browser code. A compromised endpoint or malicious browser code can defeat E2EE. Metadata stays visible to the server. No anonymity, hardware binding, forward secrecy, or independent audit is claimed.

