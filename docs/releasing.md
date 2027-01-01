# Releasing

Pushing a tag publishes: the release workflow builds the RPM and the AppImage and creates the GitHub release with their checksums. So the tag needs the owner's authorization at the time; nothing else in this repository publishes.

## Versions

`version` in `Cargo.toml` and `Version` in `packaging/unichat.spec` are the same number. Changes go into `CHANGELOG.md` under `Unreleased`, in the pull request that makes them, when someone using UniChat would notice them.

## Steps

1. On a branch, set the version in both files and run `cargo update --workspace`.
2. In `CHANGELOG.md`, rename `Unreleased` to `[X.Y.Z] - YYYY-MM-DD` and start a new empty `Unreleased` above it.
3. Commit, then run `scripts/release-check.sh X.Y.Z`. It checks the version and changelog, runs format, clippy and the tests, and builds the RPM and the AppImage. It publishes nothing; apart from the Cargo and Go caches it writes only under `target`.
4. Merge through a pull request with CI green; CI also tests the secret store, which the script does not.
5. Run the script again on the merge commit. With authorization: tag it `vX.Y.Z` and push the tag. The workflow refuses a tag that does not match the version or has no dated changelog section.

## Packages

Both carry the licenses of the crates and fonts built in (`scripts/third-party-notices.py`). The workflow also builds them, without publishing, for pull requests that touch the packaging, and when started by hand. It installs, upgrades and removes the RPM in a Fedora container (`scripts/test-rpm.sh`), also from the last published release.

## Backend

Only the RPM includes [unichat-backend](https://github.com/Cruzadera/unichat-backend), built from the commit that `%global backend_commit` names in `packaging/unichat.spec`. To move to another, put its full commit id there.

The release also publishes, and its notes link, `unichat-backend-<commit>.tar.gz`, the source of that backend with the Go modules built into it, as the [license decision](license-decision.md#bundling-the-agpl-30-backend) requires. It has to stay available as long as the package is offered.

On a tag, the workflow builds UniChat's Telegram app keys into the backend, from the repository secrets `TELEGRAM_API_ID` and `TELEGRAM_API_HASH`, and stops if either is missing or malformed. Other runs get no keys. Anyone can extract them from the released RPM; that risk, and the open conflicts with Telegram's terms, were accepted in [decision 0104](decisions/0104-own-backend.md#telegram-api-terms). If Telegram cuts the key, people can save their own in Settings while a release with a new one is made.
