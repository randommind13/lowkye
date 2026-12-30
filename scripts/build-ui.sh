#!/usr/bin/env bash
set -euo pipefail
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
rustup target add wasm32-unknown-unknown
cargo build --locked --release -p lowkye-ui --target wasm32-unknown-unknown
bindgen_version=$(cargo tree --locked -p lowkye-ui --prefix none | awk '$1 == "wasm-bindgen" {sub(/^v/, "", $2); if (!found) {print $2; found=1}}')
if ! command -v wasm-bindgen >/dev/null || [[ "$(wasm-bindgen --version)" != "wasm-bindgen $bindgen_version" ]]; then
  cargo install wasm-bindgen-cli --version "$bindgen_version" --locked
fi
mkdir -p web/ui
wasm-bindgen --target web --no-typescript --out-dir web/ui --out-name lowkye_ui "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/lowkye_ui.wasm"
