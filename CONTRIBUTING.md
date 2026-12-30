# Contributing

Please keep changes small and explain what a user will notice.

1. Read docs/IMPLEMENTATION.md, docs/E2EE.md, and SECURITY.md.
2. Keep authorization, roles, grants, and room rules in the Rust core. Hiding a button is not access control.
3. Keep browser key operations on the device. Do not send plaintext content keys to the server.
4. Use temporary stores for destructive tests. Never reset a real conversation as a test.
5. Run bash scripts/check.sh, Python release tests, and the privacy scan. Report what passed and what could not run.
6. Review cargo audit output. Do not hide dependency warnings.
7. Never commit keys, cookies, live links, real names, deployment IDs, chat databases, backups, or local configuration. Use reserved example domains and synthetic test data.
8. Keep security limits in the documentation. Do not claim physical erasure, anonymity, or independent audit without evidence.

The interface is currently Vietnamese. Documentation should use plain English. Translations are welcome when they preserve behavior.

The project uses the MIT license. Contributions must be compatible with it.


All changes go through a reviewed PR. Read [SUPPLY_CHAIN.md](docs/SUPPLY_CHAIN.md).
Dependency updates are proposals, not permission to merge or deploy. Never ask for
production credentials in an issue or PR. Do not run contributor code with them.
