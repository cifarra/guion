#!/bin/sh
# Lay out Guion.app: mac/make.sh <program> <where/Guion.app>. Not signed yet.
set -e
cd "$(dirname "$0")/.."
new=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp "$1" "$new/Contents/MacOS/guion"
cp mac/Guion.icns ../LICENSE "$new/Contents/Resources/"
python3 mac/licenses.py >"$new/Contents/Resources/Libraries.txt"
cat >"$new/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
	<key>CFBundleName</key><string>Guion</string>
	<key>CFBundleIdentifier</key><string>io.github.cifarra.guion</string>
	<key>CFBundleExecutable</key><string>guion</string>
	<key>CFBundleIconFile</key><string>Guion</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
	<key>CFBundleDevelopmentRegion</key><string>en</string>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>CFBundleVersion</key><string>${BUILD:-$version}</string>
	<key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
	<key>LSMinimumSystemVersion</key><string>12.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>UTImportedTypeDeclarations</key><array>
		<dict>
			<key>UTTypeIdentifier</key><string>io.fountain</string>
			<key>UTTypeDescription</key><string>Fountain screenplay</string>
			<key>UTTypeReferenceURL</key><string>https://fountain.io</string>
			<key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
			<key>UTTypeTagSpecification</key><dict>
				<key>public.filename-extension</key><array><string>fountain</string></array>
			</dict>
		</dict>
		<dict>
			<key>UTTypeIdentifier</key><string>net.daringfireball.markdown</string>
			<key>UTTypeDescription</key><string>Markdown text</string>
			<key>UTTypeConformsTo</key><array><string>public.plain-text</string></array>
			<key>UTTypeTagSpecification</key><dict>
				<key>public.filename-extension</key><array><string>md</string><string>markdown</string><string>mdown</string></array>
			</dict>
		</dict>
	</array>
	<key>CFBundleDocumentTypes</key><array>
		<dict>
			<key>CFBundleTypeName</key><string>Fountain screenplay</string>
			<key>CFBundleTypeRole</key><string>Editor</string>
			<key>LSHandlerRank</key><string>Default</string>
			<key>LSItemContentTypes</key><array><string>io.fountain</string></array>
		</dict>
		<dict>
			<key>CFBundleTypeName</key><string>Text</string>
			<key>CFBundleTypeRole</key><string>Editor</string>
			<key>LSHandlerRank</key><string>Alternate</string>
			<key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string><string>public.plain-text</string></array>
		</dict>
	</array>
</dict></plist>
EOF
plutil -lint -s "$new/Contents/Info.plist"
