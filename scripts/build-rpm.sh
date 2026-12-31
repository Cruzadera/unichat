#!/bin/sh
# Builds the RPM from the committed files and the pinned backend into
# ./target/rpm, with the backend's source next to it, and lists what it holds.
# Installs and publishes nothing.
set -eu

cd "$(dirname "$0")/.."
out="$PWD/target/rpm"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/SOURCES" "$out"
# The committed spec, to match the sources.
git show HEAD:packaging/unichat.spec >"$work/unichat.spec"
version="$(sed -n 's/^Version: *//p' "$work/unichat.spec")"
commit="$(sed -n 's/^%global backend_commit *//p' "$work/unichat.spec")"
git archive --prefix="unichat-$version/" -o "$work/SOURCES/unichat-$version.tar.gz" HEAD

# The backend at the pinned commit, with the Go modules built into it: what is
# built, and the source published next to the package.
backend="unichat-backend-$commit.tar.gz"
git init -q "$work/unichat-backend"
git -C "$work/unichat-backend" fetch -q --depth 1 \
    https://github.com/Cruzadera/unichat-backend "$commit"
git -C "$work/unichat-backend" checkout -q FETCH_HEAD
(cd "$work/unichat-backend" && GOTOOLCHAIN=auto go mod vendor)
tar -C "$work" --exclude=.git -czf "$work/SOURCES/$backend" unichat-backend
cp "$work/SOURCES/$backend" "$out/"
rpmbuild -bb --define "_topdir $work" --define "_rpmdir $out" "$work/unichat.spec"

for package in "$out"/*/unichat-"$version"-*.rpm; do
    echo "== $package"
    rpm -qlp "$package"
done
echo "== $out/$backend"
