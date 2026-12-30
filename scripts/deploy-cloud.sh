#!/usr/bin/env bash
set -euo pipefail
# Non-production branches must never run the production deploy command.
if [[ "${WORKERS_CI:-0}" == "1" && "${WORKERS_CI_BRANCH:-}" != "main" ]]; then
  echo "Production deploy refused: Workers CI branch must be main." >&2
  exit 1
fi
python3 scripts/release_gate.py verify
python3 scripts/cloud-config.py
test -f crates/edge/build/index.js
npx --yes wrangler@4 deploy --config wrangler.json --keep-vars
