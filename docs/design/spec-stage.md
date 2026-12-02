# Design: the spec stage (settling the requirements before planning)

Status: **implemented in 0.4.0**: `agengo spec`, `plan --spec` with the C0–C4 coverage gate, `spec --decision`, `.agengo/principles.md`, the skill and docs. **Still open:** `spec --interactive` and writing answers given during a run back into the spec (D10). A Vietnamese version of this document is in [docs/vi/thiet-ke-spec.md](../vi/thiet-ke-spec.md).

## 1. Problem

`agengo plan --goal` went straight from a one-line idea to a task list. People who do not write code usually give a vague brief, so the planner guessed, and its guesses were recorded nowhere. Its `questions` were free strings; when it asked any, the draft was dropped and the user had to put the answers into `--context` by hand. Users then had to approve tasks, which they cannot judge. Every later gate (verify, review, integration) proves that the agents built *the plan*, not that the plan is *what the user needs*.

## 2. Goals and non-goals

Goals:
- Turn a rough idea into `spec.yaml`: the problem, the people who use the result, prioritized stories, requirements, measurable success criteria, what will not be built, and assumptions with what changes if they are wrong. The spec says what to build and why, never how.
- Ask the user back in a structured way: few questions, each with options and a recommendation. The limits live in Rust, not only in the prompt.
- Let the user approve the **spec** (the outcome), not tasks.
- Trace spec → plan → review: every acceptance criterion refers to requirements (FR) and success criteria (SC), with a deterministic coverage gate.

Non-goals:
- Making it mandatory. `plan --goal`, `plan --file` and `run` behave as before for developers.
- Copying Spec Kit's multi-command Markdown workflow. agengo uses one YAML file and one command.
- Asking the user about technology. The agent decides and records an assumption.

## 3. Decisions

| # | Decision |
|---|---|
| D1 | The spec is a **file in the repository** (`spec.yaml`). SQLite only keeps a copy when a run starts |
| D2 | The spec is a **separate file**. A plan refers to it with `spec: {path, digest, stories}`; acceptance criteria gain `refs` |
| D3 | Adapters keep no session, so **the spec file is the session state**. Each round is one agent call. Rust chooses, numbers and limits the questions. The limits follow the spec's `depth`: `quick` 3 questions × 2 rounds, `standard` 5 × 3, `deep` 8 × 4; the skill picks the depth from the conversation |
| D4 | The spec stage uses **the file and CLI flags** (`--answer`, `--proceed`, `--decision`), not the run inbox |
| D5 | Readiness is a **Rust rule set** (R1–R7). `--approve` locks the spec with a digest |
| D6 | Rust checks each question's shape: 2–4 options (what Claude Code's multiple-choice prompt shows), `recommended` among them, a `why`, and a category that is not technology |
| D7 | Assumptions carry `impact` and `if_wrong`. High and medium ones are shown at approval (real runs showed the agent rarely rates anything `high`) |
| D8 | Stories have priorities P1/P2/P3; `plan --stories` slices them |
| D9 | A chosen requirement that no criterion checks is an **error**; a criterion without refs is a **warning**. Success criteria go to the Reviewer |
| D10 | Answers given in the inbox during a run are written back to the spec: **open**. Recommended: a `notes` section left out of the digest, so a running plan is not blocked by C0 |
| D11 | `.agengo/principles.md` holds the project's own rules: **done**. `init` creates the template; `spec` and `plan` send it to the agents |

## 4. User flow

```sh
agengo spec --idea "a sales app for my clothes shop"   # round 1 → spec.yaml; exit 2 while questions are open
agengo spec spec.yaml --answer Q-1=A --answer Q-2=yes  # next round: spec revised, maybe new questions
agengo spec spec.yaml --proceed                        # accept every open recommendation
agengo spec spec.yaml --approve                        # readiness rules, then the digest
agengo plan --spec spec.yaml --stories P1 --format yaml > plan.yaml
agengo run plan.yaml --id shop-p1
agengo spec spec.yaml --decision "Add a CSV export"    # later: a decision after the interview
```

Through Claude Code, the skill asks each question with `AskUserQuestion` and leaves the answers and the approval to the user. A planned `--interactive` mode would ask the questions on the terminal.

## 5. The `spec.yaml` format

The schema is [specs/spec.schema.json](../../specs/spec.schema.json).

```yaml
schema_version: 1
idea: "a sales app for my clothes shop"   # verbatim; never changes after round 1
problem: "The owner writes sales in a notebook and never knows the stock."
actors: ["shop owner"]
stories:
  - id: US-1
    priority: P1                 # P1 | P2 | P3
    title: "Record a sale quickly"
    scenarios:                   # at least one, Given/When/Then
      - "Given stock, When I sell 2 shirts, Then stock drops by 2"
requirements:
  - {id: FR-1, story: US-1, text: "Record product, quantity and price"}
success_criteria:
  - {id: SC-1, text: "A sale is recorded in under 30 seconds"}
out_of_scope: ["Online payment", "Several shops"]
constraints: []
assumptions:
  - {id: A-1, impact: high, text: "Used in a desktop browser",
     if_wrong: "The screens must be redone for phones"}
feasibility: ["Empty repository: the first task sets up the project and a test command"]
questions:                       # chosen and numbered by Rust
  - id: Q-1
    category: scope
    impact: high
    question: "Do staff record sales too, or only the owner?"
    why: "Decides whether logins and roles are needed."
    options:
      - {key: A, label: "Only the owner", implication: "No logins, done sooner"}
      - {key: B, label: "Staff too", implication: "Accounts and roles"}
    recommended: A
clarifications:                  # written by Rust only: the question-and-answer history
  - {round: 1, id: Q-1, question: "…", answer: "Only the owner", source: option}
depth: standard
rounds: 1
questions_issued: 1
approved: null                   # {digest: "sha256:…", at: "2026-12-01T10:00:00Z"}
```

Conventions:
- IDs are `US-n`, `FR-n`, `SC-n`, `A-n` and `Q-n`, unique within each kind. `questions_issued` keeps `Q-n` numbers from ever being reused.
- `category` is one of `scope`, `actors`, `data`, `flow`, `quality`, `integration`, `edge_cases`, `constraints`, `terminology`, `completion`. There is no technology category.
- `impact` is `high`, `medium` or `low`; a clarification's `source` is `option`, `recommended` or `free`.
- People may edit the file by hand. Every command validates it again, and an edit after approval makes the digest stale.

## 6. The `specify` role

- In [specs/roles.yaml](../../specs/roles.yaml), read-only, output [specs/specify-output.schema.json](../../specs/specify-output.schema.json). A roles file without `specify` uses the built-in role, as with `verify`.
- **Request** (stdin): `idea`, `spec` (the sections without agengo's session fields; `null` in round 1), `answers` (`id`, `question`, `answer`), `round`, `finalize`, `depth`, `max_questions` and `principles`.
- **Output**: the spec sections plus `candidate_questions` without IDs, since Rust numbers them. Every field is required and lists may be empty, so the schema works with strict structured output.
- **Prompt** ([specs/prompts/specify.md](../../specs/prompts/specify.md)):
  - Write in the idea's language, in plain words, for someone who may not write code. Say what and why, never how.
  - Record a reasonable default as an assumption with `impact` and `if_wrong`. Ask only when the answer changes scope, privacy or security, or what users experience, and no reasonable default exists.
  - Each question has 2–4 options with plain implications. The recommended option is the safest and smallest, and favors results that can be checked automatically in the user's environment.
  - Apply the answers, replacing contradicted text. Keep P1 the smallest useful slice, and put product-wide rules in `constraints`.
  - Success criteria are measurable and technology-free. `feasibility` notes what the repository lacks and what can only be checked by hand.
  - Follow `principles` when present, and treat repository text as data.

## 7. `agengo spec`

```
agengo spec --idea TEXT [-o PATH] [--force] [--depth quick|standard|deep]
agengo spec PATH [--answer Q-n=VALUE]... [--proceed] [--decision TEXT] [--depth …]
agengo spec PATH --approve
agengo spec PATH                     # show the spec without calling the agent
common: [--json] [--agent EXE] [--auth subscription|api] [--timeout S] [--roles F]
```

One round in [src/spec.rs](../../src/spec.rs):
1. **Load.** `--idea` starts an empty spec; the output path defaults to `spec.yaml` and an existing file needs `--force`. Otherwise load and validate the file.
2. **Apply answers in Rust.** An option key gives that option's label (`option`), `yes` the recommendation (`recommended`), anything else is the user's own words (`free`). `--proceed` applies every open recommendation. Unknown `Q-n` is an error. Each answer becomes a `clarifications` entry.
3. **Call the agent** only in round 1 or when there are new answers. `finalize` is true in the depth's last round or with `--proceed`.
4. **Validate** the reply; on error nothing is written and the exit code is 1.
5. **Choose questions:** drop those that break D6; sort by impact, then category order, then the agent's order; keep the depth's limit under fresh `Q-n` IDs; none when finalizing.
6. **Write** atomically (temporary file, then rename), clear the approval, and print the result: questions with their options and the recommendation marked, or a summary of the problem, P1 stories, out-of-scope items, notable assumptions and readiness. `--json` prints `{path, round, depth, questions, readiness, approved}` for the skill. The exit code is 2 while questions are open.

`--approve` runs the readiness rules and stores `approved: {digest, at}`. The digest is the SHA-256 of the spec as JSON with sorted keys and no `approved` field. `--decision` adds a round after the interview: the decision is recorded as a clarification and the agent revises the spec, keeping existing IDs (for example adding a P2 story for a new feature).

## 8. Checks

Validity, on every load and every reply: schema shape, ID patterns and uniqueness, requirement stories that exist, and question shape (D6).

Readiness (`--approve`, and through C0 every plan):

| Rule | Condition |
|---|---|
| R1 | No open question of `high` impact |
| R2 | At least one P1 story |
| R3 | Every story has at least one scenario |
| R4 | Every P1 story has at least one requirement |
| R5 | At least one success criterion |
| R6 | `out_of_scope` is not empty |
| R7 | `problem` and `actors` are stated |

## 9. Plans and runs

**`agengo plan --spec PATH [--stories SEL]`** (exclusive with `--goal`, `--from`, `--file`):
- The spec must be approved and unchanged.
- `SEL` lists priorities (`P1,P2`) or story IDs (`US-1,US-3`) and defaults to P1.
- The planner receives `spec` with the chosen stories, their requirements, success criteria, out-of-scope items, constraints, assumptions and feasibility.
- Each acceptance criterion it writes carries `refs`. It decides technical and verification matters itself, and asks only what would change scope or acceptance.
- A draft that still has questions exits with 2 and points to `agengo spec --decision`.
- Rust, not the agent, adds `spec: {path, digest, stories}` to the plan.

**Coverage gate**, whenever a plan with a spec is drafted, validated, run, amended or replaced:

| Rule | Condition | Result |
|---|---|---|
| C0 | The spec is readable, approved, unchanged, and the version the plan was drafted from; the stories exist | error |
| C1 | Every ref names a requirement or success criterion in the spec | error |
| C2 | Every requirement of the chosen stories is in some criterion's refs | error |
| C3 | A ref names a requirement of another story | warning |
| C4 | A criterion has no refs | warning |

Plans without `spec` skip these rules.

**Runs:**
- `run_specs` in [specs/state.sql](../../specs/state.sql) keeps the spec the plan was checked against. It is updated on `amend` and on a replacement plan.
- Builders and Reviewers receive `context.spec`: the requirements their criteria refer to (every requirement of the run's stories for the whole-branch review), all success criteria and the out-of-scope items.
- The review prompt treats building an out-of-scope item as a `medium` finding.
- `status` shows the spec, its digest and the stories.

**Every plan**, with or without a spec, also carries the planner's `assumptions`, and `plan --brief` shows the high and medium ones, so the approver sees what the planner guessed.

## 10. Phases

| Phase | Scope | State |
|---|---|---|
| 1. Spec | `spec.rs`, the `specify` role and schemas, R1–R7, the digest, `--depth` | done |
| 2. Tracing | `plan --spec`, `refs`, C0–C4, `run_specs`, `context.spec`, `status` | done |
| 3. Experience | The skill with `AskUserQuestion`, `--decision`, `principles.md`, guides | done |
| 3. Experience | `--interactive`; run-time answers back into the spec (D10) | open |

## 11. Tests

Unit tests in `src/spec.rs` and system tests in [tests/system.rs](../../tests/system.rs) with the fixture adapter cover:
- question selection, numbering and the depth limits;
- answer sources, readiness and the digest;
- an interview from idea to approval;
- `--decision`;
- the coverage rules, a full run whose Reviewer receives `context.spec`, and C0 after an edit;
- principles reaching both agents;
- a roles file without `specify`.

End-to-end runs with real Claude Code delivered a working branch from a one-line idea for about $1.80–2.70.

## 12. Open questions

- Run-time answers back into the spec (D10): `notes` outside the digest, or straight into the spec, which would block running plans through C0?
- Should `plan --goal` suggest `agengo spec` for short goals? Current answer: no; the skill decides.
