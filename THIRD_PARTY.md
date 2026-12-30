# Third-party dependencies

This source package contains the project's own source and configuration examples. It does not vendor Rust crates, Node packages, container images, or compiled Wasm/binaries.

Cargo.lock records exact Rust dependency versions and checksums. Cargo.toml files list direct dependencies. Rust, Axum, Tokio, SQLite bindings, workers-rs, image codecs, and cryptography libraries have their own license terms.

Do not remove copyright or license notices from dependency source. If you later distribute a binary, container, or vendored dependency tree, collect the applicable licenses and notices for that exact artifact. This note is not a complete license audit.

The project's own license is still pending. No third-party license grants permission for the project's own code by itself.
