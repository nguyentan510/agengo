# Architecture

A map of the source code for people and coding agents who change agengo. It says which module does what and how a run flows through them. It does not repeat user-facing behaviour: for that see the [reference](reference.md). The rules every change must respect are the invariants D1–D8 in [CONTRIBUTING](../CONTRIBUTING.md#the-invariants).

agengo is one Rust binary (`src/main.rs` and the modules below) with no daemon. Every command reads and writes a SQLite database inside the repository's `.git/` folder, so a run survives a crash and any later command can pick it up.

## Modules

| Module | Responsibility |
|---|---|
| `main.rs` | The CLI (clap definitions), the dispatch of every command, exit codes, closed-pipe handling |
| `commands/` | The commands that are more than a call into another module: `plan.rs` (`agengo plan`), `run.rs` (`agengo run`), `init.rs` (`agengo init`), `go.rs` (`agengo go`: finds the next step from the files and state, and starts or prints it) |
| `spec/` | `agengo spec`: the interview that turns an idea into a spec, question limits, approval digest and code, `--decision` (`mod.rs`); validation of the spec and its questions (`validate.rs`); saved plan drafts (`drafts.rs`); the C0–C4 coverage checks against a plan and the spec kept with a run (`plan_link.rs`) |
| `contract.rs` | Validation of plans and role catalogs against the schemas in `specs/`, identifier and scope-path rules, `owns` overlap tests, embeds `specs/state.sql` and built-in prompts |
| `plan.rs` | Typed view (`Plan`, `Task`, `Quality`, …) of a plan that `contract` has validated |
| `agent.rs` | Typed `Assignment` (the request sent to an agent) and `Outcome` (the reply), with checks on reply fields |
| `adapter.rs` | Starts the agent process and reads its result: runs it with a timeout, hides API-key variables in `subscription` mode, reads usage before errors, and turns login problems into an action request |
| `config.rs` | `.agengo/config.yaml`: the repository's choice of agent (`agent:`), read and written here |
| `driver/` | What differs between agents, behind one `Driver` trait (`choose.rs` decides which agent a command uses: flag, `AGENGO_AGENT`, config, the only one installed): `claude.rs` (Claude Code by default; the tools and permissions per role) `text.rs` with `reply.rs` (agents started by name from `specs/agents.yaml`, whose final message is searched for a JSON object) and `custom.rs` (`--agent EXECUTABLE`, the JSON adapter protocol) |
| `process.rs` | Running commands with timeouts, output limits and process groups (Job Objects on Windows); the `Repo` type; Git helpers that ignore hooks |
| `store.rs` | The SQLite connection, the per-run lock, settings, and notices (requests) as rows |
| `engine/` | The coordinator. `mod.rs`: the `Engine` type, notices and requests, checks, and the `execute` loop; `dispatch.rs`: preparing and starting an attempt, build handoff; `complete.rs`: handling an agent's reply; `integrate.rs`: integration, final steps and delivery |
| `handoff.rs` | How a Builder's work becomes a candidate commit (worktree or commit handoff), scope checks on the changed paths, and pinning candidates as `refs/agengo/builds/<run>/<attempt>` |
| `context.rs` | Builds the context packet an agent receives (decisions, related tasks, review findings, `last_failure`, spec excerpts) and records findings and their resolutions |
| `quality.rs` | Duplicate-function detection (tree-sitter) and the whole-branch review at the end of a run |
| `verification.rs` | The optional finding verifier (`quality.verify_findings`) |
| `guard.rs` | Records Git hooks and configuration at the start and stops the run if an agent changed them |
| `failure.rs` | Typed failures the engine branches on |
| `control.rs` | `status` (and `--watch`), `pause`, `resolve`, `amend`, `respond` |
| `frame.rs` | Reads `.agengo/frame.yaml`: what a person lets a conductor answer (`mode`, `limits`); `control.rs` enforces it for `respond --by conductor` |
| `inbox.rs` | The decision inbox: requests as text or JSON, each with the command that answers it |
| `report.rs` | `report ID`: what proves each acceptance criterion (its `check`, waivers, conductor decisions) |
| `estimate.rs` | `run --estimate`: a cost range for a plan from what the repository's earlier integrated tasks cost as agents reported it (median and extremes or quartiles, per task and per criterion); never a price list |
| `lane.rs` | Lane advice for `go` and `plan --lane single`: whether a goal is small enough for one task, one Builder session and one independent review (the review is never skipped) |
| `metrics.rs` | `metrics ID` and `metrics --all`, including the reliability figures |
| `usage.rs` | Token and cost accounting for attempts, from Claude Code or from an adapter |
| `init.rs` | `agengo init`: installs the skill, the `AGENTS.md` section, `.agengo/principles.md` and `.agengo/plans/` |
| `detect.rs` | Guesses the project's stack and commands from files in its root, for the starting `principles.md` that `init` writes (suggestions, never facts) |
| `offer.rs` | The yes/no questions `init` asks on a terminal (first commit, sandbox tools), and the check that holds back files that look like secrets |
| `credentials.rs` | Where the Claude subscription token comes from: `AGENGO_CLAUDE_TOKEN` (mapped to `CLAUDE_CODE_OAUTH_TOKEN` for Claude Code, because Claude Code Cloud drops that name), the private file `agengo auth claude` writes, and the Cloud-or-local host check |
| `sandbox.rs` | Confining the agents: which agents have an OS sandbox agengo can switch on, the environment variables an agent is given, and wrapping a plan's own commands in bubblewrap (`--sandbox`, `sandbox:` in the config) |
| `platform.rs` | Which environment agengo runs in (Linux, WSL2, container, macOS, Windows), how well it is supported and what to tell the user about it |
| `preflight.rs` | What `init` checks before it writes anything: blocks and warnings, each with the command that fixes it |
| `setup.rs` | `agengo setup`: what a Linux or WSL2 machine still needs; prints the commands, and with `--apply` installs packages |
| `doctor.rs` | `agengo doctor`: one `ok`/`warn`/`fail` line per check that this machine and repository are ready for a run |
| `agent_check.rs` | `agengo agent check`: one cheap real attempt in a scratch repository to show an agent can reply in the agreed format, write files and run commands |

## Data that is not code

| Path | Contents | Used by |
|---|---|---|
| `specs/*.schema.json` | JSON Schemas for plans, requests, outcomes, usage, specs and role output | `contract.rs`, adapters, planners |
| `specs/state.sql` | The state database schema | `contract.rs` (compiled in), `store.rs` |
| `specs/roles.yaml`, `specs/prompts/*.md` | Default role catalog and prompts, compiled into the binary; overridden by `--roles` | `contract::builtin_asset` |
| `specs/skill/SKILL.md`, `specs/principles-template.md` | Templates that `agengo init` writes into the user's repository | `init.rs`, `spec/` |
| `tests/system.rs`, `tests/support/mod.rs` | System tests that run the binary against temporary Git repositories with a simulated adapter | CI |

The prompts and skill are part of the product: changing one changes what agents are told, so treat that like a code change.

## How a run flows

1. `plan` (or a file you wrote) is validated by `contract::validate_plan` and typed by `plan.rs`. `run` stores the plan, its spec and the role profile in the state database, takes the run lock and starts an `Engine` (`engine/`).
2. `Engine::execute` loops over the tasks. It chooses tasks that are ready (dependencies integrated, `owns` disjoint from every running task, not paused) up to `--jobs`.
3. For each task, `dispatch` builds an `Assignment` with the context packet, prepares a worktree (`handoff::prepare`) and calls the agent through `adapter.rs`.
4. `complete` handles the reply. A Builder's work is captured as a candidate commit; `handoff::scope` rejects changes outside `owns`; the task's `verify` commands run in a clean worktree (`checks`).
5. A Reviewer gets the exact candidate SHA. Findings are stored with a severity; only blocking ones send the task back to the Builder, up to the review limit. With `verify_findings`, the verifier may first refute them.
6. `integrate` merges a passed task into `agengo/<run-id>` in an integration worktree and runs `integration_verify`.
7. When all tasks are integrated, `final_steps` runs `final_verify`, the quality gates and the optional whole-branch review. `delivery` then marks the run delivered.
8. Anything that needs a person (an approval, a decision, an action, missing information, an incident) becomes a notice with a `Y-xx` code in `inbox.rs`; the run keeps going with the tasks that do not depend on it. `respond`, `resolve` and `amend` (in `control.rs`) record the answer, and `resume` continues.

Every attempt keeps its request, result, timing and usage in the database, which is what `status`, `inbox` and `metrics` read.

## Where state lives

- `.git/agengo/state.sqlite3`: runs, plans (every revision), tasks, attempts, findings, notices, spec copies.
- `.git/agengo/drafts/`: the planner's draft while it still has questions for a spec.
- `refs/agengo/builds/<run>/<attempt>`: candidate commits pinned so Git does not discard them.
- `agengo/<run-id>`: the branch that holds integrated work. This is the only branch agengo writes (D1).
- Worktrees under `~/.cache/agengo/worktrees` or `AGENGO_WORKTREES`.

## Design records

Why the spec stage works as it does: [design/spec-stage.md](design/spec-stage.md). Finished designs are kept in [design/archive/](design/archive/).
