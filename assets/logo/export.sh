#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
chrome=${CHROME:?set CHROME to a headless Chromium}
for s in 16 32 64 128 256 512 1024; do
  src=shed.svg; [ "$s" = 16 ] && src=shed-16.svg; [ "$s" = 32 ] && src=shed-32.svg
  "$chrome" --headless --hide-scrollbars --default-background-color=00000000 --window-size="$s","$s" \
      --screenshot="$here/shed-$s.png" "file://$here/$src" 2>/dev/null
done
