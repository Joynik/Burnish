#!/bin/sh
set -eu
cd "${PROJECT_RUST_DIRECTORY:-.}"
[ "$(uname -s)" = Darwin ] || { echo "app:bundle requires macOS" >&2; exit 2; }
binary=${RUST_BINARY:-burnish-desktop}
name=${GPUI_APP_NAME:-Burnish}
identifier=${GPUI_BUNDLE_ID:-dev.burnish.desktop}
icon=${GPUI_ICON:-assets/icons/icon.icns}
case "$icon" in *.icns) ;; *) echo "Expected an .icns icon" >&2; exit 2 ;; esac
[ -f "$icon" ] || { echo "Missing icon: $icon" >&2; exit 2; }
case "$name" in .*|*/*|-*) echo "Invalid application name" >&2; exit 2 ;; esac
case "$identifier" in .*|*.|*..*|*[!A-Za-z0-9.-]*) echo "Invalid bundle identifier" >&2; exit 2 ;; esac
log=$(mktemp)
stage=
cleanup() {
    trap "" INT TERM HUP
    rm -f "$log"
    if [ -n "$stage" ]; then
        if [ -d "$stage/previous.app" ] && [ -d "$stage/new.app" ]; then
            if [ -e "$app" ] || [ -L "$app" ] || ! mv "$stage/previous.app" "$app"; then
                echo "Previous application retained at $stage/previous.app" >&2
                return 1
            fi
        fi
        rm -rf "$stage"
    fi
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP
# Cargo can place both binaries on a different volume.
cargo build --locked --workspace --bins --release --message-format=json-render-diagnostics > "$log"
artifact() {
    python3 - "$log" "$1" <<'PY'
import json
import sys

with open(sys.argv[1]) as stream:
    paths = [item["executable"] for item in map(json.loads, stream)
             if item.get("executable") and item["target"]["name"] == sys.argv[2]]
if len(paths) != 1:
    raise SystemExit(f"Expected one executable for {sys.argv[2]}")
print(paths[0])
PY
}
exe=$(artifact "$binary")
cli=$(artifact burnish)
[ "$exe" != "$cli" ] || { echo "RUST_BINARY must select the desktop" >&2; exit 2; }
# A newer SDK can link SQLite symbols missing on supported macOS versions.
for executable in "$cli" "$exe"; do
    libraries=$(otool -L "$executable")
    if printf '%s\n' "$libraries" | grep -Eq '^[[:space:]]+.*libsqlite3(\.[0-9]+)*\.dylib[[:space:]]'; then
        echo "$executable must use bundled SQLite" >&2
        exit 1
    fi
done
version=$("$cli" --version | awk '{print $NF}')
case "$version" in ""|.*|*.|*..*|*[!0-9.]*) echo "Expected a numeric application version" >&2; exit 2 ;; esac
if [ -n "${GPUI_APP_VERSION:-}" ] && [ "$GPUI_APP_VERSION" != "$version" ]; then
    echo "Using Cargo version $version instead of GPUI_APP_VERSION=$GPUI_APP_VERSION" >&2
fi
folder="$PWD/target/release"
mkdir -p "$folder"
app="$folder/$name.app"
stage=$(mktemp -d "$folder/.kitflow-bundle.XXXXXX")
contents="$stage/new.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$exe" "$contents/MacOS/$binary"
printf '%s\n' "$binary" > "$contents/Resources/.kitflow-bundle"
plist="$contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleName -string "$name" "$plist"
plutil -insert CFBundleExecutable -string "$binary" "$plist"
plutil -insert CFBundleIdentifier -string "$identifier" "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
cp "$icon" "$contents/Resources/AppIcon.icns"
plutil -insert CFBundleIconFile -string AppIcon.icns "$plist"
cp "$cli" "$contents/MacOS/burnish"
mkdir -p "$contents/Resources/skills/burnish" "$contents/Resources/Example"
cp skills/burnish/SKILL.md "$contents/Resources/skills/burnish/"
cp assets/Example/invoices.py "$contents/Resources/Example/"
codesign --force --sign - "$contents/MacOS/burnish"
codesign --force --sign - "$stage/new.app"
codesign --verify --deep --strict "$stage/new.app"
if [ -e "$app" ] || [ -L "$app" ]; then
    if [ -L "$app" ] || [ ! -f "$app/Contents/Resources/.kitflow-bundle" ] ||
        [ "$(cat "$app/Contents/Resources/.kitflow-bundle")" != "$binary" ]; then
        echo "Refusing to replace an unrecognized application: $app" >&2
        exit 2
    fi
    mv "$app" "$stage/previous.app"
fi
mv "$stage/new.app" "$app"
printf '%s\n' "$app"
