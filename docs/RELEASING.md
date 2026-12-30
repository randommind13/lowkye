# Releases and hotfixes

## Branches and versions

- main is the reviewed integration and current production deployment branch.
- feat/* and chore/* are short-lived work branches. Open a PR into main.
- hotfix/* starts from the exact confirmed live release tag or commit.
- v0.5.0-rc.1 is a candidate tag; v0.5.0 is a stable tag.
- Use patch versions for compatible fixes, minor versions for features, and major
  versions for breaking changes. Before 1.0, explicitly document every breaking change.
- Never move or delete a published tag. Fix a bad release with another version.

The workspace version in Cargo.toml is the version source. Update the four local
package entries in Cargo.lock and CHANGELOG.md in the same PR.

## Normal release

1. Work on a branch. Update the version and changelog; state data/key compatibility.
2. Run scripts/check.sh, the Python checks, and the real browser test.
3. Open a PR. Review its changes and check results before merging.
4. Merge to main. Cloud builds run the checks again before building the Worker.
   The deploy script rejects missing or stale checked artifacts, and refuses
   production deployment from non-main Workers CI branches. Use a separate preview
   command and isolated preview resources.
5. Check the provider build attempt, active deployment and production smoke checks.
   Keep existing browser storage: clearing it can lose pinned sessions and keys.
6. Record evidence in docs/RELEASES.md. Use a trusted Git checkout containing the
   actual remote history to create an annotated tag on the checked source commit:

   git tag -a v0.5.0-rc.1 SOURCE_COMMIT -m "Lowkye 0.5.0-rc.1"
   git push origin refs/tags/v0.5.0-rc.1

   Check Cargo.toml at SOURCE_COMMIT first. Replace the version for later releases.
   Never tag a synthetic local import as if it were the remote production commit.
   A tag does not deploy by itself with the current provider configuration.

## Hotfix

Start hotfix/SHORT_NAME from the confirmed live tag/commit. Make the smallest
compatible fix, bump the patch version, add a regression check, and open a PR.
If main has moved beyond production, use a separate release branch and explicitly
configure its deployment; do not accidentally ship unrelated main changes.
After deployment, bring the fix back to main and update the release record.
Do not paste changes directly into a provider dashboard as the normal fix path.

## Rollback and emergency pause

Use host pause for an application pause. It keeps data and is not provider shutdown.
If the application is broken, the operator can stop the provider service separately.

Before rolling back code, check data, browser-key and policy compatibility.
An old version that does not understand the pause flag can reopen the service.
A database restore can undo session revocations. Reverting code does not restore
keys, undo a migration, remove backups, or recall messages already delivered.
Use a compatible forward fix when the old version cannot safely read current state.
Record the rollback source, provider version and smoke checks just like a release.

## Enforcement status

The workflow supplies checks, not repository administration. Configure a main
ruleset requiring a PR, the `checks` job, no force pushes and no branch deletion.
For a solo maintainer, do not require approval by a second person who does not exist.
Restrict v* tag creation/update/deletion to release maintainers using a tag ruleset.
Verify availability for the repository plan. These settings require repository
administration access and are not enabled merely by committing this document.
Until confirmed, direct pushes may still be possible. Cloud test and artifact
checks remain a separate deploy safeguard, not protection against an administrator
changing the scripts or provider configuration.
