# Working in lowkye

- This is a Rust server/core with a Leptos Rust/Wasm browser UI and a small WebCrypto/browser capability bridge. Build the UI with scripts/build-ui.sh before compiling the server/core.
- Read docs/IMPLEMENTATION.md before assuming every planning requirement is implemented.
- Keep all authority checks in Rust. Never add a browser-only admin check or a production test-login bypass.
- Run scripts/check.sh for changed Rust behavior; use temporary stores for reset tests.
- Live destructive checks must be confined to disposable data created for the explicitly authorized test workflow. Never delete an existing user's conversation as a test.
- Preserve privacy: no root keys, raw invite tokens, cookies, private messages, data volumes or secret-bearing files in source or logs.
- Keep the repository private unless the owner explicitly requests visibility changes.
- Report filesystem/provider/snapshot/backup deletion limits and remaining dependency warnings honestly.
