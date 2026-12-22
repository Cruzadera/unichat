#!/bin/sh
# Builds the RPM from the committed files into ./target/rpm, and lists what it
# holds. Installs and publishes nothing.
set -eu

cd "$(dirname "$0")/.."
out="$PWD/target/rpm"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

version="$(sed -n 's/^Version: *//p' packaging/unichat.spec)"
mkdir -p "$work/SOURCES" "$out"
git archive --prefix="unichat-$version/" -o "$work/SOURCES/unichat-$version.tar.gz" HEAD
rpmbuild -bb --define "_topdir $work" --define "_rpmdir $out" packaging/unichat.spec

for package in "$out"/*/unichat-"$version"-*.rpm; do
    echo "== $package"
    rpm -qlp "$package"
done
