# Releases

Merging a feature ends the delivery task. Publishing a release requires a separate instruction from the owner.

1. Pick a version and collect changes/*.md except README.md. Check each against the merged PRs.
2. Use a release preparation PR to update versions, lockfile and CHANGELOG.md. Remove only the fragments included in the release.
3. Test the CLI on the supported systems. Check installation, offline examples, error output and included licenses. Attach measured benchmark evidence to performance claims.
4. After approval and merge, verify the main SHA. The authorized maintainer may tag that exact commit and publish the reviewed artifacts and checksums.
5. Handle regressions with a fix or revert PR from current main. Preserve published history.
