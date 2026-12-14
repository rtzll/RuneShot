#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
# Use a stable identity by default. Ad hoc signing requires explicit opt-in.
identity=${RUNESHOT_SIGN_IDENTITY:-${DEV_CODESIGN_IDENTITY:-local-dev}}
output=${RUNESHOT_BUNDLE_DIR:-target}
bundle="$output/RuneShot.app"
if [ "$identity" = "-" ]; then
    printf '%s\n' 'Ad hoc signing. Changed builds may need fresh Screen Recording permission.' >&2
fi
cargo build --release --locked
mkdir -p "$output"
# A missing or invalid signing identity must leave the working app untouched.
stage=$(mktemp -d "$output/.runeshot.XXXXXX")
trap 'rm -rf "$stage"' EXIT
candidate="$stage/RuneShot.app"
contents="$candidate/Contents"
icons="$stage/AppIcon.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons"
cp "${CARGO_TARGET_DIR:-target}/release/runeshot" "$contents/MacOS/RuneShot"
xcrun swiftc -O src/recognize.swift -o "$contents/MacOS/RuneShotOCR"
codesign --force --sign "$identity" "$contents/MacOS/RuneShotOCR"
cp assets/Info.plist "$contents/Info.plist"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/AppIcon.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    double=$((size*2))
    sips -z "$double" "$double" assets/AppIcon.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/AppIcon.icns"
if ! codesign --force --sign "$identity" "$candidate"; then
    printf 'Could not sign RuneShot with "%s". The existing bundle was left untouched.\n' "$identity" >&2
    if [ "$identity" != "-" ]; then
        printf '%s\n' 'Run "security find-identity -p codesigning" to list identities. See README.md for local setup.' >&2
    fi
    exit 1
fi
codesign --verify --strict "$candidate"

if [ -d "$bundle" ]; then
    requirement=$(codesign -d -r- "$bundle" 2>&1 | sed -n 's/^.*designated => //p')
    if [ -n "$requirement" ] && ! codesign --verify -R="$requirement" "$candidate" 2>/dev/null; then
        printf '%s\n' 'The signing identity changed. If macOS keeps prompting, remove RuneShot from Screen & System Audio Recording and add this build again.' >&2
    fi
fi
ditto "$candidate" "$bundle"
codesign --verify --strict "$bundle"
printf 'Built %s/RuneShot.app\n' "$(cd "$output" && pwd)"
