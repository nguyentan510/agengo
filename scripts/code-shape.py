#!/usr/bin/env python3
"""Report the longest and most deeply nested functions in src/.

A rough measure for the simplification work, not a lint: it scans indentation,
so a `match` arm or a closure counts as one level, and test modules are
skipped. Usage: scripts/code-shape.py [--top N] [--max-lines N] [--max-depth N]
With --max-lines or --max-depth it lists only the functions over that limit.
"""
import argparse
import pathlib
import re

FN = re.compile(r"^(\s*)(pub(\([a-z]+\))? )?(async )?fn (\w+)")


def functions(path):
    lines = path.read_text().split("\n")
    end = next(
        (i for i, l in enumerate(lines) if l.startswith(("mod tests", "#[cfg(test)]"))),
        len(lines),
    )
    found = []
    i = 0
    while i < end:
        m = FN.match(lines[i])
        if not m:
            i += 1
            continue
        indent = m.group(1)
        base = len(indent) // 4
        j = i
        while j < end and not lines[j].startswith(indent + "}"):
            j += 1
        depth = 0
        for line in lines[i + 1 : j]:
            if line.strip():
                depth = max(depth, (len(line) - len(line.lstrip())) // 4 - base - 1)
        found.append((j - i + 1, depth, str(path), m.group(5), i + 1))
        i += 1
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--top", type=int, default=15)
    ap.add_argument("--max-lines", type=int)
    ap.add_argument("--max-depth", type=int)
    args = ap.parse_args()
    root = pathlib.Path(__file__).resolve().parent.parent / "src"
    every = [f for p in sorted(root.rglob("*.rs")) for f in functions(p)]
    every = [(n, d, str(pathlib.Path(p).relative_to(root.parent)), name, line)
             for n, d, p, name, line in every]
    print(f"{len(every)} functions; {sum(1 for f in every if f[1] >= 5)} nested 5+ deep; "
          f"{sum(1 for f in every if f[0] > 100)} longer than 100 lines")
    if args.max_lines or args.max_depth:
        shown = [f for f in every
                 if (args.max_lines and f[0] > args.max_lines)
                 or (args.max_depth and f[1] > args.max_depth)]
        shown.sort(key=lambda f: (-f[0], f[2]))
    else:
        shown = sorted(every, key=lambda f: (-f[0], f[2]))[: args.top]
    for lines, depth, path, name, line in shown:
        print(f"{lines:4} lines  depth {depth}  {path}:{line}  {name}")


try:
    main()
except BrokenPipeError:
    # Output piped into `head` closed early; that is not an error.
    pass
