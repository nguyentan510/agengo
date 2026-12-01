# Brand asset sources

The files in `assets/` are generated from this directory. All text in the SVG files is converted to outlines, so the logo looks identical everywhere. This directory is marked `linguist-vendored` in `.gitattributes`, so GitHub's language bar ignores it.

| File | Produces |
|---|---|
| `gen.py` | `logo*.svg` and `workflow.{en,vi}[-dark].svg` (needs `fonttools`) |
| `png.js` | `logo-mark-512.png`, `apple-touch-icon.png`, `favicon-32.png`, `logo-1200.png`, `logo-dark-1200.png` |
| `social.html`, `snap.js` | `social-preview.png` (1280×640) and `demo-terminal.png` (2× scale) |
| `terminal.py`, `demo-terminal.txt` | `demo-terminal.txt` is **real** output of `agengo status`, `agengo metrics` and `git log` after a Claude Code run; `terminal.py` turns it into the HTML page that `snap.js` captures |

## Regenerating

```bash
cd assets/src
B=$(mktemp -d) && cp * "$B" && cd "$B"
curl -sSfLo SpaceGrotesk.ttf "https://raw.githubusercontent.com/google/fonts/main/ofl/spacegrotesk/SpaceGrotesk%5Bwght%5D.ttf"
curl -sSfLo JetBrainsMono.ttf "https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf"
python3 -m venv venv && ./venv/bin/pip install fonttools
./venv/bin/python gen.py "$B/out"          # needs the Inter font installed (/usr/share/fonts/opentype/inter)
python3 terminal.py "$B"
node png.js "$B" && node snap.js "$B"      # needs Playwright and Chromium
```

Before running `snap.js`, paste the contents of `out/logo-dark.svg` into the logo slot of `social.html`. Copy the files from `$B/out` back to `assets/` when done.

## Colors

| Name | Hex | Used for |
|---|---|---|
| Indigo | `#4F46E5` | Logo gradient start, Build step |
| Sky | `#0EA5E9` | Logo gradient end, Integrate step |
| Emerald | `#10B981` | Check mark, Verify and Deliver steps |
| Amber | `#F59E0B` | Feedback loop, decision inbox |
| Ink / Paper | `#0F172A` / `#F8FAFC` | Text on light / dark backgrounds |

## Fonts

All three fonts are licensed under the [SIL Open Font License 1.1](https://openfontlicense.org), which allows embedding and converting glyphs to outlines:
- [Space Grotesk](https://github.com/floriankarsten/space-grotesk) for the "agengo" wordmark.
- [Inter](https://github.com/rsms/inter) for diagram labels and the social preview.
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) for the terminal screenshot.
