"""Generate agengo brand assets as self-contained SVG (text converted to paths)."""
import os
import sys
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.varLib import instancer

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)
HERE = os.path.dirname(os.path.abspath(__file__))

_fonts = {}


def font(key):
    if key not in _fonts:
        if key == "grotesk":
            f = TTFont(os.path.join(HERE, "SpaceGrotesk.ttf"))
            f = instancer.instantiateVariableFont(f, {"wght": 700})
        else:
            f = TTFont({
                "inter": "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
                "inter-reg": "/usr/share/fonts/opentype/inter/Inter-Medium.otf",
                "mono": "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            }[key])
        _fonts[key] = f
    return _fonts[key]


def text_path(text, key, size, x=0, y=0, anchor="start", tracking=0.0):
    """Return (svg path data, advance width) for text with baseline at y."""
    f = font(key)
    cmap = f.getBestCmap()
    gs = f.getGlyphSet()
    scale = size / f["head"].unitsPerEm
    names = [cmap.get(ord(ch), ".notdef") for ch in text]
    width = sum(gs[n].width for n in names) * scale + tracking * size * max(len(names) - 1, 0)
    if anchor == "middle":
        x -= width / 2
    elif anchor == "end":
        x -= width
    pen = SVGPathPen(gs, ntos=lambda v: f"{v:.2f}".rstrip("0").rstrip("."))
    cursor = x
    for n in names:
        tp = TransformPen(pen, (scale, 0, 0, -scale, cursor, y))
        gs[n].draw(tp)
        cursor += gs[n].width * scale + tracking * size
    return pen.getCommands(), width


def write(name, body, w, h, title):
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" '
           f'role="img" aria-label="{title}"><title>{title}</title>{body}</svg>\n')
    with open(os.path.join(OUT, name), "w") as fh:
        fh.write(svg)


# ---------- Mark ----------
INDIGO, SKY, EMERALD = "#4F46E5", "#0EA5E9", "#10B981"
INK, PAPER = "#0F172A", "#F8FAFC"


def mark(x=0, y=0, s=1.0, gid="g"):
    """Three parallel task lanes converge into one verified node (check)."""
    t = f'transform="translate({x} {y}) scale({s})"'
    return f'''<defs><linearGradient id="{gid}" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="{INDIGO}"/><stop offset="1" stop-color="{SKY}"/></linearGradient></defs>
<g {t}><rect width="128" height="128" rx="30" fill="url(#{gid})"/>
<g fill="none" stroke="#fff" stroke-width="7.5" stroke-linecap="round">
<path d="M30 34 C56 34 56 64 74 64"/><path d="M30 64 H74"/><path d="M30 94 C56 94 56 64 74 64"/></g>
<g fill="#fff"><circle cx="30" cy="34" r="8.5"/><circle cx="30" cy="64" r="8.5"/><circle cx="30" cy="94" r="8.5"/>
<circle cx="90" cy="64" r="21"/></g>
<path d="M80.5 64.5 L87.5 71.5 L100 57.5" fill="none" stroke="{EMERALD}" stroke-width="6.5" stroke-linecap="round" stroke-linejoin="round"/></g>'''


write("logo-mark.svg", mark(), 128, 128, "agengo")


def lockup(color, name, tagline=None, tag_color=None):
    size = 92
    d, w = text_path("agengo", "grotesk", size, x=160, y=96, tracking=-0.02)
    body = mark(gid="g" + name.split(".")[0].replace("-", "")) + f'<path d="{d}" fill="{color}"/>'
    width = int(160 + w + 8)
    height = 128
    if tagline:
        td, tw = text_path(tagline, "inter-reg", 21, x=163, y=124)
        body += f'<path d="{td}" fill="{tag_color}"/>'
        width = max(width, int(163 + tw + 8))
        height = 136
    write(name, body, width, height, "agengo")


lockup(INK, "logo.svg")
lockup(PAPER, "logo-dark.svg")

# ---------- Workflow diagram ----------
STAGES = {
    "en": [("Plan", "YAML / JSON"), ("Build", "own worktree"), ("Verify", "your tests"),
           ("Review", "attests SHA"), ("Integrate", "merge + checks"), ("Deliver", "agengo/<run-id>")],
    "vi": [("Plan", "YAML / JSON"), ("Build", "worktree riêng"), ("Verify", "test của bạn"),
           ("Review", "xác nhận SHA"), ("Integrate", "gộp + kiểm tra"), ("Deliver", "nhánh agengo/<run-id>")],
}
LOOP = {"en": ("changes requested · failed checks", "Decision inbox · Y-xx", "you answer: A / B / note"),
        "vi": ("yêu cầu sửa · kiểm tra lỗi", "Hộp quyết định · Y-xx", "bạn trả lời: A / B / ghi chú")}


def icon(kind, cx, cy, c):
    sw = 'fill="none" stroke="%s" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"' % c
    if kind == "Plan":
        return (f'<g {sw}><rect x="{cx-10}" y="{cy-12}" width="20" height="24" rx="3"/>'
                f'<path d="M{cx-5} {cy-4}h10M{cx-5} {cy+1}h10M{cx-5} {cy+6}h6"/></g>')
    if kind == "Build":
        return f'<g {sw}><path d="M{cx-4} {cy-8} L{cx-12} {cy} L{cx-4} {cy+8}M{cx+4} {cy-8} L{cx+12} {cy} L{cx+4} {cy+8}"/></g>'
    if kind == "Verify":
        return f'<g {sw}><circle cx="{cx}" cy="{cy}" r="11"/><path d="M{cx-5} {cy} l4 4 l7 -8"/></g>'
    if kind == "Review":
        return f'<g {sw}><circle cx="{cx-2}" cy="{cy-2}" r="8"/><path d="M{cx+4} {cy+4} l7 7"/></g>'
    if kind == "Integrate":
        return (f'<g {sw}><circle cx="{cx-7}" cy="{cy-8}" r="3"/><circle cx="{cx-7}" cy="{cy+9}" r="3"/>'
                f'<circle cx="{cx+8}" cy="{cy-2}" r="3"/><path d="M{cx-7} {cy-5}v11M{cx-7} {cy+3} C{cx-7} {cy-2} {cx+8} {cy+2} {cx+8} {cy+1}"/></g>')
    return f'<g {sw}><path d="M{cx-11} {cy+1} l6 6 l14 -15"/></g>'


def workflow(lang, dark):
    bg, card, border = ("#0D1117", "#161B22", "#30363D") if dark else ("#FFFFFF", "#F8FAFC", "#E2E8F0")
    ink, muted = ("#E6EDF3", "#8B949E") if dark else (INK, "#64748B")
    W, H = 1200, 360
    parts = [f'<rect width="{W}" height="{H}" rx="20" fill="{bg}"/>',
             '<defs><marker id="a" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
             f'<path d="M0 0L10 5L0 10z" fill="{muted}"/></marker></defs>']
    n, bw, bh, top = 6, 150, 120, 36
    gap = (W - 80 - n * bw) / (n - 1)
    xs = [40 + i * (bw + gap) for i in range(n)]
    colors = ["#64748B", INDIGO, EMERALD, "#7C3AED", SKY, EMERALD]
    for i, ((title, sub), x) in enumerate(zip(STAGES[lang], xs)):
        last = i == n - 1
        fill = ("#0F2A22" if dark else "#ECFDF5") if last else card
        stroke = EMERALD if last else border
        parts.append(f'<rect x="{x}" y="{top}" width="{bw}" height="{bh}" rx="14" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>')
        parts.append(icon(title, x + bw / 2, top + 32, colors[i]))
        d, _ = text_path(title, "inter", 19, x + bw / 2, top + 76, "middle")
        parts.append(f'<path d="{d}" fill="{ink}"/>')
        d, _ = text_path(sub, "inter-reg", 13.5, x + bw / 2, top + 98, "middle")
        parts.append(f'<path d="{d}" fill="{muted}"/>')
        if not last:
            parts.append(f'<path d="M{x+bw+6} {top+bh/2} H{x+bw+gap-8}" stroke="{muted}" stroke-width="2" marker-end="url(#a)"/>')
    # feedback loop: from Verify/Review/Integrate back to Build, via inbox
    loop_y = top + bh + 55
    bx = xs[1] + bw / 2
    parts.append(f'<path d="M{xs[4]+bw/2} {top+bh+4} V{loop_y} H{bx} V{top+bh+10}" fill="none" stroke="#F59E0B" '
                 f'stroke-width="2" stroke-dasharray="6 5" marker-end="url(#a)"/>')
    for k in (2, 3):
        parts.append(f'<path d="M{xs[k]+bw/2} {top+bh+4} V{loop_y}" fill="none" stroke="#F59E0B" stroke-width="2" stroke-dasharray="6 5"/>')
    label, inbox, answer = LOOP[lang]
    d, lw = text_path(label, "inter-reg", 13.5, bx + 14, loop_y + 22, "start")
    parts.append(f'<path d="{d}" fill="#B45309"/>' if not dark else f'<path d="{d}" fill="#F59E0B"/>')
    icx = xs[3] + bw / 2 + 60
    ix, iy, iw, ih = icx - 170, loop_y + 18, 340, 54
    parts.append(f'<path d="M{icx} {loop_y} V{iy}" stroke="#F59E0B" stroke-width="2" stroke-dasharray="6 5"/>')
    parts.append(f'<rect x="{ix}" y="{iy}" width="{iw}" height="{ih}" rx="12" fill="{"#2B1D05" if dark else "#FFFBEB"}" stroke="#F59E0B" stroke-width="1.5"/>')
    d, _ = text_path(inbox, "inter", 16, ix + iw / 2, iy + 23, "middle")
    parts.append(f'<path d="{d}" fill="{ink}"/>')
    d, _ = text_path(answer, "inter-reg", 13, ix + iw / 2, iy + 42, "middle")
    parts.append(f'<path d="{d}" fill="{muted}"/>')
    H2 = int(iy + ih + 24)
    parts[0] = f'<rect width="{W}" height="{H2}" rx="20" fill="{bg}"/>'
    write(f"workflow.{lang}{'-dark' if dark else ''}.svg", "".join(parts), W, H2,
          "agengo workflow: plan, build, verify, review, integrate, deliver")


for lang in ("en", "vi"):
    for dark in (False, True):
        workflow(lang, dark)
print("ok", sorted(os.listdir(OUT)))
