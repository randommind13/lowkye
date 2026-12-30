# Release records

This source-only preparation does not include private development commit IDs,
provider version IDs, build logs, account names, or deployment screenshots.
It starts a new history. Earlier candidate version names in CHANGELOG.md describe
features; they are not published release tags or an assertion about a live service.

The current source version is 0.5.0-rc.4. It remains experimental.
No public stable release or tag is created by this preparation.

For every public release record:

- Version, immutable annotated tag, exact public source commit and PR.
- Check run URL, result, dependency audit date and remaining warnings.
- SHA-256 of each source or binary artifact and its build environment.
- Data and key compatibility, migration instructions and rollback limits.
- Results from a new disposable deployment and supported platform list.

Keep private deployment IDs and operator smoke-test logs outside the public repo.
A source tag, successful build, and active service are different records.
Follow RELEASING.md. Do not move published tags or import old development refs.
