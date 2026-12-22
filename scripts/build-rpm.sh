#!/bin/sh
# Builds the RPM from the committed files into ./target/rpm, and lists what it
# holds. Installs and publishes nothing.
set -eu

cd "$(dirname "$0")/.."
out="$PWD/target/rpm"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

version="$(git show HEAD:packaging/unichat.spec | sed -n 's/^Version: *//p')"
mkdir -p "$work/SOURCES" "$out"
git archive --prefix="unichat-$version/" -o "$work/SOURCES/unichat-$version.tar.gz" HEAD
# The committed spec, to match the sources.
git show HEAD:packaging/unichat.spec >"$work/unichat.spec"
rpmbuild -bb --define "_topdir $work" --define "_rpmdir $out" "$work/unichat.spec"

for package in "$out"/*/unichat-"$version"-*.rpm; do
    echo "== $package"
    rpm -qlp "$package"
done
