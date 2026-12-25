#!/bin/sh
set -eu

cd "$(dirname "$0")"
out="$PWD/target/comparison"
mkdir -p "$out/Example"
cp example.txt "$out/Example/invoices.py"

case "$1" in
    start) exec cargo run --locked --bin burnish-gpui ;;
    compare) ;;
    *) exit 2 ;;
esac

cargo build --release --locked
target_dir() {
    cargo metadata --manifest-path "$1" --format-version 1 --no-deps --locked |
        python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])'
}
tauri="$(target_dir ../src-tauri/Cargo.toml)/release/bundle/macos/Burnish.app"
binary="$(target_dir Cargo.toml)/release/burnish-gpui"
app="$out/Burnish GPUI.app"
ditto "$tauri" "$out/Burnish.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/Example"
cp "$binary" "$app/Contents/MacOS/burnish-gpui"
cp "$(dirname "$binary")/burnish-gpui-cli" "$app/Contents/MacOS/burnish"
cp "$tauri/Contents/MacOS/burnish" "$app/Contents/MacOS/burnish-core"
ditto "$tauri/Contents/Resources/skills" "$app/Contents/Resources/skills"
codesign --force --sign - "$app/Contents/MacOS/burnish"
codesign --force --sign - "$app/Contents/MacOS/burnish-core"
cp "$out/Example/invoices.py" "$app/Contents/Resources/Example/"
cp ../src-tauri/icons/icon.icns "$app/Contents/Resources/"
python3 - "$app/Contents/Info.plist" <<'PY'
import plistlib
import sys
import tomllib
from pathlib import Path

version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
Path(sys.argv[1]).write_bytes(plistlib.dumps({
    "CFBundleIdentifier": "dev.burnish.gpui",
    "CFBundleName": "Burnish GPUI",
    "CFBundleDisplayName": "Burnish GPUI",
    "CFBundleExecutable": "burnish-gpui",
    "CFBundleIconFile": "icon.icns",
    "CFBundlePackageType": "APPL",
    "CFBundleVersion": version,
    "CFBundleShortVersionString": version,
    "NSHighResolutionCapable": True,
}))
PY
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
codesign --verify --strict --deep "$out/Burnish.app"
printf '%s\n' "$out"
