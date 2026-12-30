# Public source baseline

Prepared 2026-12-30 from the reviewed 0.5.0-rc.4 source.
This new repository contains a clean source baseline, not private development
history. The project uses the MIT license. No live configuration, runtime data,
owner links, provider IDs, old commits or personal commit identities are included.
Publishing from a personal GitHub account still makes that account visible.

The baseline passed 83 Rust tests, 8 Node tests, 14 Python tests, formatting,
native/Wasm Clippy and 31 real Chromium acceptance criteria using disposable data.
A fresh cargo audit reported zero known vulnerabilities and two unmaintained
warnings (chrono and paste). See RUST_SECURITY_REVIEW.md for scope and limits.
This is a first-party review, not an independent security audit.

Privacy checks covered the full source and a private deployment deny-list kept
outside this repository. No findings were reported. Pattern scans cannot prove
the absence of every secret or identifying detail. Source exports contain fixed
ZIP metadata and an integrity manifest, not a signature.

Read SELF_HOST.md, SUPPLY_CHAIN.md and RELEASING.md. Public CI must have no
production credentials or deployment integration. Operators own their resources,
credentials and backups. Repository branch/tag protection requires GitHub settings;
committing a guide does not enable it. Do not copy old development refs or data.
Docker/ARM64 execution is not certified by this preparation.

## Export source

```bash
python3 scripts/privacy_check.py
python3 scripts/source_release.py --output ../lowkye-source.zip
```

Use a private --deny-file for deployment-specific checks. Never commit it.
Keep third-party attribution. A source cleanup does not revoke exposed credentials.
