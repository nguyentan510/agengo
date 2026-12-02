# The agengo DNA

This page is the shared foundation for everyone who uses, extends or reasons about agengo: people, and the coding agents that work in a repository with agengo installed. It says what agengo promises, which rules never bend, how a repository is laid out, how things are named, and how to judge a proposed change. [Tiếng Việt](vi/adn.md).

## In one sentence

**agengo turns a coding agent's "done" into evidence:** every task is built in its own worktree, checked by your commands, reviewed by a second agent, and merged into a branch you inspect, before anything reaches `main`.

agengo does not write code. It is the controller around the agents that do.

## What you get

| You want | agengo gives you |
|---|---|
| To trust "done" | A task is done only when your checks pass and an independent reviewer approves the exact commit |
| To keep control of your code | Agents change only the files a task owns, on branches agengo creates; `main` is never touched |
| To decide what matters | Every product question and every blocked task comes to you as a request with a recommendation and the command that answers it |
| To lose nothing | Run state is durable; any run can be resumed after a crash or Ctrl+C |
| To know what it cost | Every attempt records its duration, tokens, cost and model |
| To choose your agent | Claude Code works out of the box; any agent can plug in through a JSON protocol |

## The invariants

These rules define agengo. A change that weakens one of them is not an improvement to agengo; it is a different tool. Proposals refer to them by number.

| # | Invariant | What it means in practice |
|---|---|---|
| **D1** | **Your branches are never touched.** | Work lands only on `af/<run-id>`. agengo never merges into `main` and never pushes. Merging is your decision. |
| **D2** | **Done means checked.** | A task passes only when its `verify` commands pass in a clean worktree; a run is delivered only when `final_verify` passes on the final branch. |
| **D3** | **Nobody reviews their own work.** | A separate Reviewer checks the exact commit SHA against the acceptance criteria. Review can be made lighter (fewer rounds, no whole-branch review); it cannot be switched off. |
| **D4** | **Scope is enforced, not requested.** | A task may change only the paths in its `owns`. Changes outside it are rejected. Tasks whose scopes overlap never run at the same time. |
| **D5** | **People decide, agents propose.** | Answers to spec questions, spec approval, plan approval and `Y-xx` requests come from a person. Agents, including the one driving agengo, never answer them on the user's behalf. |
| **D6** | **One record per decision.** | What the user gets is decided in the spec, which `--approve` locks with a digest; any edit clears the approval. Technical choices go into the plan or `--context`. Run history lives in the state database. |
| **D7** | **Every run can be resumed and audited.** | State is transactional; `resume` continues where a run stopped; each attempt keeps its request, result, timing and usage. |
| **D8** | **Any agent, one protocol.** | agengo does not choose, route or price models. It reads what the agent reports (`usage.model`, `cost_usd`) and records it. |

## What agengo is not

- **Not a sandbox.** It checks scope, SHAs and Git state after every attempt, but agents can still run commands. Use a container or VM for untrusted code. See [security limits](guide.md#security-limits).
- **Not a code generator.** The agents write code; agengo decides when work is accepted.
- **Not CI.** It runs your checks before a person sees the work; your CI still runs after you merge.
- **Not a model router.** Pick the model in your agent or adapter; agengo reports which one was used.
- **Not a shortcut past review.** There is no mode that delivers unreviewed work (D3).

## The workflow

```
idea ──spec──▶ .agengo/spec.yaml ──plan──▶ .agengo/plans/<run-id>.yaml ──run──▶ af/<run-id> ──you──▶ main
        ▲ questions                 ▲ questions                  ▲ Y-xx requests
        └─────────────── answered by a person (D5) ──────────────┘
```

1. **Spec** (optional, for a rough idea): `agengo spec --idea "..."` asks only questions that change the result, then you approve it.
2. **Plan**: small tasks, each with `owns`, `acceptance` and `verify`, plus `final_verify`. Validate with `agengo plan --file … --brief`.
3. **Run**: Builder → checks → Reviewer → integration, task by task, in parallel where scopes allow.
4. **Deliver**: you inspect `af/<run-id>` and merge it yourself.

## Repository layout

```
<repo>/
├── .agengo/                       # commit this folder: it records what was decided and planned
│   ├── principles.md              # your stack, commands, conventions, and what agents must never do
│   ├── spec.yaml                  # the approved spec (default output of `agengo spec --idea`)
│   └── plans/
│       ├── p1-admin.yaml          # one plan per run, named after its run ID
│       └── p2-voucher.yaml
├── .claude/skills/agengo/SKILL.md # installed by `agengo init` (Claude Code)
├── .agents/skills/agengo/SKILL.md # installed by `agengo init` (Codex and others)
├── AGENTS.md                      # gets a short agengo section
└── … your code
```

Outside the working tree:

- `.git/agent-flow/state.sqlite3`: run state, including a copy of every approved plan revision and spec. Not committed.
- `~/.cache/agengo/worktrees` (`%LOCALAPPDATA%\agengo\worktrees` on Windows, or `AGENGO_WORKTREES`): temporary worktrees, removed after delivery or by `agengo clean`.

A plan file is only the input to a run. Once a run starts, the state database keeps its own copy, so editing or overwriting the file never changes a run in progress; use `agengo amend` for that.

One spec per repository is the default. For a second, independent product line, pass `-o .agengo/specs/<name>.yaml`.

## Naming

| Thing | Convention | Example |
|---|---|---|
| Run ID | `<phase>-<scope>`, lowercase, short | `p1-admin`, `p2-voucher`, `fix-login` |
| Plan file | `.agengo/plans/<run-id>.yaml` | `.agengo/plans/p1-admin.yaml` |
| Branch | `af/<run-id>`, created by agengo | `af/p1-admin` |
| Task ID | short kebab-case noun or verb phrase, unique in the plan | `admin-login`, `voucher-api` |

Without `--id`, `agengo run` names the run after a plan file kept in `.agengo/plans/`, so the plan, the branch and `status`/`inbox`/`metrics` all use the same name. A plan elsewhere (such as a reused `plan.yaml`), or a file name that is not a valid run ID, gets a generated one. If a run with that name exists, agengo stops and suggests `resume` or `--id`.

IDs that agengo assigns are never renamed or reused: `US-n` (story), `FR-n` (requirement), `SC-n` (success criterion), `Q-n` (question), `AC-n` (acceptance criterion), `F-nn` (review finding), `Y-xx` (request for a person).

## Shaping tasks

- **One task, one reviewable change.** If a reviewer could not judge it in one sitting, split it.
- **Disjoint `owns` means parallel work.** Tasks that share a file run one after another, however many `--jobs` you allow. Code split by feature (`routers/admin.py`, `schemas/admin.py`, `tests/test_admin.py`) parallelizes; one large `main.py` that every task edits does not.
- **Shared registration goes last.** When features must be wired into a shared file (a router index, `main.py`), give that wiring its own small task that `depends` on the feature tasks.
- **Checks are real commands.** `verify` uses the project's own test commands, listed in `.agengo/principles.md`, and runs in minutes.

## Where a decision goes

| The question is about… | Record it with | Why |
|---|---|---|
| What the user gets (scope, behavior, priorities) | `agengo spec .agengo/spec.yaml --decision "…"`, review the changes it lists, then `agengo plan --spec .agengo/spec.yaml --approve-spec <code>` | The spec is the single record of product decisions (D6) |
| How to build or check it, changing nothing the user gets | `agengo plan … --context "…"` | Not the user's question; say what was decided |
| A task blocked during a run | `agengo respond`, `agengo resolve` or `agengo amend` | Recorded against the run (D7) |

## Words that are easy to mix up

| Term | Means | Not to be confused with |
|---|---|---|
| **checks** / `verify` commands | A task's own argv commands (`tasks[].verify`), run before review and again at integration | The **finding verifier** |
| **finding verifier** (`verify` role, `quality.verify_findings`) | An optional agent that tries to refute blocking review findings | Running tests |
| **spec** | What to build and why, in the user's words; approved and locked | **plan**: how the work is split into tasks |
| `.agengo/principles.md` | Your project's rules, sent to the spec and plan agents | This page: agengo's own rules |

The full list of terms is in the [glossary](glossary.md).

## Judging a proposed change

Every proposal to change agengo answers four questions:

1. **Which invariants does it touch?** If it weakens one of D1–D8, it is rejected, unless this page is changed first, on purpose and in its own pull request.
2. **Does it remove a step without hiding a decision?** Fewer commands are welcome; a decision taken silently is not (D5).
3. **Does it show facts rather than guesses?** Output reports what agengo knows, such as the model an agent reported, not what it assumes.
4. **Is it documented?** English first (README, [guide](guide.md), [glossary](glossary.md), the skill in `specs/skill/SKILL.md`), then the Vietnamese translation.

### Decisions so far

| Proposal | Decision | Reason |
|---|---|---|
| Keep agengo's files in `.agengo/` (`principles.md`, `spec.yaml`, `plans/`) | Adopted | A clean repository root, and one plan file per run |
| Name runs `<phase>-<scope>` and plan files after the run ID | Adopted as a convention | Plan, branch and reports share one name; agengo does not force a pattern |
| Split code by feature so `owns` scopes stay disjoint | Adopted as guidance | Overlapping scopes are already serialized (D4); disjoint scopes buy parallelism |
| Let `agengo plan --resolve` write answers into the spec directly | Rejected as proposed; solved differently | It would change a locked spec without a new approval (D5, D6). Instead `spec --decision` lists what the revision changed with an approval code, `plan --spec --approve-spec CODE` approves exactly that version and drafts again, and the planner revises its earlier draft (`previous_draft`): two commands instead of three, and the approval is tied to what the person saw |
| Print the agent and model at the start of a command | Adopted | `spec`, `plan` and `run` print the agent, how it logs in and their limits before any agent starts; the model is printed once the agent reports it, because agengo does not choose it (D8) |
| A `--fast` preset that skips the review agent | Rejected | It delivers unreviewed work (D3). A lighter review (`--review-limit`, no whole-branch review, `spec --depth quick`) is allowed |
| A live `--watch` view of progress and cost | Adopted | `status ID --watch` reads data agengo already records; no invariant is affected |
