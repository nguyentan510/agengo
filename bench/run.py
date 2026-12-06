#!/usr/bin/env python3
"""Benchmark runner: one brief, one arm, N times, one JSON line per run.

Arms
  direct   `claude -p` once on the brief (what a person gets without agengo)
  lane-s   the same, planned with `plan --lane single` (one task, one jobs)
  agengo   agengo init, spec, plan, run with the same brief and the default
           roles (spec answers: accept every recommendation)

This spends real money. `--cap-usd` is required: before each run the runner
adds up the cost recorded in the results file and stops when the cap is
reached. See bench/README.md.
"""
import argparse, json, os, re, shutil, subprocess, sys, tempfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
HINT = "Plan paths never end with a slash: write `web/lib`, not `web/lib/`."
PRINCIPLES = """# Principles
- Node 22, no dependencies, tests with `node --test`.
- CLI entry point: bin/invoice.js.
"""


def sh(cmd, cwd, env=None, timeout=3600, check=False):
    t0 = time.time()
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    if check and p.returncode:
        raise RuntimeError(f"{cmd} failed: {p.stderr[-800:]}")
    return p, time.time() - t0


def agent_env():
    env = dict(os.environ)
    token = env.get("AGENGO_CLAUDE_TOKEN") or env.get("CLAUDE_CODE_OAUTH_TOKEN")
    if token:
        env["CLAUDE_CODE_OAUTH_TOKEN"] = token
    return env


def spent(results):
    total = 0.0
    if os.path.exists(results):
        for line in open(results):
            try:
                total += json.loads(line).get("cost_usd") or 0.0
            except ValueError:
                pass
    return total


def used_costs(text):
    """Dollar figures agengo prints for single agent calls (`... used ... $0.2331`)."""
    return [float(m.group(1)) for line in text.splitlines() if " used " in line
            for m in [re.search(r"\$(\d+\.\d+)", line)] if m]


def hidden(task, tree):
    p, _ = sh(["node", "--test", os.path.join(HERE, task, "hidden.test.js")], tree,
              env={**os.environ, "INVOICE_DIR": tree})
    out = p.stdout
    num = lambda k: int(re.search(rf"^# {k} (\d+)", out, re.M).group(1)) if re.search(rf"^# {k} (\d+)", out, re.M) else None
    failed = re.findall(r"^not ok \d+ - (.+)$", out, re.M)
    return {"hidden_pass": num("pass"), "hidden_fail": num("fail"), "hidden_failed": failed}


def lines_of_code(tree):
    files = subprocess.run(["git", "ls-files"], cwd=tree, capture_output=True, text=True).stdout.split()
    code = tests = 0
    for f in files:
        if f.startswith(".agengo") or not f.endswith((".js", ".mjs")):
            continue
        n = sum(1 for _ in open(os.path.join(tree, f), errors="ignore"))
        if "test" in f:
            tests += n
        else:
            code += n
    return code, tests


def new_repo(task):
    d = tempfile.mkdtemp(prefix=f"bench-{task}-")
    for c in (["git", "init", "-q", "-b", "main"], ["git", "config", "user.email", "bench@example.invalid"],
              ["git", "config", "user.name", "bench"]):
        sh(c, d, check=True)
    open(os.path.join(d, ".gitignore"), "w").write("node_modules\n")
    sh(["git", "add", "-A"], d, check=True)
    sh(["git", "commit", "-q", "-m", "init"], d, check=True)
    return d


def run_direct(task, brief):
    d = new_repo(task)
    t0 = time.time()
    p = subprocess.run(["claude", "-p", "--permission-mode", "acceptEdits", "--allowedTools", "Bash",
                        "--output-format", "json", "--max-budget-usd", "4"],
                       cwd=d, env=agent_env(), input=brief, capture_output=True, text=True, timeout=1800)
    wall = time.time() - t0
    try:
        env = json.loads(p.stdout)
    except ValueError:
        env = {}
    sh(["git", "add", "-A"], d)
    sh(["git", "commit", "-q", "-m", "direct"], d)
    return {"dir": d, "tree": d, "wall_s": round(wall, 1), "cost_usd": env.get("total_cost_usd"),
            "turns": env.get("num_turns"), "is_error": env.get("is_error"), "interventions": 0}


def agengo_wait(ag, d, run_id, env, limit_s):
    deadline = time.time() + limit_s
    while time.time() < deadline:
        p, _ = sh([ag, "status", run_id, "--json"], d, env=env)
        try:
            st = json.loads(p.stdout)
        except ValueError:
            time.sleep(10)
            continue
        state = st.get("state") or st.get("run", {}).get("state")
        if state in ("delivered", "done", "blocked", "failed", "stopped", "awaiting_approval"):
            return state, st
        time.sleep(15)
    return "timeout", {}


def run_agengo(task, brief, ag, jobs, sandbox, lane=None):
    d = new_repo(task)
    env = agent_env()
    log = {"dir": d}
    t_all = time.time()
    open(os.path.join(d, "README.md"), "w").write("# invoice\n")
    sh([ag, "init"], d, env=env)
    os.makedirs(os.path.join(d, ".agengo", "plans"), exist_ok=True)
    open(os.path.join(d, ".agengo", "principles.md"), "w").write(PRINCIPLES)
    sh(["git", "add", "-A"], d)
    sh(["git", "commit", "-q", "-m", "agengo init"], d)
    cost = 0.0
    phases = {}
    t0 = time.time()
    p, _ = sh([ag, "spec", "--idea", brief, "--sandbox", sandbox], d, env=env)
    cost += sum(used_costs(p.stderr + p.stdout))
    p2, _ = sh([ag, "spec", ".agengo/spec.yaml", "--proceed", "--sandbox", sandbox], d, env=env)
    cost += sum(used_costs(p2.stderr + p2.stdout))
    p3, _ = sh([ag, "spec", ".agengo/spec.yaml", "--approve"], d, env=env)
    phases["spec_s"] = round(time.time() - t0, 1)
    if p3.returncode:
        log.update(outcome="spec_not_approved", detail=(p3.stderr + p3.stdout)[-600:])
        return log
    plan_failures = 0
    plan_cost = 0.0
    t0 = time.time()
    for attempt in range(3):
        # a plain `plan --spec` drafts only the P1 stories; the brief wants all of them
        ids = re.findall(r"^- id: (US-\d+)", open(os.path.join(d, ".agengo", "spec.yaml")).read(), re.M)
        p, _ = sh([ag, "plan", "--spec", ".agengo/spec.yaml", "--stories", ",".join(ids), "--format", "yaml", "--sandbox", sandbox] + (["--lane", lane] if lane else []), d, env=env)
        c = sum(used_costs(p.stderr))
        cost += c
        plan_cost += c
        if p.returncode == 0 and p.stdout.strip():
            open(os.path.join(d, ".agengo", "plans", "bench.yaml"), "w").write(p.stdout)
            break
        plan_failures += 1
        # what a person does: add the missing rule to principles.md and try again
        with open(os.path.join(d, ".agengo", "principles.md"), "a") as f:
            f.write("- " + HINT + "\n")
        sh(["git", "add", "-A"], d)
        sh(["git", "commit", "-q", "-m", "principles"], d)
    phases["plan_s"] = round(time.time() - t0, 1)
    log.update(plan_failures=plan_failures, plan_cost_usd=round(plan_cost, 4), **phases)
    if not os.path.exists(os.path.join(d, ".agengo", "plans", "bench.yaml")):
        log.update(outcome="no_plan", cost_usd=round(cost, 4))
        return log
    sh(["git", "add", "-A"], d)
    sh(["git", "commit", "-q", "-m", "plan"], d)
    t0 = time.time()
    sh([ag, "run", ".agengo/plans/bench.yaml", "--id", "bench", "--sandbox", sandbox, "--jobs", str(jobs)], d, env=env)
    state, status = agengo_wait(ag, d, "bench", env, 3600)
    interventions = 0
    # a generic retry only; anything that needs a plan edit is left for a person and counted
    while state == "blocked" and interventions < 2:
        inbox, _ = sh([ag, "inbox", "bench", "--json"], d, env=env)
        log.setdefault("blocked_inbox", []).append(inbox.stdout[-1500:])
        break
    phases["run_s"] = round(time.time() - t0, 1)
    m, _ = sh([ag, "metrics", "bench", "--json"], d, env=env)
    try:
        metrics = json.loads(m.stdout)
        run_cost = metrics.get("usage_total", {}).get("cost_usd") or 0.0
        log["metrics"] = {k: metrics.get(k) for k in ("roles", "role_models", "parallelism", "additional_task_attempts")}
        log["first_review_pass"] = metrics.get("reliability", {}).get("first_review_pass_rate")
    except ValueError:
        run_cost = 0.0
    cost += run_cost
    log.update(run_cost_usd=round(run_cost, 4), cost_usd=round(cost, 4), run_state=state,
               wall_s=round(time.time() - t_all, 1), interventions=interventions,
               outcome="delivered" if state in ("delivered", "done") else state)
    # tests run on the delivered branch
    tree = tempfile.mkdtemp(prefix="bench-tree-")
    shutil.rmtree(tree)
    w, _ = sh(["git", "worktree", "add", "-f", tree, "agengo/bench"], d)
    log["tree"] = tree if w.returncode == 0 else None
    return log


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--arm", choices=["direct", "agengo", "lane-s"], required=True)
    ap.add_argument("--task", default="invoice")
    ap.add_argument("-n", type=int, default=1)
    ap.add_argument("--cap-usd", type=float, required=True, help="stop when recorded cost reaches this")
    ap.add_argument("--agengo", default="agengo")
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--sandbox", default="strict")
    ap.add_argument("--out", default=os.path.join(HERE, "results"))
    ap.add_argument("--label", default="")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    results = os.path.join(a.out, f"{a.task}-{a.arm}{('-' + a.label) if a.label else ''}.jsonl")
    all_results = lambda: sum(spent(os.path.join(a.out, f)) for f in os.listdir(a.out) if f.endswith(".jsonl"))
    brief = open(os.path.join(HERE, a.task, "brief.md")).read()
    for i in range(a.n):
        if all_results() >= a.cap_usd:
            print(f"cap {a.cap_usd} reached ({all_results():.2f}); stopping", file=sys.stderr)
            break
        row = run_direct(a.task, brief) if a.arm == "direct" else run_agengo(a.task, brief, a.agengo, 1 if a.arm == "lane-s" else a.jobs, a.sandbox, "single" if a.arm == "lane-s" else None)
        tree = row.get("tree")
        if tree and os.path.isdir(tree):
            row.update(hidden(a.task, tree))
            row["loc_code"], row["loc_test"] = lines_of_code(tree)
        row.update(arm=a.arm, task=a.task, n=i + 1, when=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
        with open(results, "a") as f:
            f.write(json.dumps(row) + "\n")
        print(json.dumps({k: row.get(k) for k in ("arm", "n", "cost_usd", "wall_s", "hidden_pass", "hidden_fail", "outcome", "interventions")}), flush=True)


if __name__ == "__main__":
    main()
