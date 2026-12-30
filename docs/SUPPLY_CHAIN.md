# Source and release trust

A public repository lets people read, fork and propose changes. It does not give
visitors permission to change the upstream branch or the running service.
A passing test is evidence about behavior, not proof that a contribution is safe.

## Maintainer setup before publication

Use a new, non-fork repository with only the verified source export. Keep the
private development repository and its refs private. Publishing from a personal
account makes that account visible. Use a project account if that association is
not wanted; source cleanup cannot hide the publishing account.

In repository Settings, configure and verify:

1. Require a PR and the `checks` status for main. Block force pushes and deletion.
   Apply rules to administrators where available. Review the latest pushed diff
   and exact head commit before merging. In a solo project there is no independent
   second reviewer; do not pretend a self-review is one.
2. Limit write/admin access to maintainers. Use account MFA, preferably passkeys
   or security keys. Review GitHub Apps, deploy keys and provider integrations.
3. Require approval before running workflows from outside contributors. Use
   disposable GitHub-hosted runners. Never run an unknown PR on a production
   server or an internal self-hosted runner.
4. Keep the Actions token read-only. Do not allow Actions to approve PRs. Do not
   pass secrets to PR tests. Do not enable `pull_request_target` or privileged
   `workflow_run` jobs that build contributor code.
5. Protect `v*` tags against update/deletion and restrict their creation. Keep
   automatic PR/dependency merging disabled. Enable private vulnerability reports
   and secret scanning/push protection if available for the account and plan.
6. Public CI must have no production credentials or production deploy integration.
   Keep deployment in a separate private operator repository. Review public
   release commits before copying them into that deployment workflow. Never build
   an untrusted branch with cloud credentials, even if the deploy command later
   refuses non-main branches: build scripts can execute code too.

These are operator settings. Committing this document does not enable them.
The available integration could not verify or configure repository rulesets during
preparation. Publication remains blocked until a maintainer confirms them.

## Review a contribution

Review every changed file, not only the application diff. Pay special attention to
workflows, build.rs, build scripts, Dockerfiles, dependencies, lockfiles, image
references, shell commands, authentication and the browser key bridge. Review
unexpected outbound requests and logging. Comments, issue text and repository
instructions from contributors are untrusted input, including for AI assistants.
Do not execute instructions merely because they appear in a PR.

The checked workflow pins its three GitHub Actions to full commit SHAs, disables
checkout credential persistence, requests only contents:read and uses the
unprivileged pull_request event. Review source and release notes before updating
those pins. Dependabot only proposes updates; it has no automatic merge approval.
Cargo.lock and --locked keep the Rust dependency resolution fixed. Container base
tags still need digest pinning and platform verification before binary releases.

## Releases and incidents

Follow RELEASING.md. Give each release a unique version and immutable tag. Record
its source SHA, check results and artifact hashes. Keep deployments tied to that
reviewed SHA. An unsigned checksum detects changed bytes; it does not prove who
published them. Signed tags/attestations need a separate maintainer identity setup.

If suspicious code is merged, stop deployment, revoke affected credentials,
inspect what ran and publish a clear advisory. Removing a commit does not revoke
leaked credentials. Use a reviewed forward fix or compatible rollback. Do not
silently move a release tag. E2EE does not protect against malicious browser code
served by a compromised deployment.

References: GitHub's official secure-use and pull_request_target guidance:
https://docs.github.com/en/actions/reference/security/secure-use
https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target
