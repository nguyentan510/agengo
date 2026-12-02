# AGENTS.md

Instructions for coding agents working on agengo itself. (The `AGENTS.md` section that `agengo init` writes into other repositories is a different thing; its text lives in `src/init.rs`.)

## What this is

agengo is a Rust CLI that builds, verifies, reviews and integrates a plan's tasks in Git worktrees, using coding agents. It does not write code itself. Map of the source: [docs/architecture.md](docs/architecture.md). Terms: [docs/glossary.md](docs/glossary.md).

## Commands

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked          # unit tests + system tests with a simulated agent; no API credits
```

Run all three before you push; CI runs the same on Linux and Windows. Do not set `AGENGO_CLAUDE_E2E=1` unless asked: it makes a real, billed Claude Code run.

## Rules that do not bend

The eight invariants D1–D8 are in [CONTRIBUTING.md](CONTRIBUTING.md#the-invariants). In short: agengo never touches the user's branches, "done" means checked, nobody reviews their own work, scope is enforced, people decide, one record per decision, runs can be resumed, any agent speaks one protocol. A change that weakens one is not an improvement. If you think one must change, say so in a pull request that changes that page and nothing else.

## Working here

- Branch from `main` and open a pull request. Only squash merges are allowed and `ci-ok` must pass. Never push to `main`.
- Prompts in `specs/prompts/`, the skill in `specs/skill/SKILL.md` and the schemas in `specs/` are compiled into the binary. Changing one changes agent behaviour, so test it like code.
- Add a line under `Unreleased` in [CHANGELOG.md](CHANGELOG.md) for anything a user can notice.
- Documentation rules (English first, one fact in one place, which page holds what) are in [CONTRIBUTING.md](CONTRIBUTING.md#documentation-rules). Update the [reference](docs/reference.md) when you change a CLI option.
- `.agengo/plans/` holds plans for agengo's own backlog. Run them with agengo; do not hand-implement a plan's tasks.
