#!/usr/bin/env bash
set -euo pipefail
if ! command -v cargo >/dev/null; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/lowkye-rustup.sh
  sh /tmp/lowkye-rustup.sh -y --profile minimal --default-toolchain stable
fi
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
python3 scripts/release_gate.py clear
PYTHONPATH=scripts python3 -m unittest test_privacy test_release_gate
python3 scripts/privacy_check.py
bash scripts/check.sh
cargo install worker-build --version 0.10.0 --locked
export WASM_BINDGEN_BIN="$(command -v wasm-bindgen)"
worker-build --release --no-opt crates/edge

# Seal only after every check and the Worker build succeeded.
python3 scripts/release_gate.py seal
