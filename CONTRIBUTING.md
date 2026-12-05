# Contributing to agengo

agengo is a Rust CLI. This page covers how to build and test it, how a change goes in, and how to judge whether a change belongs. Read [AGENTS.md](AGENTS.md) if you are a coding agent, and [docs/architecture.md](docs/architecture.md) for what each module does.

## Build and test

```bash
cargo build --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked                                       # unit tests + system tests with a simulated agent
AGENGO_CLAUDE_E2E=1 cargo test --locked --test system     # plus one real Claude Code run (uses API credits)
```

Requirements: Rust 1.90 or newer (`rust-version` in `Cargo.toml`), Git 2.31+, and a C compiler (SQLite and tree-sitter are built from source).

`tests/support/mod.rs` builds temporary Git repositories and a simulated adapter; scenarios are selected with `AGENGO_SYSTEM_TEST_SCENARIO`. System tests run in parallel, one thread per CPU; set `AGENGO_TEST_THREADS=1` to run them one at a time.

`scripts/code-shape.py` lists the longest and most deeply nested functions in `src/` (`--max-lines N` and `--max-depth N` show only those over a limit). Aim for functions under about 60 lines and three levels of nesting; the script is a rough guide, not a check.

## How a change goes in

- Branch from `main` and open a pull request. `main` is protected: changes arrive through a pull request and only squash merges are allowed.
- The required check is `ci-ok`. It collects the jobs (formatting, clippy, tests, MSRV, dependency audit, and a Linux job that starts bubblewrap for real). Linux is the reference environment and runs on every pull request. macOS and Windows run on pushes to `main`, weekly, on demand, and on a pull request that touches code that differs per operating system (processes, executable lookup, the Git guard, the sandbox, drivers, tests, `Cargo.*` or this workflow). See [Platforms](docs/platforms.md).
- The pull request template asks what changed, how it was checked and whether an agengo run produced it. Add the `agengo:auto-merge` label only for changes that are safe to merge as soon as `ci-ok` passes (docs, plans, patch updates), never for `src/`, `.github/`, `deny.toml` or `dist-workspace.toml`.
- Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md) for anything a user can notice.

## Releasing

1. In a pull request, set `version` in `Cargo.toml` and rename `Unreleased` in [CHANGELOG.md](CHANGELOG.md) to `## X.Y.Z - date`. Merge it.
2. Run `scripts/release.sh X.Y.Z` (add `--dry-run` to only run the checks). It refuses unless `origin/main` has that version and changelog heading, the tag does not exist yet, and `ci-ok` passed on that exact commit. After you confirm, it pushes the tag `vX.Y.Z`, which starts `release.yml` (cargo-dist builds and publishes the GitHub Release; the crate goes to crates.io).

The tag is pushed from your machine on purpose: a tag pushed by a workflow with the default token does not start other workflows. Do not edit `.github/workflows/release.yml` by hand; cargo-dist generates it.

## Documentation rules

- English is the source language. Change the English page first, then its Vietnamese translation (README, user guide, reference).
- One fact lives in one place. Define a command, option or field in the [reference](docs/reference.md) and link to it elsewhere. Terms are defined in the [glossary](docs/glossary.md).
- Each page is one kind: the [user guide](docs/guide.md) shows how to do things, the [reference](docs/reference.md) states exact behaviour, [docs/design/](docs/design/) records why a design was chosen. Do not mix them.
- When you change a CLI option, update the reference and, if users meet it in a task, the guide. The skill in `specs/skill/SKILL.md` is compiled into the binary and installed by `agengo init`: it is a template for other repositories, not documentation of this one.
- Finished design records go to `docs/design/archive/`.
- `cargo test --locked --test docs` checks that every CLI option appears in the reference and that every relative link and heading anchor resolves. CI runs it on any pull request that touches Markdown, `docs/` or the CLI.

## The invariants

These rules define agengo. A change that weakens one of them is not an improvement to agengo; it is a different tool. Proposals refer to them by number.

| # | Invariant | What it means in practice |
|---|---|---|
| **D1** | **Your branches are never touched.** | Work lands only on `agengo/<run-id>`. agengo never merges into `main` and never pushes. Merging is your decision. |
| **D2** | **Done means checked.** | A task passes only when its `verify` commands pass in a clean worktree; a run is delivered only when `final_verify` passes on the final branch. |
| **D3** | **Nobody reviews their own work.** | A separate Reviewer, in a fresh read-only session of its own, checks the exact commit SHA against the acceptance criteria. Independence comes from that separate session and the exact SHA, not from a different model: the Reviewer may use the same model family and the same agent as the Builder. Review can be made lighter (fewer rounds, no whole-branch review); it cannot be switched off. |
| **D4** | **Scope is enforced, not requested.** | A task may change only the paths in its `owns`. Changes outside it are rejected. Tasks whose scopes overlap never run at the same time. |
| **D5** | **People decide, agents propose.** | Answers to spec questions, spec approval, plan approval and `Y-xx` requests come from a person. Agents, including the one driving agengo, never answer them on the user's behalf, unless the person has delegated a named class of them in writing in the repository. Delegation is off by default, is enforced and limited by agengo (not by a prompt), and every decision taken under it is recorded where the person can review it. Four things can never be delegated: the intent (what "done" looks like in the person's words), accepting a criterion that is not met (a waiver), the checks only a person can make, and merging into a branch of the person's. |
| **D6** | **One record per decision.** | What the user gets is decided in the spec, which `--approve` locks with a digest; any edit clears the approval. Technical choices go into the plan or `--context`. Run history lives in the state database. |
| **D7** | **Every run can be resumed and audited.** | State is transactional; `resume` continues where a run stopped; each attempt keeps its request, result, timing and usage. |
| **D8** | **Any agent, one protocol.** | agengo does not choose, route or price models. The user may declare a tier (`think` or `build`, with a model name and an effort) in `.agengo/config.yaml`; agengo only forwards it to the agent as that agent's own flags, never interprets a model name, and has no defaults of its own. It reads what the agent reports (`usage.model`, `cost_usd`) and records it. Which agent runs is chosen by the user (flag, environment, configuration), never guessed. |

## Judging a proposed change

Every proposal to change agengo answers four questions:

1. **Which invariants does it touch?** If it weakens one of D1–D8, it is rejected, unless this page is changed first, on purpose and in its own pull request.
2. **Does it remove a step without hiding a decision?** Fewer commands are welcome; a decision taken silently is not (D5).
3. **Does it show facts rather than guesses?** Output reports what agengo knows, such as the model an agent reported, not what it assumes.
4. **Is it documented?** English first (README, [guide](docs/guide.md), [reference](docs/reference.md), [glossary](docs/glossary.md), the skill in `specs/skill/SKILL.md`), then the Vietnamese translation.

### Decisions so far

| Proposal | Decision | Reason |
|---|---|---|
| Keep agengo's files in `.agengo/` (`principles.md`, `spec.yaml`, `plans/`) | Adopted | A clean repository root, and one plan file per run |
| Name runs `<phase>-<scope>` and plan files after the run ID | Adopted as a convention | Plan, branch and reports share one name; agengo does not force a pattern |
| Split code by feature so `owns` scopes stay disjoint | Adopted as guidance | Overlapping scopes are already serialized (D4); disjoint scopes buy parallelism |
| Let `agengo plan --resolve` write answers into the spec directly | Rejected as proposed; solved differently | It would change a locked spec without a new approval (D5, D6). Instead `spec --decision` lists what the revision changed with an approval code, `plan --spec --approve-spec CODE` approves exactly that version and drafts again, and the planner revises its earlier draft (`previous_draft`): two commands instead of three, and the approval is tied to what the person saw |
| Print the agent and model at the start of a command | Adopted | `spec`, `plan` and `run` print the agent, how it logs in and their limits before any agent starts; the model is printed once the agent reports it, because agengo does not choose it (D8) |
| Declare model tiers and effort in configuration (`think` for plan, specify, review and verify; `build` for build) | Adopted | The user names the model and effort; agengo forwards them as each agent's own flags and records what the agent reports. It never ships a model list, a default or a price (D8) |
| A `--fast` preset that skips the review agent | Rejected | It delivers unreviewed work (D3). A lighter review (`--review-limit`, no whole-branch review, `spec --depth quick`) is allowed |
| A live `--watch` view of progress and cost | Adopted | `status ID --watch` reads data agengo already records; no invariant is affected |
| Let the person delegate a class of decisions (answers to spec questions, spec and plan approval, `Y-xx` requests) to the agent that drives agengo | Adopted as a change to D5 | The person asked for fewer interruptions without losing control. Delegation is opt-in and limited by a frame the person signs once; the engine refuses what the frame does not allow, so the limit does not depend on what the agent is told. The four things that only the person can decide stay with the person |
| Fold the "agengo DNA" page into the README (Principles), the user guide (Conventions) and this page (invariants, judging a change) | Adopted | One fewer page and one fewer name; the rules and their numbers D1–D8 are unchanged |
