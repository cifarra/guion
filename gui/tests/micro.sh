#!/bin/bash
# Replay *.keys in micro with the installed plugin (needs tmux). One per server.
cd "$(dirname "$0")"; tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
one() {
	n=$1 f=$tmp/$1.fountain; k() { tmux -L "keys-$n" send-keys "$@"; sleep .1; }
	awk '/^---$/{exit} sub(/^\|/,""){printf "%s%s",s,$0; s="\n"}' "$n.keys" >"$f"; [ -s "$f" ] || rm "$f"
	tmux -L "keys-$n" -f /dev/null new-session -d -x 62 -y 40 "TERM=xterm-256color micro '$f'"; sleep 1
	while IFS= read -r l; do case $l in
		---) break ;; '|'* | '#'*) ;;
		'type '*) k -l -- "${l#type }" ;;
		Backspace) k BSpace ;; ShiftEnter) k M-Enter ;; Reflow) k M-q ;; DocEnd) k C-End ;;
		SceneDown) k M-Down ;; SceneUp) k M-Up ;;
		Format) k C-e; k -l format; k Enter ;;
		*) k "$l" ;;
	esac; done <"$n.keys"
	k C-s; sleep .4; tmux -L "keys-$n" kill-server
	norm() { printf %s "$(sed 's/ *$//')"; }
	if [ "$(norm <"$f")" = "$(sed '1,/^---$/d' "$n.keys" | norm)" ]; then echo "ok   $n"; else
		echo "FAIL $n"; diff <(sed '1,/^---$/d' "$n.keys") "$f"; fi
}
for t in *.keys; do one "${t%.keys}" & done >"$tmp/out"; wait; cat "$tmp/out"; ! grep -q FAIL "$tmp/out"
