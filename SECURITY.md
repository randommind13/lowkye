# Security

Lowkye is experimental and has not had an independent security audit. Do not treat it as a guarantee of anonymity or permanent deletion.

E2EE protects new messages only after device pairing and room activation. Old messages remain server-readable. Metadata is not E2EE. The server serves browser code, so malicious code from a compromised host can expose keys and content. There is no per-message forward secrecy or automatic E2EE key recovery.

Report a security issue privately to the repository maintainer, or use GitHub private vulnerability reporting if enabled. Do not post real guest links, owner keys, cookies, private messages, or live exploit details in a public issue. No public email address or response-time promise is provided.

Do not test third-party instances without permission. Use disposable local data for deletion and authorization checks.

Keep Cargo.lock, run the checks, and review current RustSec results. Historical results in docs/RUST_SECURITY_REVIEW.md do not replace a fresh audit. There is no long-term support commitment yet.

