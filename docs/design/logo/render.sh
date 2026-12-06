#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
chrome=${CHROME:?set CHROME to a headless Chromium}
shoot() {
  page=$1; w=$2; out=$3
  h=$("$chrome" --headless --hide-scrollbars --window-size="$w",300 --allow-file-access-from-files --virtual-time-budget=2000 \
      --run-all-compositor-stages-before-draw --dump-dom "file://$here/$page" 2>/dev/null \
      | sed -n 's/.*data-h="\([0-9]*\)".*/\1/p' | head -1)
  "$chrome" --headless --hide-scrollbars --window-size="$w","${h:-1200}" --allow-file-access-from-files \
      --virtual-time-budget=2000 --screenshot="$here/$out" "file://$here/$page" 2>/dev/null
}
for w in 1440 390; do
  shoot mark.html $w mark-$w.png
  shoot readme.html $w readme-$w.png
  shoot 'readme.html#dark' $w readme-$w-dark.png
  shoot terminal.html $w terminal-$w.png
done
for s in 16 32 128 512; do
  src=shed.svg; [ "$s" = 16 ] && src=shed-16.svg; [ "$s" = 32 ] && src=shed-32.svg
  "$chrome" --headless --hide-scrollbars --default-background-color=00000000 --window-size="$s","$s" --allow-file-access-from-files \
      --screenshot="$here/shed-$s.png" "file://$here/sizes.html?src=$src&s=$s" 2>/dev/null
done
