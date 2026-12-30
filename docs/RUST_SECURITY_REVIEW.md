# Security checks and limits

This is an implementation record, not an independent audit. The source-preparation work does not certify that the application is safe for every use.

## Historical implementation evidence

The final E2EE implementation check on 2026-12-28 recorded:

- 54 shared-core Rust tests passed.
- 15 native SQLite/HTTP/operator tests passed.
- 8 Node tests passed, including a disposable real-server integration test.
- Rust formatting and native/Wasm Clippy checks passed.
- The Rust/Wasm build completed.

The integration test used two host sessions and guest access. It checked device pairing, fingerprint and validation-record checks, encrypted text/media exchange, server plaintext rejection, membership rekeying, room separation, and preserved host keys/sessions after Reset. Test stores were temporary.

Other Rust checks covered anonymous access, role restrictions, session and grant deadlines, single-use invites, concurrent redemption, input limits, inert text, photo normalization, trusted proxy handling, corrupt state, quota rollback, and reset-intent recovery.

These results are historical evidence. See PUBLIC_RELEASE.md for checks actually rerun during source preparation. No existing conversation was reset for release preparation.

## Dependencies

The earlier dependency pass upgraded native rusqlite to 0.44.0 and libsqlite3-sys to 0.41.0 after a bundled SQLite advisory. That historical audit reported no known vulnerability at the time.

It also reported an informational unmaintained warning for chrono 0.4.46 through workers-rs. This source preparation does not claim that warning is resolved or that today's dependency tree is clean. Run cargo audit against a fresh advisory database before a release.

## Important limits

- No independent protocol or application security audit.
- Browser E2EE applies only after setup, and only to new content.
- A server can serve malicious browser JavaScript. XSS and endpoint compromise can expose keys or plaintext.
- Metadata is not E2EE. Group sender identity still relies on server-authenticated sessions.
- No per-message forward secrecy, post-compromise security, Signal ratchet, or MLS claim.
- Cookies are bearer credentials; device limits do not provide hardware binding.
- No automatic recovery after losing both host browser keys.
- Reset and Destroy do not guarantee physical erasure or remove received copies.
- Pattern-based privacy scans cannot prove the absence of every possible secret or personal detail.
- Docker/ARM64 runtime, broad fuzzing, high load, and complete operator E2EE device replacement need further work.
- Request limits are not comprehensive DDoS protection.

Keep the service behind HTTPS, use a private data directory or private cloud storage, keep infrastructure access separate from room access, and use only your own disposable stores for destructive testing.


## Source preparation check (2026-12-30)

Cargo audit 0.23.0 checked the current Cargo.lock against advisory database commit
55fbfd28e673c42dbf029e5ad0271f8b8c68d22f. It reported zero known vulnerabilities
and two informational unmaintained warnings: chrono 0.4.46
(RUSTSEC-2026-0543) and paste 1.0.15 (RUSTSEC-2024-0436). Neither warning is
suppressed. Review upstream replacement options before a stable release. This
result is time-limited and does not assess unknown vulnerabilities. The weekly
dependency-audit workflow checks a fresh advisory database without deploy secrets.

The same first-party check reran formatting, Clippy, 83 Rust tests and 8 Node tests.
Privacy/release Python checks now total 14, including rejection of host-repair
capability links. Browser evidence is recorded in FRONTEND_QA.md. No live room
data or production credentials were used.
