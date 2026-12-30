# Implementation status

This file describes the Rust application shipped in this source package. It replaces older single-room design notes. See E2EE.md for browser key details.

## Rust browser interface

The interface is implemented in crates/ui with Leptos, compiled to WebAssembly, and served as same-origin static assets by both native and cloud adapters. The small JavaScript bridge preserves the existing WebCrypto modules, IndexedDB names, CryptoKeys, API protocol, and URL-fragment handling. Screens and UI state are owned by Rust. Browser JavaScript is still required. See FRONTEND.md.

## Rooms and access

One instance has one host and up to 10 rooms. A room has the host and 1 to 3 guest identities. Guest names, grants, history, media, requests, and logs are scoped to that room. A slot in another room is a separate identity.

Guests cannot list rooms or see the host's member settings, session list, IP logs, or activity panel. They can request deletion. Only the host can reset or destroy a room. There is no export UI or API.

Invites work once and support 1, 3, or 7 days. A guest gets one device by default. An extra-device invite needs a host action, shares the original grant deadline, and permits at most two devices. A new grant invalidates old invitations and sessions for that guest in that room.

Two host browser sessions are pinned. After enrollment closes, an owner link cannot add or replace a session. Migration pins the existing owner-session digests; a legacy state with no owner session fails closed. Cookies can still be stolen or copied: this is not hardware attestation. Lost cookies are not automatically replaced.

## Activity and revocation

The host can distinguish not invited, invited but not joined, recently online, joined but offline, expired, and locked guests. First admission is stored for the current grant. Activity is persisted at most once every 15 seconds. Online means an authorized session was seen within 45 seconds.

The browser polls every 3 seconds while active. Background throttling can delay updates. Activity is not proof of reading. Revocation applies on later protected requests after the state change commits; it cannot recall data already delivered or in flight.

## E2EE

Both host browsers must register and pair keys before room activation. Only new content is E2EE. Old text and photos remain server-readable under storage encryption and have a legacy label.

New rooms created by the updated UI require paired keys and become encrypted-only. The server rejects sends while key setup is incomplete. Membership changes require fresh room keys; sends can pause while no host browser is available.

Revoking one E2EE guest session invalidates that guest's whole grant and both sessions. Removing a host session that holds an E2EE key is blocked. Access-credential rotation is not E2EE key recovery or a complete host-device replacement workflow. There is no recovery code.

## Storage

The native server uses Axum and bundled SQLite. Application state is a bounded encrypted serialized snapshot. Additional rooms have independent encrypted inner snapshots and keys. Native control/key files need private filesystem access.

The cloud adapter uses workers-rs, D1 for catalog metadata and outer storage keys, and a private R2 bucket for encrypted snapshots. Mutations stage an object and compare-and-swap the metadata revision. Conflicts retry authorization on new state. Read-only responses check the revision before return. Interrupted writes can leave unreferenced encrypted objects pending cleanup.

Storage isolation is logical plus per-room encryption, not one provider database per room. Updates rewrite a bounded snapshot. Native serialized state is capped at 16 MiB; cloud state at 4 MiB. Most limits are in Rust Config rather than runtime settings.

Legacy photo limits are 5 MiB / 16 megapixels native and 2 MiB / 4 megapixels cloud. E2EE browser input is 2 MiB / 4 megapixels. Static JPEG, PNG, and WebP are normalized to JPEG with a maximum side of 1,280 pixels. The server cannot inspect E2EE plaintext photos. This is not antivirus scanning.

## Reset and Destroy

Reset requires the pinned host, owner proof, and DELETE ROOM. It removes the selected room's active messages, media, guest grants, invitations, sessions, logs, and requests. Room structure, both host sessions, host key records, and other rooms survive. An encrypted-only room stays encrypted-only.

Destroy requires owner proof and DESTROY ROOM. It removes the selected room while keeping host management and other rooms. Destroying the main room leaves a host-only management shell.

Native reset writes a durable reset intent, closes and replaces the encrypted database and key, and processes the old DB/WAL/SHM namespace. Restart completes a committed reset intent before serving data; corrupt state or failed recovery rejects access.

Cloud reset replaces metadata/snapshots and deletes referenced old objects. It does not physically drop the shared D1 database. Old provider backups can retain storage keys and ciphertext. Restoring D1 alone may not recover an already deleted R2 snapshot.

No physical or guaranteed cryptographic erasure is claimed. Recipient copies, old device keys, snapshots, memory, filesystem remnants, and external backups remain separate concerns.

## Remaining work

Independent security review, broad fuzzing, load/concurrency assessment, full migration tooling, automatic retention, scheduled backup procedures, external key management, complete operator E2EE recovery/replacement procedures, and Docker/ARM64 execution are not certified. Historical test counts and dependency warnings are in RUST_SECURITY_REVIEW.md. Current source-release checks are in PUBLIC_RELEASE.md.


## Host browser repair

A surviving host browser plus the original owner proof can approve replacement of
the other host slot. A pending applicant has no room authority. Two trusted browser
records survive session removal. See HOST_RECOVERY.md for the five-minute handoff,
comparison code and client-side E2EE wrapper transfer. This is browser-slot
management, not hardware identification or a recovery code for lost encryption keys.
