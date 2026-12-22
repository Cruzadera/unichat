#!/bin/sh
# Checks that the committed tree is ready to be released as version $1.
# Publishes, tags and installs nothing.
set -eu

cd "$(dirname "$0")/.."
version="${1:?usage: scripts/release-check.sh X.Y.Z}"
fail() {
    echo "release-check: $1" >&2
    exit 1
}

[ -z "$(git status --porcelain --untracked-files=normal)" ] || fail "there are uncommitted changes"
! git rev-parse -q --verify "refs/tags/v$version" >/dev/null || fail "tag v$version already exists"
cargo_version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)"
[ "$cargo_version" = "$version" ] || fail "Cargo.toml says $cargo_version"
spec_version="$(sed -n 's/^Version: *//p' packaging/unichat.spec)"
[ "$spec_version" = "$version" ] || fail "packaging/unichat.spec says $spec_version"
grep -q "^## \[$(echo "$version" | sed 's/\./\\./g')\] - [0-9]\{4\}-\(0[1-9]\|1[0-2]\)-\(0[1-9]\|[12][0-9]\|3[01]\)$" CHANGELOG.md ||
    fail "CHANGELOG.md has no dated section for $version"

cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
scripts/build-rpm.sh
scripts/build-appimage.sh
echo "release-check: $version is ready"
