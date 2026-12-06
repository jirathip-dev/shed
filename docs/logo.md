# Logo

The mark is a small garden shed with cooee's kookaburra on the roof, on a navy tile that reads the same on light and dark backgrounds.

| File | Use |
| --- | --- |
| `assets/logo/shed.svg` | The vector master, for 64 px and up. |
| `assets/logo/shed-16.svg`, `assets/logo/shed-32.svg` | Pixel drawings for 16 and 32 px, where the vector's bird is too small to read. |
| `assets/logo/shed-{16,32,64,128,256,512,1024}.png` | Exports of the three SVGs; `shed-1024.png` is the app icon. `CHROME=<headless Chromium> assets/logo/export.sh` writes them again. |

## One-character mark

`⌂` (U+2302 HOUSE) is shed's one-character mark, one cell wide in common terminal fonts. Use it in your prompt or status bar to show shed, for example `⌂ 4 · 1 blocked`. shed's own output never prints it.

## Banner

`shed --version` and `shed serve` print a five-line ASCII banner first, only when stdout is a terminal and `NO_COLOR` is unset or empty. Piped, redirected or with `NO_COLOR` set, they print exactly what they did before, so scripts and agents never see it.
