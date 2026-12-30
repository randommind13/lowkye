# Browser E2EE v1 — scope, keys and deletion

This document describes browser E2EE on the native server and the Cloudflare Rust/Wasm adapter. Operators provide their own deployment and credentials.

## Activation and compatibility

E2EE is activated explicitly by a pinned host after both existing host browsers register and pair their device keys. No existing plaintext history is re-encrypted, erased or claimed retroactively confidential. Old text/images remain server-readable under the existing storage encryption and receive a legacy label. New messages after room activation are E2EE; the Rust server rejects plaintext for an encrypted-only room. New rooms created through the new UI require paired host keys and enable E2EE immediately after creation; during the setup interval, writes fail closed.

Enabling an existing room invalidates its guest links/sessions while preserving history and host sessions. Guests must receive fresh invitations containing their access secret in the URL fragment. The guest explicitly redeems the single-use authentication token; only that token goes to the authentication API. The separate E2EE access secret is imported into browser IndexedDB and is never sent to the server. Both admitted guest devices share the identity's access key.

## Host device keys — no recovery code

Each of the two pinned host browsers generates its own RSA-OAEP-3072/SHA-256 device keypair through WebCrypto. Its private CryptoKey is non-extractable and stored through IndexedDB structured cloning. No private-key export, recovery code, server-side private-key copy, or root-login-token derivation is implemented. This is browser storage, not hardware attestation; browser profile/OS compromise or browser data eviction can still lose/expose capability. Persistent storage is requested where supported, but durability cannot be guaranteed.

The first host generates an independent random 32-byte wrapping secret locally. Server records contain RSA-encrypted copies for the two registered public keys plus an AES-GCM encrypted validation value. Device keys and a local pin of the vault ID/validation record anchor later key loading. A changed validation record is rejected rather than silently accepting another master key. The public pairing fingerprint binds the recipient public key, vault ID and validation record. On the already initialized host, the user must enter the fingerprint copied from the other actual host browser before wrapping the secret for that device. There is no raw secret/recovery-code display. Public fingerprints are not decryption keys.

After each reload, a host decrypts its encrypted wrapping-secret copy using its local private key, verifies the pinned validation record, and imports an in-memory non-extractable AES key. Raw temporary arrays are overwritten on a best-effort basis; JavaScript/browser memory erasure is not guaranteed. Loss of both host browsers' private keys makes their E2EE content unrecoverable by the application, even with the owner login link and server backups. A surviving guest may still have content/keys it was granted; the application does not provide a host recovery workflow via guests.

## Content and membership

Each room key epoch uses a fresh random 32-byte AES-256-GCM key. Encryption runs in the sender's browser and decryption in each recipient browser. WebCrypto generates a random 96-bit nonce per part and uses a 128-bit authentication tag. Associated data binds the protocol/version, room ID, key epoch, message ID, authenticated sender slot and text/image part. Rust binds the stored sender to its authenticated session and rejects duplicate message IDs, wrong epochs, reused retained nonces, plaintext fields, invalid envelopes and oversized ciphertext. Server cannot validate a ciphertext's plaintext or authenticate its AEAD tag itself.

A random per-guest-grant access secret wraps room keys for that identity, while the host wrapping secret protects owner copies and guest access-secret copies. The server stores only these encrypted key envelopes. Guest state contains only envelopes for that guest's current grant; host envelopes and other guests' access-key envelopes are omitted. Current guests receive rewrapped historical E2EE epochs to retain the room's existing history semantics.

The server calculates a membership digest from current, non-expired grants. A new grant, expiry, lock or E2EE guest revocation causes sends and invitation redemption to stop until a host browser produces a new room key and wraps it only for current grants. There is no plaintext fallback. Expiry can therefore temporarily pause new messages while both host browsers are offline. Revoking one E2EE guest device invalidates that guest's entire grant and both sessions, because both devices shared its grant secret; the host must re-invite the devices that should remain. Direct host-session revocation is blocked after a host key vault exists: replacing/removing a key-holding host requires an operator-managed key rotation, not just deleting a cookie row. No automatic third host key registration is permitted.

## Images

Before encryption, the browser limits source bytes and dimensions, rejects unsupported/animated formats, decodes and re-encodes static JPEG/PNG/WebP into JPEG up to 1280 pixels on either side. Filename and source EXIF bytes are not sent. E2EE input limits are 2 MiB/4 megapixels. Server stores opaque encrypted image bytes and returns them as application/octet-stream under normal authorization. The recipient decrypts locally, checks JPEG dimensions before display, and creates a browser-local blob URL. Object URLs are revoked on room changes/refresh/reset. This is not antivirus scanning or a proof that browser image decoders are vulnerability-free.

## Reset, Destroy and forensic recovery

Reset keeps the room name, guest slot names/count, both host sessions, the owner device-key registry and other rooms. It removes messages, media, admission markers, room logs, guest grants/sessions and room key envelopes from current application state. An encrypted-only room stays encrypted-only while its host generates a fresh epoch. Destroy removes the selected room instead of retaining its structure. The existing outer snapshot encryption and provider cleanup still run.

Neither operation physically drops the shared D1 database. The application uses D1 for catalog metadata/outer storage keys and R2 for encrypted snapshots, so restoring D1 alone does not necessarily recover a deleted R2 snapshot. Provider historical snapshots, object copies, filesystem/WAL remnants in native deployments, external backups, recipient caches/downloads and screenshots must be considered separately.

Old storage-encryption keys may exist in old D1 backups alongside old R2 references. E2EE adds a separate key layer whose plaintext keys are absent from the server, so a read-only D1/R2 leak does not by itself disclose new E2EE content. Existing legacy plaintext remains a distinct exposure. This is not guaranteed cryptographic erasure: old encrypted key envelopes plus surviving device private keys, or recipients' cached keys/plaintext, can still enable reading historical copies. Destroy does not remotely erase recipient devices. There is no per-message forward secrecy, post-compromise security, Signal Double Ratchet or MLS claim.

## Trust boundary and validation

This is a custom application key-distribution design built on standard WebCrypto primitives; it has not undergone independent protocol/security review. The server still controls authorization/metadata and serves client JavaScript. A server that delivers malicious JavaScript, an XSS/browser compromise, or an already compromised endpoint can defeat this web E2EE boundary. Metadata such as member names, times, IP/activity and ciphertext sizes is not E2EE. Group sender identity still depends on the authenticated server channel; this is not independent signed-message identity verification.

`bash scripts/check.sh` runs Rust formatting/Clippy/native tests, WebCrypto envelope tests, image-header limits, and an integrated disposable native server with two genuine owner sessions and a guest. That test pairs devices, rejects a wrong fingerprint and a substituted validation record, transfers encrypted text and opaque image bytes, verifies absence of plaintext in state/payloads, rejects plaintext/reused nonces/wrong epochs, rekeys on revocation, checks two-device persistence across Reset, and retains another encrypted room. Source privacy and the Cloudflare Wasm build are checked separately. No existing production conversation is used for destructive tests. Pairing and performance must also be tested on the operator's actual host browsers; deployment does not silently activate E2EE.

Official references:
- https://www.w3.org/TR/webcrypto/
- https://developers.cloudflare.com/d1/reference/time-travel/
- https://www.sqlite.org/pragma.html#pragma_secure_delete
- https://developers.google.com/speed/webp/docs/riff_container

