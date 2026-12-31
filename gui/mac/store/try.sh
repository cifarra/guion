#!/bin/sh
# Try the App Store version in Apple's sandbox: mac/store/try.sh <Guion.app>
#
# Opens, edits, saves and exports scripts in a scratch folder, with a copy of
# the app that has its own name and settings. The terminal needs permission
# under Privacy & Security > Accessibility to press keys.
set -e
app=$1
cd "$(dirname "$0")"
id=io.github.cifarra.guion.trial
kept=$HOME/Library/Containers/$id/Data/Library/Application\ Support/guion
tmp=$(cd "$(mktemp -d)" && pwd -P)
trial=$tmp/GuionTrial.app
reg=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
trap 'kill $pid 2>/dev/null; $reg -u "$trial"; rm -rf "$tmp"' EXIT
swiftc -o "$tmp/keys" keys.swift
ditto "$app" "$trial"
plutil -replace CFBundleIdentifier -string $id "$trial/Contents/Info.plist"
codesign --force --sign - --entitlements entitlements.plist "$trial" 2>/dev/null

panels() { pgrep -f openAndSavePanelService | sort >"$tmp/$1"; }
# Apple's process for our file window; if in doubt about which one, press nothing
panel() {
	sleep 1.8
	panels now
	comm -13 "$tmp/old" "$tmp/now" >"$tmp/new"
	[ "$(wc -l <"$tmp/new")" -eq 1 ] || { echo "cannot tell which file window is ours" >&2; exit 1; }
	cat "$tmp/new"
}
start() {
	panels old
	rm -f "$kept"/*.fountain
	open -g -n -a "$trial" "$@"
	sleep 2
	pid=$(pgrep -f "$trial/Contents/MacOS")
}
press() { "$tmp/keys" "$@"; sleep 1; }
is() { if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: $2"; failed=1; fi; }

mkdir "$tmp/docs"
cd "$tmp/docs"
printf 'INT. ROOM - DAY\n' >one.fountain
printf 'second\n' >two.fountain
start "$tmp/docs/one.fountain"
press "$pid" x cmd+s
is "opens from the Finder and saves" "$(cat one.fountain)" "xINT. ROOM - DAY"
press "$pid" cmd+o
h=$(panel)
press "$h" t w o
press "$h" enter
press "$pid" y cmd+s
is "opens from its own window" "$(cat two.fountain)" "ysecond"
press "$pid" cmd+o
h=$(panel)
press "$h" esc
press "$pid" z cmd+s
is "goes on after cancelling" "$(cat two.fountain)" "yzsecond"
open -g -a "$trial" "$tmp/docs/one.fountain"
sleep 1
press "$pid" w cmd+s
is "takes a file while running" "$(cat one.fountain)" "wxINT. ROOM - DAY"
kill "$pid"; sleep .5

start
press "$pid" h i cmd+s
h=$(panel)
press "$h" n e w enter
is "saves a new script" "$(cat new.fountain 2>&1)" "hi"
is "leaves no backup behind" "$(ls "$kept" | wc -l | tr -d ' ')" 0
# last, because it opens Preview
press "$pid" cmd+e
h=$(panel)
press "$h" enter
is "exports a PDF" "$(head -c 5 new.pdf 2>&1)" "%PDF-"
exit ${failed:-0}
