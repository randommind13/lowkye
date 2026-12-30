#!/usr/bin/env bash
set -euo pipefail
bash scripts/build-ui.sh
export WASM_BINDGEN_BIN="${CARGO_HOME:-$HOME/.cargo}/bin/wasm-bindgen"
worker-build --release --no-opt crates/edge
mkdir -p dist/server dist/.openai
# worker-build emits a graph of generated JS plus the compiled Rust Wasm module.
cp -R crates/edge/build/. dist/server/
cp .openai/hosting.json dist/.openai/
node scripts/edge-adapter.mjs
