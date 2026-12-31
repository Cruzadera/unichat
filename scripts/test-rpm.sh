#!/bin/sh
# Installs, upgrades and removes the package as root, so only in a Fedora
# container that is thrown away. With the previously published package, also
# upgrades from that one.
set -eu

package="${1:?usage: scripts/test-rpm.sh PACKAGE.rpm [PREVIOUS.rpm]}"
previous="${2:-}"

fail() {
    echo "test-rpm: $1" >&2
    exit 1
}
[ -f /run/.containerenv ] || [ -f /.dockerenv ] ||
    fail "it installs and removes packages: run it in a container"

files="/usr/bin/unichat
/usr/bin/unichat-backend
/usr/lib/systemd/user/unichat-backend.service
/usr/share/applications/unichat.desktop
/usr/share/icons/hicolor/scalable/apps/unichat.svg
/usr/share/licenses/unichat/LICENSE
/usr/share/licenses/unichat/THIRD-PARTY-NOTICES.txt
/usr/share/licenses/unichat/LICENSE.unichat-backend
/usr/share/licenses/unichat/THIRD-PARTY-NOTICES.unichat-backend.txt"

work="$(mktemp -d)"
backend=
trap '[ -z "$backend" ] || kill "$backend" 2>/dev/null || true; rm -rf "$work"' EXIT

# rpmrebuild makes the same package with a later release, to upgrade to.
dnf install -y -q rpmrebuild rpm-build systemd >/dev/null
rpmrebuild --batch --release=99 --directory="$work/newer" --package "$package" >/dev/null
newer="$(find "$work/newer" -name '*.rpm')"
[ -n "$newer" ] || fail "no newer package to upgrade to"

# Everything is in place and both programs run.
check_installed() {
    for file in $files; do
        [ -s "$file" ] || fail "$1: missing $file"
    done
    unichat --help >/dev/null || fail "$1: unichat does not run"
    XDG_RUNTIME_DIR="$work" systemd-analyze --user verify \
        /usr/lib/systemd/user/unichat-backend.service ||
        fail "$1: bad unit"
    # Installed with an [Install] section, and not enabled.
    [ "$(systemctl --global is-enabled unichat-backend.service)" = disabled ] ||
        fail "$1: the service must be installed, not enabled"
    unichat-backend version || fail "$1: unichat-backend does not run"

    # In an empty folder it serves the client API and makes up a password.
    rm -rf "$work/data"
    unichat-backend -data "$work/data" >"$work/backend.log" 2>&1 &
    backend=$!
    tries=0
    until curl -fsS http://127.0.0.1:28008/_matrix/client/versions >"$work/versions" 2>/dev/null; do
        tries=$((tries + 1))
        [ "$tries" -lt 60 ] && kill -0 "$backend" 2>/dev/null || {
            cat "$work/backend.log" >&2
            fail "$1: unichat-backend does not answer"
        }
        sleep 1
    done
    grep -q '"com.tuimessenger.pinned"' "$work/versions" || fail "$1: no pinned messages"
    [ -s "$work/data/client-password" ] || fail "$1: no client password"
    kill "$backend"
    wait "$backend" 2>/dev/null || true
    backend=
}

upgrade_and_remove() {
    dnf upgrade -y -q "$newer"
    [ "$(rpm -q --qf '%{release}' unichat)" = 99 ] || fail "$1: not upgraded"
    check_installed "$1"
    dnf remove -y -q unichat
    for file in $files; do
        [ ! -e "$file" ] || fail "$1: $file is left after removing"
    done
}

echo "== install"
dnf install -y -q "$package"
check_installed "install"
echo "== upgrade and remove"
upgrade_and_remove "upgrade"

if [ -n "$previous" ]; then
    echo "== upgrade from $(basename "$previous")"
    dnf install -y -q "$previous"
    upgrade_and_remove "upgrade from the previous release"
fi
echo "test-rpm: passed"
