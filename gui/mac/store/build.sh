#!/bin/sh
# Build the App Store version, the same code in Apple's sandbox:
#
#     mac/store/build.sh <folder>
#
# makes <folder>/Guion.app, signed for this Mac only, to try out. To make
# <folder>/Guion.pkg for the store, also set:
#     PROFILE    the Mac App Store provisioning profile for the app
#     BUILD      a number that goes up with every upload
# and have the "Apple Distribution" and "3rd Party Mac Developer Installer"
# certificates in the keychain. Nothing is uploaded.
#
# winit 0.30 names a few private Apple functions, which Apple rejects even if
# they are never called, so this builds a copy of the source with a patched
# winit. The repository and the other versions are left alone.
set -e
out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."
here=$PWD
[ -d /Applications/Xcode.app ] && export DEVELOPER_DIR=/Applications/Xcode.app
export MACOSX_DEPLOYMENT_TARGET=12.0 CARGO_TARGET_DIR="$here/target/store"
# keep the paths of this computer out of the program
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=~"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

mkdir "$tmp/gui"
cp -R Cargo.toml Cargo.lock src help themes fonts mac "$tmp/gui/"
cp ../LICENSE "$tmp/"
mkdir "$tmp/micro"
cp -R ../micro/help "$tmp/micro/"
cargo fetch --locked --target aarch64-apple-darwin
winit=$(cargo metadata --locked --offline --format-version 1 --filter-platform aarch64-apple-darwin |
	python3 -c 'import json,sys; print(*[p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"] == "winit"])')
cp -R "$(dirname "$winit")" "$tmp/winit"
patch -s -p1 -d "$tmp/winit" <mac/store/winit.patch
printf '\n[patch.crates-io]\nwinit = { path = "../winit" }\n' >>"$tmp/gui/Cargo.toml"
(cd "$tmp/gui" && cargo build --release --offline)
# only winit's origin may differ from the locked versions
if diff Cargo.lock "$tmp/gui/Cargo.lock" | grep '^[<>]' | grep -vE '^< (source = "registry|checksum = )'; then
	echo "the versions changed" >&2; exit 1
fi

bin=$CARGO_TARGET_DIR/release/guion
if { nm -u "$bin"; strings -a "$bin"; } | grep -E '^_?((CGS|SLS)[A-Z]|_[a-z][A-Za-z]*Cursor$|busyButClickable|_wantsKeyDown)|PrivateFrameworks|HIServices'; then
	echo "private Apple names in the program" >&2; exit 1
fi

app=$tmp/Guion.app
mac/make.sh "$bin" "$app"
plist=$app/Contents/Info.plist
plutil -insert ITSAppUsesNonExemptEncryption -bool NO "$plist"
plutil -insert CFBundleSupportedPlatforms -json '["MacOSX"]' "$plist"
plutil -insert DTPlatformName -string macosx "$plist"
plutil -insert DTSDKName -string "macosx$(xcrun --sdk macosx --show-sdk-version)" "$plist"
plutil -insert DTXcode -string "$(xcodebuild -version | awk 'NR==1{split($2,v,"."); printf "%02d%d%d", v[1], v[2], v[3]}')" "$plist"
plutil -insert DTXcodeBuild -string "$(xcodebuild -version | awk 'NR==2{print $3}')" "$plist"

# the store wants the icon in an asset catalog as well
set=$tmp/Icon.xcassets/Guion.appiconset
mkdir -p "$set"
iconutil -c iconset mac/Guion.icns -o "$tmp/i.iconset"
cp "$tmp"/i.iconset/*.png "$set/"
python3 - "$set" <<'EOF'
import json, os, re, sys
images = []
for f in sorted(os.listdir(sys.argv[1])):
    size, two = re.match(r"icon_(\d+)x\d+(@2x)?", f).groups()
    images.append({"filename": f, "idiom": "mac", "size": f"{size}x{size}", "scale": "2x" if two else "1x"})
json.dump({"images": images, "info": {"version": 1, "author": "xcode"}}, open(sys.argv[1] + "/Contents.json", "w"))
EOF
xcrun actool "$tmp/Icon.xcassets" --compile "$app/Contents/Resources" --app-icon Guion --platform macosx \
	--minimum-deployment-target 12.0 --output-partial-info-plist "$tmp/icon.plist" >"$tmp/actool.log" || { cat "$tmp/actool.log"; exit 1; }
cp mac/Guion.icns "$app/Contents/Resources/"
plutil -insert CFBundleIconName -string Guion "$plist"

rights=$tmp/entitlements.plist
cp mac/store/entitlements.plist "$rights"
if [ -z "$PROFILE" ]; then
	codesign --force --sign - --entitlements "$rights" "$app"
	rm -rf "$out/Guion.app"
	mv "$app" "$out/"
	echo "made $out/Guion.app, for this Mac only"
	exit
fi

[ -n "$BUILD" ] || { echo "set BUILD" >&2; exit 1; }
who() { security find-identity -v | sed -n "s/.*\"\($1: .*\)\"/\1/p" | head -1; }
signer=$(who "Apple Distribution") packer=$(who "3rd Party Mac Developer Installer")
[ -n "$signer" ] && [ -n "$packer" ] || { echo "a store certificate is missing" >&2; exit 1; }
team=$(echo "$signer" | sed 's/.*(\(.*\))/\1/')
plutil -insert 'com\.apple\.application-identifier' -string "$team.io.github.cifarra.guion" "$rights"
plutil -insert 'com\.apple\.developer\.team-identifier' -string "$team" "$rights"
cp "$PROFILE" "$app/Contents/embedded.provisionprofile"
xattr -cr "$app"
codesign --force --timestamp --sign "$signer" --entitlements "$rights" "$app"
codesign --verify --strict "$app"
productbuild --component "$app" /Applications --sign "$packer" "$out/Guion.pkg"
echo "made $out/Guion.pkg"
