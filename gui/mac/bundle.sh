#!/bin/sh
# Build Scribe.app and put it in /Applications (or the folder given as $1).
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

new=$(mktemp -d)/Scribe.app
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
codesign --force --sign - "$new" # ad hoc: fine on the Mac that built it
rm -rf "$app"
mv "$new" "$app"
echo "installed $app"
