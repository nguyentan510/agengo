#!/usr/bin/env python3
"""Hybrid adapter: build = scripted (plants known bugs), review = real Claude Code with agengo's own review prompt."""
import json, os, sys, subprocess, shutil, time
req = json.load(sys.stdin)
role = req["role"]; head = req.get("head")
HERE = os.path.dirname(os.path.abspath(__file__))
IMPL = os.environ.get("BENCH_IMPL", HERE)
SPECS = os.environ.get("BENCH_SPECS", os.path.join(HERE, "..", "..", "specs"))
def out(o):
    json.dump(o, sys.stdout); sys.exit(0)
if role == "build":
    tid = req["task"]["id"]
    src = os.path.join(IMPL, tid)
    for root, _, files in os.walk(src):
        for f in files:
            p = os.path.join(root, f); rel = os.path.relpath(p, src)
            os.makedirs(os.path.dirname(rel) or ".", exist_ok=True); shutil.copy(p, rel)
    out({"status": "ready", "head": head, "summary": f"implemented {tid}; own tests pass"})
if role == "review":
    prompt = open(f"{SPECS}/prompts/review.md").read()
    schema = json.dumps(json.load(open(f"{SPECS}/outcome.schema.json")))
    log = os.environ.get("REVLOG")
    t0 = time.time()
    env = dict(os.environ); env["CLAUDE_CODE_OAUTH_TOKEN"] = os.environ.get("AGENGO_CLAUDE_TOKEN", "")
    cmd = ["claude", "-p", "--output-format", "json", "--json-schema", schema, "--tools", "Read,Grep,Glob,Bash",
           "--permission-mode", "default", "--allowedTools", "Bash", "--strict-mcp-config"]
    r = subprocess.run(cmd, input=prompt + "\n\n" + json.dumps(req), capture_output=True, text=True, env=env)
    d = json.loads(r.stdout)
    so = d["structured_output"]
    u = d.get("usage", {})
    so["usage"] = {"input_tokens": u.get("input_tokens", 0), "output_tokens": u.get("output_tokens", 0),
                   "cache_read_tokens": u.get("cache_read_input_tokens", 0), "cache_write_tokens": u.get("cache_creation_input_tokens", 0),
                   "cost_usd": d.get("total_cost_usd", 0)}
    if log:
        open(log, "a").write(json.dumps({"task": req["task"]["id"], "cost": d.get("total_cost_usd"), "secs": round(time.time() - t0, 1), "outcome": {k: so.get(k) for k in ("status", "summary", "findings")}}) + "\n")
    out(so)
out({"status": "pass", "head": head, "summary": "ok"})
