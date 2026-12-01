"""Build terminal.html from demo-terminal.txt (real agengo output). Usage: python3 terminal.py <dir>"""
import html
import re
import sys

d = sys.argv[1]
lines = open(f"{d}/demo-terminal.txt", encoding="utf-8").read().rstrip("\n").split("\n")
out = []
for line in lines:
    e = html.escape(line)
    if line.startswith("$ "):
        e = "<span class=p>$</span> <span class=c>" + e[2:] + "</span>"
    else:
        e = re.sub(r"^\[(DELIVERED)\]", r"<span class=ok>[\1]</span>", e)
        e = re.sub(r"^\[(METRICS)\]", r"<span class=info>[\1]</span>", e)
        e = re.sub(r"(\$\d+\.\d+)", r"<span class=money>\1</span>", e)
        e = re.sub(r"^(- )(Total)", r"\1<b>\2</b>", e)
        e = re.sub(r"^([*|\\/ ]+)([0-9a-f]{7})", r"<span class=g>\1</span><span class=h>\2</span>", e)
    out.append(e)
body = "\n".join(out)
style = """@font-face{font-family:JBM;src:url(JetBrainsMono.ttf);font-weight:100 800}
*{margin:0;box-sizing:border-box} body{background:transparent;padding:28px;width:1280px}
.win{background:#0D1117;border:1px solid #30363D;border-radius:14px;box-shadow:0 20px 50px rgba(0,0,0,.35);overflow:hidden}
.bar{height:40px;background:#161B22;border-bottom:1px solid #30363D;display:flex;align-items:center;padding:0 16px;gap:8px;font:600 13px Inter,sans-serif;color:#8B949E}
.d{width:12px;height:12px;border-radius:50%} .t{margin-left:12px}
pre{font:13.5px/1.6 JBM,monospace;color:#C9D1D9;padding:20px 22px 24px;white-space:pre-wrap}
.p{color:#3FB950;font-weight:bold} .c{color:#E6EDF3;font-weight:bold} .ok{color:#3FB950;font-weight:bold} .info{color:#58A6FF;font-weight:bold}
.money{color:#F2CC60} .g{color:#F778BA} .h{color:#D29922} b{color:#E6EDF3}"""
dots = "".join(f'<span class="d" style="background:{c}"></span>' for c in ("#FF5F57", "#FEBC2E", "#28C840"))
page = (f'<!doctype html><html><head><meta charset="utf-8"><style>{style}</style></head><body><div class="win">'
        f'<div class="bar">{dots}<span class="t">agengo — a real run with Claude Code</span></div>'
        f"<pre>{body}</pre></div></body></html>")
open(f"{d}/terminal.html", "w", encoding="utf-8").write(page)
