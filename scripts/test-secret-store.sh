#!/bin/sh
# Tests the session storage against a throwaway GNOME Keyring on its own D-Bus
# session and home directory. The user's keyring is never contacted.
# Needs dbus-run-session and gnome-keyring-daemon.
set -eu
cd "$(dirname "$0")/.."

# Build first: cargo needs the real home directory.
cargo test --locked -p unichat-store --test secret_service --no-run

home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
mkdir -m 700 "$home/run"

CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
HOME="$home" XDG_RUNTIME_DIR="$home/run" XDG_DATA_HOME="$home/data" \
XDG_CONFIG_HOME="$home/config" XDG_CACHE_HOME="$home/cache" \
UNICHAT_DISPOSABLE_KEYRING=1 \
timeout 60 dbus-run-session -- sh -c '
  printf "disposable" | gnome-keyring-daemon --unlock --components=secrets >/dev/null
  cargo test --locked -p unichat-store --test secret_service -- --ignored
'
