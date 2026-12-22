#!/bin/sh
# Adds UniChat's launcher entry and icon for this user, so that a build of this
# checkout shows its icon. With --remove, takes them away. The RPM needs none
# of this.
set -eu

cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
entry="$data/applications/unichat.desktop"
icon="$data/icons/hicolor/scalable/apps/unichat.svg"

if [ "${1:-}" = "--remove" ]; then
    rm -f "$entry" "$icon"
    echo "Removed $entry and $icon"
    exit 0
fi

binary="$PWD/target/release/unichat"
[ -x "$binary" ] || {
    echo "Build it first: cargo build --release -p unichat-app" >&2
    exit 1
}
# Characters a quoted Exec value or the sed replacement would read otherwise.
case "$binary" in
*[\"\`\$\\%\|\&]*)
    echo "This path cannot go in a desktop entry: $binary" >&2
    exit 1
    ;;
esac

mkdir -p "${entry%/*}" "${icon%/*}"
sed "s|^Exec=unichat$|Exec=\"$binary\"|" packaging/unichat.desktop >"$entry"
cp assets/unichat.svg "$icon"
echo "Added $entry and $icon"
