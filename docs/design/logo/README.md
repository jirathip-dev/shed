# The logo mockups (#660)

## Summary

Decision: shed's mark is a small timber garden shed under a corrugated-iron roof with cooee's kookaburra perched on the ridge, on cooee's navy "Perched" tile, one tile for light and dark backgrounds; 16 and 32 px get their own pixel drawings, the one-character mark is ⌂, and a 5-line ASCII banner shows only on a terminal without NO_COLOR, above the output shed prints today.
Screens: the mark sheet (16, 32, 128, 512 on light and dark), the README header (light and dark), the banner in a terminal (TTY, piped, NO_COLOR, serve, status line).
Open questions: none.

## Images and the decisions they show

| Image | Decision |
| --- | --- |
| `mark-1440.png`, `mark-390.png` | One opaque navy tile (`#13263d`, rounded, the same ground as cooee's Perched icon) reads the same on light and dark pages, so there is no separate transparent or dark variant. The palette is the Perched palette: cream and brown bird, blue wing patches, gum-branch brown timber, plus a blue-grey corrugated-iron roof and green grass. |
| `mark-1440.png` (zoomed row), `shed-16.png`, `shed-32.png` | 16 and 32 px are hand-placed pixel drawings (`shed-16.svg`, `shed-32.svg`), not the vector scaled down: the vector's bird turns into a speck at 16. At 16 the bird is a cap, eye, beak and body; at 32 it gains the eye stripe, wing patch and tail, the shed a window and boards. |
| `shed-128.png`, `shed-512.png` | 128 px and up use the vector (`shed.svg`, 1024 viewBox). Impl exports the PNG set 16–1024 from these three SVGs (16 and 32 from the pixel files, the rest from the vector) under `assets/logo/`; the 1024 is the future shed-desktop app icon as is. |
| `readme-1440.png`, `readme-390.png`, `readme-1440-dark.png`, `readme-390-dark.png` | The README header puts the mark inline in the title at 48 px, left of "shed": an `img` inside the `# shed` heading, which GitLab and GitHub both render; no centred banner image, so the first screen stays text. |
| `terminal-1440.png`, `terminal-390.png` panels 1–2 | The banner is 5 lines of plain ASCII (no box-drawing characters): the bird `=(o)` on the ridge, the gable roof, a window and a door, with "shed" and "a shed out back for your agents" beside it. It uses only bold, dim and the ANSI cyan, yellow and blue, so the terminal theme picks the shades on dark and light. It is 46 columns wide, so it fits a phone-width terminal (390 render). On `shed --version` it prints above the unchanged version line. |
| `terminal-*.png` panel 3 | Piped, redirected or with `NO_COLOR` set, `shed --version` prints exactly one line, the same as today: scripts and agents never see the art. |
| `terminal-*.png` panel 4 | `shed serve` prints the banner once at start, only when stdout is a terminal and `NO_COLOR` is unset; under launchd or systemd and with `--detach` it prints nothing new. |
| `terminal-*.png` panel 5 | The one-character mark is `⌂` (U+2302 HOUSE), one cell wide in common terminal fonts, for users' prompts and status bars; impl documents it in docs. shed's own output does not start using it. |

## Files

- `shed.svg`, `shed-16.svg`, `shed-32.svg`: the mark masters impl copies to `assets/logo/`.
- `pixels.py`: writes `shed-16.svg` and `shed-32.svg` from their pixel grids.
- `mark.html`, `readme.html`, `terminal.html`, `page.css`: the mockups. `readme.html#dark` is the dark theme.
- `render.sh`: renders every PNG here with a headless Chromium named in `CHROME`.
