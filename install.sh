#!/bin/sh
# Link this repo into place. Existing files are kept as *.bak
set -e
cd "$(dirname "$0")"
here=$(pwd -P)

link() {
	if [ "$(readlink "$2" || true)" = "$1" ]; then return; fi
	mkdir -p "$(dirname "$2")"
	if [ -e "$2" ] || [ -L "$2" ]; then
		if [ -e "$2.bak" ]; then echo "$2.bak already exists, move it first" >&2; exit 1; fi
		mv "$2" "$2.bak"
	fi
	ln -s "$1" "$2"
	echo "linked $2"
}

(cd micro && find . -type f ! -name '.*' ! -name '*.micro-backup' | sed 's|^\./||') | while read -r f; do
	link "$here/micro/$f" "$HOME/.config/micro/$f"
done
link "$here/bin/guion-term" "$HOME/.local/bin/guion-term"

for c in micro uvx; do command -v $c >/dev/null || echo "missing: $c"; done
