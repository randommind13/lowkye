#!/usr/bin/env bash
set -euo pipefail
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
bash scripts/build-ui.sh
cargo fmt --all --check
cargo clippy -p lowkye-ui --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p lowkye-core -p lowkye --all-targets -- -D warnings
cargo clippy -p lowkye-edge --target wasm32-unknown-unknown -- -D warnings
cargo test --locked -p lowkye-core -p lowkye

# Browser WebCrypto is also exercised against a disposable real native server.
cargo build --locked -p lowkye
node --test scripts/test_e2ee.mjs scripts/test_e2ee_integration.mjs scripts/test_images.mjs
