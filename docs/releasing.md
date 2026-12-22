# Releasing

No release exists yet. Pushing a tag, creating a GitHub release and publishing a package each need the owner's authorization at the time; nothing in this repository does them by itself.

## Versions

`version` in `Cargo.toml` and `Version` in `packaging/unichat.spec` are the same number. Changes go into `CHANGELOG.md` under `Unreleased`, in the pull request that makes them, when someone using UniChat would notice them.

## Steps

1. On a branch, set the version in both files and run `cargo update --workspace`.
2. In `CHANGELOG.md`, rename `Unreleased` to `[X.Y.Z] - YYYY-MM-DD` and start a new empty `Unreleased` above it.
3. Commit, then run `scripts/release-check.sh X.Y.Z`. It checks the version and changelog, runs format, clippy and the tests, and builds the RPM. It publishes nothing; apart from Cargo's own cache it writes only under `target`.
4. Merge through a pull request with CI green; CI also tests the secret store, which the script does not.
5. Run the script again on the merge commit. With authorization: tag it `vX.Y.Z`, push the tag and create the GitHub release with that changelog section.

Before the first package leaves this machine, list the licenses of the bundled crates and fonts in the spec.
