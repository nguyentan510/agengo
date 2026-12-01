# Changelog

## Unreleased

### Added
- **Finding verification** (`quality.verify_findings: true`). When a Reviewer requests changes, a verifier agent tries to refute each new `critical` or `high` finding at the same commit. Only a refutation with confidence of at least 0.8 clears a finding, which is then kept as `advisory` with the verifier's reasoning; an unsure verdict or a verifier failure keeps it blocking. When every blocking finding is refuted, the review counts as a pass and the task does not go back to the Builder. Applies to task reviews and the whole-branch review. Custom adapters receive a new `verify` role only when the option is on; a roles file without a `verify` role uses the built-in verifier. Adapted from the adversarial verification step in the MIT-licensed [ECC](https://github.com/affaan-m/ECC) review workflow.

### Changed
- **Review findings have a severity, and only `critical` and `high` findings block.** The Reviewer now rates each finding `critical`, `high`, `medium` or `low`. `medium` and `low` findings are stored as `advisory`, shown in `status --json`, and no longer send the task back to the Builder, so a review can pass with them. Adapters that omit `severity` keep the old behavior: their findings count as `high`. This also applies to the whole-branch review, where reuse findings that only suggest sharing code are now `medium`.
- **Sharper review instructions.** The Reviewer reads the code around each change, reports only findings it is confident about with evidence, merges repeats of one root cause into one finding, skips style and unchanged code, and checks for silent failures (swallowed errors, fallbacks that hide failures) and security problems. The guidance is adapted from the MIT-licensed [ECC](https://github.com/affaan-m/ECC) reviewer agents.

### Security
- **An agent could plant Git hooks or configuration that ran outside its worktree.** Worktrees share `hooks/` and `config` with your repository, so a Builder could install, say, a `post-checkout` hook that agengo's next `git worktree add` (and your own Git commands later) would run. agengo's Git commands now run with `core.hooksPath=/dev/null` and `core.fsmonitor=false`. During a run, agengo also records the repository's `config`, `config.worktree`, `hooks/` and `info/attributes`; if an agent attempt or a check changes them, the result is rejected and the task waits for an `action` request.
- agengo warns when one of your branches or tags moves while agents are running.

### Fixed
- **A check that left a background process running was reported as a timeout.** A command such as `sh -c "server & run-tests"` succeeded, but agengo waited for the background process to close its output and failed the check after `--timeout` (15 minutes by default). agengo now waits 2 seconds after the command exits, then stops what is left in its process group.

### Changed
- **Build candidates are pinned under `refs/agengo/builds/<run>/<attempt>`** instead of `refs/agent-flow/builds/…`, matching the project name. Refs left by 0.3.x are moved automatically by the next command that works on runs (`run`, `resume`, `respond`, `status`, `clean`, …), so paused runs resume with the same candidates. The state directory `.git/agent-flow/` keeps its name.
- **Agent replies are checked when they arrive.** Requests and replies are typed (`src/agent.rs`): a reply with an unknown `status` or `blocker.kind`, a non-string `summary`, or a field of the wrong type becomes an incident whose message names the field (for example `invalid agent reply: unknown variant "finished"`), instead of failing later with a generic error or being read as `null`. Missing lists still count as empty and unknown fields are still ignored. Stored requests from earlier versions are read unchanged.
- **Internal:** plans and tasks are now typed Rust structs (`src/plan.rs`) instead of `serde_json::Value` read by string keys, so a misspelled field is a compile error rather than a silently empty list (which, for `verify`, would have skipped the checks). The stored and transmitted JSON is unchanged; a task id missing from the plan is now an error instead of an empty task.
- Repository hooks no longer run during agengo's own merges and worktree operations. Hooks still run for Git commands the agents themselves execute.
- A setup command that installs hooks or changes Git configuration (for example husky or pre-commit) stops the run once with an `action` request; resuming accepts the change.

## 0.3.0

### Fixed
- **Claude Code could not write files.** Worktrees used to live under `.git/agent-flow/worktrees`, and Claude Code refuses to write to any path containing `.git/`. Worktrees now live in `~/.cache/agengo/worktrees/…`; override with `AGENGO_WORKTREES` or `XDG_CACHE_HOME`.
- **The Claude Builder was denied permissions in `-p` mode.** The Builder now runs with `--permission-mode acceptEdits --allowedTools Bash`, and the Reviewer with `--allowedTools Bash`.
- **Worktrees and temporary branches were never removed.** Each step's worktree is removed when the step finishes. On delivery, agengo removes all of the run's worktrees and temporary refs (`af-work/*`, `refs/agent-flow/builds/*`).
- **`commit` handoff sent unverified builds to the Reviewer.** The task's `setup` and `verify` now run on the Builder's commit before review, as in `worktree` handoff.

### Changed
- **English is now the project's single source language.** All CLI output (labels, notices, recommendations, errors) is in English, with labels such as `[PROGRESS]`, `[DECISION]`, `[DELIVERED]`, `[INBOX]` and `[METRICS]`. The terms are defined in [docs/glossary.md](docs/glossary.md). The main README and user guide are in English, and the Vietnamese versions moved to [README.vi.md](README.vi.md) and [docs/vi/](docs/vi/huong-dan.md). Notices recorded by older versions keep their original text.
- `quality.python_duplicates` accepts `off` | `warn` | `block`, and **defaults to `warn`**: duplicates produce a warning in the delivery notice instead of blocking. The old `true`/`false` mean `block`/`off`. In `block` mode the gate runs at every integration, so the Builder of the task that adds a duplicate has to fix it.
- Function fingerprints normalize parameter and local variable names, so copies with renamed variables are found. Functions that only store attributes (`self.x = x`) are ignored.
- Agent incidents (crash, timeout, reply that breaks the contract), dependency errors and failed final checks now raise a `decision` request with a `Y-xx` code, instead of an `incident` notice nobody could answer.
- `status`, `inbox` and notices print the exact `agengo respond …` command. `inbox --json` and `status --json` include `command` / `respond_command`.
- When `af/<run>` is changed outside agengo, the error message includes the `git update-ref` command that restores it.

### Added
- **Distribution.** Prebuilt binaries for Linux and macOS (x64 and arm64) on GitHub Releases, an npm package (`npm install -g agengo`, `npx agengo`), a shell installer, and the `agengo` crate on crates.io. Releases are built by [cargo-dist](https://github.com/axodotdev/cargo-dist) when a `v*` tag is pushed.
- MIT license.
- **Per-attempt token usage and cost.** For Claude Code, agengo reads `usage`, `total_cost_usd` and `modelUsage`. Custom adapters can report a provider-neutral `usage` object, following [specs/usage.schema.json](specs/usage.schema.json). `status --json` shows each attempt's usage; `metrics` totals it per role, per task and per run. The new `attempt_usage` table is added to existing databases without a migration. Recording costs about 1 ms per attempt.
- `agengo clean <run>`.
- Brand assets in [assets/](assets/): logo (light and dark), favicon, workflow diagrams, social preview image and a demo screenshot from a real run.
- System tests for commit handoff, review findings across rounds, choice B (plan amendment), incident requests, `clean`, `metrics`, token usage, both duplicate gate modes, and one real Claude Code run when `AGENGO_CLAUDE_E2E=1` is set.
- Typed `Settings` for run configuration, and typed errors `DependencyMissing`, `VerifyFailed` and `DuplicatesFound` instead of matching error text.
- Full documentation: user guide, glossary, adapter protocol, storage and security limits. GitHub Actions CI on Linux and macOS.

### Upgrading from 0.2.x
- Existing runs can still be resumed. Worktrees of old runs under `.git/agent-flow/worktrees` are removed when the run is delivered, or by `agengo clean <run>`.
- Plans that relied on the duplicate gate blocking by default must now set `quality.python_duplicates: block`.
- Scripts that parsed the Vietnamese CLI output must switch to the English labels, or better, to `status --json` and `inbox --json`.

## 0.2.0
- First reviewed version.
