#!/bin/sh
# Builds the AppImage from this checkout into ./target/appimage. Publishes and
# installs nothing. The tools it downloads are pinned by checksum.
set -eu

cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)"
tools="$PWD/target/appimage-tools"
out="$PWD/target/appimage"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# fetch URL SHA256 FILE
fetch() {
    [ -f "$3" ] || curl -fsSL -o "$3" "$1"
    echo "$2  $3" | sha256sum -c - >/dev/null || {
        rm -f "$3"
        echo "build-appimage: wrong checksum for $1" >&2
        exit 1
    }
}

mkdir -p "$tools" "$out"
releases=https://github.com/AppImage
fetch "$releases/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$tools/appimagetool"
fetch "$releases/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d "$tools/runtime"
fetch "https://raw.githubusercontent.com/AppImage/type2-runtime/20251108/LICENSE" \
    aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1 "$tools/runtime-license"
chmod +x "$tools/appimagetool"

cargo build --release --locked -p unichat-app --target-dir target
dir="$work/UniChat.AppDir"
install -Dm0755 target/release/unichat "$dir/usr/bin/unichat"
install -Dm0755 packaging/AppRun "$dir/AppRun"
install -m0644 packaging/unichat.desktop assets/unichat.svg "$dir/"
install -Dm0644 LICENSE "$dir/usr/share/licenses/unichat/LICENSE"
python3 scripts/third-party-notices.py "$dir/usr/share/licenses/unichat/THIRD-PARTY-NOTICES.txt"
{
    printf '\n%%s\n' "The AppImage starts with the AppImage type2 runtime:"
    cat "$tools/runtime-license"
} >>"$dir/usr/share/licenses/unichat/THIRD-PARTY-NOTICES.txt"

# Without FUSE, as in a container, the tool unpacks itself.
image="$out/UniChat-$version-x86_64.AppImage"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tools/appimagetool" --no-appstream \
    --runtime-file "$tools/runtime" "$dir" "$image"
echo "Built $image"
