#!/bin/sh
# Build Guion.app and put it in /Applications (or the folder given as $1).
#
# Signs with the Developer ID in the keychain, or ad hoc if there is none.
# With APPLE_ID, APPLE_PASSWORD (app-specific) and APPLE_TEAM_ID set, it is
# also notarized, so it opens on other Macs without a warning.
set -e
cd "$(dirname "$0")/.."
dest=${1:-/Applications}
app=$dest/Guion.app
id=io.github.cifarra.guion

if [ -e "$app" ] && [ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null)" != $id ]; then
	echo "$app is a different app, not replacing it" >&2; exit 1
fi
# keep the paths of this computer out of the program
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~" CARGO_TARGET_DIR="$PWD/target/app"
MACOSX_DEPLOYMENT_TARGET=12.0 cargo build --release --locked
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
new=$tmp/Guion.app
mac/make.sh "$CARGO_TARGET_DIR/release/guion" "$new"

who=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)
if [ -n "$who" ]; then
	codesign --force --options runtime --timestamp --sign "$who" "$new"
else
	codesign --force --sign - "$new"
fi
codesign --verify --strict "$new"

if [ -n "$who" ] && [ -n "$APPLE_ID" ] && [ -n "$APPLE_PASSWORD" ] && [ -n "$APPLE_TEAM_ID" ]; then
	ditto -c -k --keepParent "$new" "$tmp/Guion.zip"
	xcrun notarytool submit "$tmp/Guion.zip" --wait --timeout 15m \
		--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" | tee "$tmp/log"
	grep -q 'status: Accepted' "$tmp/log"
	xcrun stapler staple "$new"
else
	echo "not notarized: fine for this Mac only"
fi

rm -rf "$app"
mv "$new" "$app"
echo "installed $app"
