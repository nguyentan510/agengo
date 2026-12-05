# bench: measuring agengo against using an agent directly

Not part of the build and never run by CI: every run here calls a real agent and **spends real money**.

## What is here

| Path | What |
|---|---|
| `invoice/brief.md` | The brief: a Node CLI that turns an order CSV and a price list into an invoice (about 510 words) |
| `invoice/hidden.test.js` | 33 acceptance tests the agents never see. `INVOICE_DIR=<repo> node --test invoice/hidden.test.js` |
| `invoice/reference/bin/invoice.js` | A reference implementation that passes all 33, to check the tests themselves |
| `planted-bugs/` | Seven small tasks (T1 to T7) with an implementation per task, five of them with a planted bug that its own tests miss, and `adapter.py`: build is scripted, review is the real Claude Code with agengo's own review prompt. `plan.yaml` is the plan, `probe/` the checks that show each bug |
| `run.py` | Runs one arm on a brief N times and writes one JSON line per run |

Test **R28** of the hidden suite is stricter than the brief (it wants the option name in the error message). When it is the only failure, count the run as 33/33 by behaviour, and say so.

## Running

```bash
# direct: one `claude -p` on the brief
python3 bench/run.py --arm direct -n 3 --cap-usd 25 --out /tmp/bench-results

# agengo: init, spec (accept every recommendation), plan, run
python3 bench/run.py --arm agengo -n 3 --cap-usd 25 --agengo ./target/release/agengo --out /tmp/bench-results
```

- `--cap-usd` is required. Before each run the runner adds up the cost already recorded in every `*.jsonl` in `--out` and stops at the cap. It cannot stop a run that is already going, so a run can end above the cap.
- Needs `claude` logged in (or `AGENGO_CLAUDE_TOKEN`), Node 22, Git, and for `--sandbox strict` the tools `agengo setup --apply` installs.
- The agengo arm starts from the same `principles.md` every time. When the planner fails (for example a path ending in `/`), it adds one line to `principles.md` and plans again, as a person would, and counts the failed plans and their cost.
- A run that blocks is not repaired: the runner records `outcome: blocked`, the inbox text and leaves the repository in place. Count those as interventions.
- Results are one JSON line per run: cost, wall time, turns (direct), the `metrics` roles and parallelism (agengo), hidden test counts, lines of code.

## Reviewer regression (planted bugs)

```bash
cd $(mktemp -d) && git init -q && git commit -q --allow-empty -m init
agengo run <repo>/bench/planted-bugs/plan.yaml --agent <repo>/bench/planted-bugs/adapter.py \
  --sandbox off --builder-handoff worktree --jobs 3 --id rev
```

T1 to T5 carry a bug the task's own tests miss; T6 is clean; T7 has a rare precision flaw. The reviewer should block T1 to T5 on the first round. Measured on 2026-12-05: 5/5 (see `agengo-chung-minh` in the project files).

## Comparing

Report medians and ranges, never one run. Ratios are agengo cost over direct cost (and time over time) on the same brief. Keep failed and blocked runs in the table.
