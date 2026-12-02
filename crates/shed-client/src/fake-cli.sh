#!/bin/sh
d="$(dirname "$0")/cli"
printf '%s\n' "$*" >>"$d/log"
key="$*"
while true; do
  f="$d/$(printf '%s' "$key" | od -An -tx1 | tr -d ' \n')"
  if [ -e "$f.out" ]; then cat "$f.out"; exit "$(cat "$f.code")"; fi
  case "$key" in *" "*) key="${key% *}" ;; *) break ;; esac
done
echo "fake shed: no answer for: $*" >&2
exit 2
