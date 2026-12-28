#!/bin/sh
# Build Scribe.app and put it in /Applications (or the folder given as $1).
#
# Signs with the Developer ID in the keychain, or ad hoc if there is none.
# With APPLE_ID, APPLE_PASSWORD (app-specific) and APPLE_TEAM_ID set, it is
# also notarized, so it opens on other Macs without a warning.
set -e
cd "$(dirname "$0")/.."
dest=${1:-/Applications}
app=$dest/Scribe.app
id=io.github.cifarra.scribe

if [ -e "$app" ] && [ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null)" != $id ]; then
	echo "$app is a different app, not replacing it" >&2; exit 1
fi
cargo build --release --locked
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
new=$tmp/Scribe.app
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp "${CARGO_TARGET_DIR:-target}/release/scribe-gui" "$new/Contents/MacOS/scribe-gui"
cp mac/Scribe.icns "$new/Contents/Resources/"
cat >"$new/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
	<key>CFBundleName</key><string>Scribe</string>
	<key>CFBundleIdentifier</key><string>$id</string>
	<key>CFBundleExecutable</key><string>scribe-gui</string>
	<key>CFBundleIconFile</key><string>Scribe</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>CFBundleVersion</key><string>$version</string>
	<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
	<key>LSMinimumSystemVersion</key><string>11.0</string>
	<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
plutil -lint -s "$new/Contents/Info.plist"

who=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)
if [ -n "$who" ]; then
	codesign --force --options runtime --timestamp --sign "$who" "$new"
else
	codesign --force --sign - "$new"
fi
codesign --verify --strict "$new"

if [ -n "$who" ] && [ -n "$APPLE_ID" ] && [ -n "$APPLE_PASSWORD" ] && [ -n "$APPLE_TEAM_ID" ]; then
	ditto -c -k --keepParent "$new" "$tmp/Scribe.zip"
	xcrun notarytool submit "$tmp/Scribe.zip" --wait --timeout 15m \
		--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" | tee "$tmp/log"
	grep -q 'status: Accepted' "$tmp/log"
	xcrun stapler staple "$new"
else
	echo "not notarized: fine for this Mac only"
fi

rm -rf "$app"
mv "$new" "$app"
echo "installed $app"
