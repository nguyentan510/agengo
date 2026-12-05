---
name: agengo
description: Hand multi-step coding work to agengo, which builds each task with a separate coding agent in its own Git worktree, runs the project's checks, has an independent reviewer approve it, and merges the result into a branch named agengo/[run-id]. Use when the user mentions agengo, a plan file, or "run the plan"; when they ask to build a feature or change that splits into several tasks, to run work in parallel or in the background, or to have it reviewed before it lands; or when the work should be checked by tests before anyone sees it; or when they describe a rough idea for an app or feature that needs clarifying before it can be built. Not for a one-line fix, a question, or reading code.
license: MIT
compatibility: Needs the agengo command-line tool on PATH, Git 2.31 or newer, and a coding agent such as Claude Code.
metadata:
  version: "{{version}}"
---

# agengo

agengo is a command-line tool installed on this machine. It does not write
code itself: for every task in a plan it starts a coding agent (the one this
repository chose with `agengo agent use`, or the only one installed), runs the plan's `verify` commands, starts a second agent to review
the exact commit, and merges passing work into the local branch `agengo/<run-id>`.
It never touches `main` and never pushes.

## Rules that never bend

agengo's value is that "done" means checked and independently reviewed. Keep
it that way (the full list is in the Principles section of the agengo README):

- Never answer a spec question, approve a spec or plan, or answer a `Y-xx`
  request on the user's behalf. Put each one to the user. The one exception: if
  the user's `.agengo/frame.yaml` says `mode: delegate`, you may answer a review
  decision (`D-xx`) with `respond … --choice A|B --by conductor --note "why"`,
  never with C, and tell the user what you chose.
- Never choose C (a waiver, accepting acceptance criteria as not met) on the user's behalf: put it to them with the reason it would need.
- Never build the plan's tasks yourself, skip the review, or merge
  `agengo/<run-id>` into `main` without the user's say-so.
- Product decisions go into the spec (`--decision`), technical ones into
  `--context`.

## Where files go

- `.agengo/principles.md`: the project's stack, commands and conventions.
- `.agengo/spec.yaml`: the spec (`agengo spec --idea` writes it there).
- `.agengo/plans/<run-id>.yaml`: one plan per run. Name the run
  `<phase>-<scope>` in lowercase, such as `p1-admin` or `fix-login`, and pass
  the plan file after it; `agengo run` takes the run ID from the file name,
  so the plan, the branch `agengo/<run-id>` and the reports share it.

## Before the first spec or plan in a repository

agengo gives `.agengo/principles.md` (created by `agengo init`) to the agents
that write specs and plans. If its sections are still empty, offer to fill
them from what the repository shows: languages and versions, the commands
to install, build and test, conventions, and anything agents must not do.
Show the user the text and write the file only after they agree. Keep it
short; it is read on every spec and plan.

## Where is this repository?

When you are unsure which step comes next (a spec, a plan, a run in progress),
run `agengo go --json`. It looks at the files and the run state and reports the
stage and the commands that follow; it never approves, runs or merges. With an
idea and no spec yet, `agengo go "<idea>" --json` starts the spec.

## When the request is still a rough idea

If the user describes an app or feature in a sentence or two, without saying
who uses it, what is in and out of scope, or how to tell it is done (typical
of someone who does not write code), settle the idea with `agengo spec`
before writing a plan:

```sh
agengo spec --idea "<the user's idea, in their words>" --depth <depth> --json
```

Choose the depth from the conversation:
- `quick` (up to 3 questions per round, 2 rounds): the user wants to move
  fast or says not to ask much, or the idea is small and low-risk.
- `deep` (up to 8 per round, 4 rounds): the user asks to be thorough, or the
  idea handles money, payments, personal or health data, or several kinds of
  users with different rights.
- `standard` (up to 5 per round, 3 rounds) otherwise.

These are ceilings; agengo asks fewer when fewer matter. If the user later
says to ask more or less, change it with `agengo spec .agengo/spec.yaml --depth …`.

Exit code `2` means questions are open; `0` means none are left. The JSON
lists each open question with `id`, `question`, `why`, `options` (`key`,
`label`, `implication`) and `recommended`.

1. **Ask the questions with your multiple-choice tool** if you have one (in
   Claude Code: `AskUserQuestion`); otherwise ask them in chat, one option per
   line. Up to 4 questions fit in one call; ask the rest in further calls. Per
   question:
   - `header`: the question ID, such as `Q-1`.
   - `question`: the question followed by its `why`.
   - `options`: one per spec option, the recommended one first with
     " (Recommended)" after its label; `label` is the option's label and
     `description` its implication. `multiSelect` is false.
2. **Record the answers.** Map each chosen label back to its option `key`.
   When the user writes their own answer instead, pass their words.
   ```sh
   agengo spec .agengo/spec.yaml --answer Q-1=B --answer "Q-2=<their own words>" --json
   ```
   Repeat from step 1 while the exit code is `2`. Use `--proceed` (accept
   every recommendation) only when the user asks you to stop asking.
3. **Get the spec approved.** Run `agengo spec .agengo/spec.yaml`, show the user the
   problem, the P1 stories, what will not be built and every assumption
   marked high or medium, and ask whether to approve. On yes, run
   `agengo spec .agengo/spec.yaml --approve`; if it lists unmet rules, fix them with
   the user (answer or edit the spec) and try again.
4. **Plan the P1 stories from the spec**, then continue with the plan as
   below:
   ```sh
   agengo plan --spec .agengo/spec.yaml --format yaml > .agengo/plans/<run-id>.yaml
   ```
   agengo rejects a plan that leaves a requirement of those stories
   unchecked (rule C2). Plan later stories the same way with
   `--stories P2` (or story IDs such as `US-4`) once P1 is delivered.
5. **If the planner still has questions** (exit code `2`; agengo lists them
   on stderr and in the draft's `questions`), put each one to the user with
   `AskUserQuestion`, rewritten in plain words a non-programmer can answer:
   say what it decides for them, name no tools or code, and offer 2 to 4
   concrete answers, the safest first with " (Recommended)" (the tool adds
   its own free-text option). Then record every answer in the spec as one
   self-contained sentence:
   ```sh
   agengo spec .agengo/spec.yaml --decision "<the question's subject and the user's answer>" --json
   ```
   If the exit code is `2`, the revision raised new questions and there is no
   `approval_code` yet: ask them as in step 1, record the answers, and come
   back here once the exit code is `0`. Never invent or reuse an approval
   code. Show the user every line of `changes` (what the revision added,
   removed or changed, which can be more than their answer) and ask whether to
   approve. On yes, approve exactly that version and draft the plan again in
   one step, passing the `approval_code` from that output:
   ```sh
   agengo plan --spec .agengo/spec.yaml --approve-spec <approval_code> --format yaml > .agengo/plans/<run-id>.yaml
   ```
   The planner revises its earlier draft instead of starting over. If agengo
   says the spec changed since the code was shown, show the user the spec
   again before approving.
   Never answer a planner question yourself. A question about a technical
   or checking matter that changes nothing the user gets is not theirs to
   answer either: pass your decision with `--context "<decision>"` on the
   `plan` command instead, and tell the user what you decided.

Never answer the spec's questions or approve the spec on the user's behalf.

## When the user's request fits

1. **Write the plan.** Either draft it with agengo:

   ```sh
   agengo plan --goal "<the user's goal, in their words>" --format yaml > .agengo/plans/<run-id>.yaml
   ```

   or write `.agengo/plans/<run-id>.yaml` yourself. Each task needs `id`, `goal`, `owns` (the
   files or directories it may change), `acceptance` (criteria a reviewer can
   check) and `verify` (argv commands, e.g. `[["npm", "test"]]`). The plan
   also needs `final_verify`. Run `agengo plan --help` or read the schema in
   the agengo repository (`specs/plan.schema.json`) when unsure. Keep tasks
   small, give tasks that touch the same files a `depends` order, and use the
   project's real test commands. Tasks with disjoint `owns` run in parallel;
   tasks that share a file always run one after another.

2. **Validate it without calling an agent**, then show the user the task list
   and wait for their approval:

   ```sh
   agengo plan --file .agengo/plans/<run-id>.yaml --brief
   ```

3. **Run it.** Runs take minutes to hours, so start it in the background if
   your environment allows, and pick a short run id:

   ```sh
   agengo run .agengo/plans/<run-id>.yaml          # run ID from the file name; add --jobs N for parallel tasks
   ```

4. **Read the exit code.**
   - `0`: delivered. Show the user `git log --oneline main..agengo/<run-id>` and
     let them decide whether to merge.
   - `2`: agengo is waiting for a person. Run `agengo inbox <run-id>`, put
     each `Y-xx` request to the user with its recommendation, record their
     answer with the command the inbox prints (`agengo respond ...`), then run
     `agengo resume <run-id>`. Do not answer requests on the user's behalf.
   - `1`: an error. Show the user the message.
   - `130`: interrupted. `agengo resume <run-id>` continues.

   `agengo status <run-id>` shows progress (`--watch` repeats it until the
   run ends or needs the user); `agengo metrics <run-id>` shows
   tokens and cost.

## When the user has delegated review decisions

Read `.agengo/frame.yaml`. Without it, or with `mode: supervise`, nothing is
delegated: put every `Y-xx` to the user. With `mode: delegate` you act as the
user's conductor for review decisions only:

- Group the open requests (`agengo inbox ID --json`) and answer a `D-xx`
  decision with `agengo respond ID D-xx --choice A|B --by conductor --note
  "why"`. Choose A when another attempt can fix the finding. Choose B, with a
  replacement `--plan`, when the finding says the criterion or its check is
  wrong (`cause` is `measure_wrong`, `requirement_wrong` or `infeasible`). Keep
  the spec link, every acceptance criterion and the files the plan owns; agengo
  refuses a plan that drops one, and caps the replacements per task.
- Never answer approvals, actions, information requests or choice C, and never
  edit the spec. Those stay with the user, together with the intent ("what do
  I see when it is done"), a hand check of what the machine cannot check, and
  the merge.
- When an answer is refused, do not look for another way around it: put the
  request to the user with what agengo said.
- Before you finish, run `agengo report ID` and tell the user in a few lines
  what is `machine_proven`, what is `manual_pending` and needs their eyes,
  what was `waived`, which warnings it printed, and every decision you made for
  them (`decision_log`).

## If agengo fails

Report the failure to the user and stop. Do not build the plan's tasks
yourself in this chat instead: the user chose agengo for its isolated builds,
checks and independent review, and work done here gets none of them.

**Readiness.** When a run cannot start or an agent fails at once, run
`agengo doctor --json` and `agengo agent check`. Read each check's `level` and
`code`, and give the user the fix in its `text` word for word. Do not guess a
setting name or a command: copy the one agengo printed. On WSL2, a warning that
an agent is a Windows program means the Linux install must come first in `PATH`.

**Authentication.** By default agengo starts agents with the user's
subscription login and removes API key variables (`ANTHROPIC_API_KEY`,
`OPENAI_API_KEY` and similar) from their environment, so a stray key in the
shell cannot override the subscription. If an attempt fails with "not logged
in" or a similar message, ask the user to log in to the agent's CLI on this
machine (for example `claude` then `/login`, or `codex login`) and then run
`agengo resume <run-id>`. Never set or ask for API keys yourself. A user who
wants to pay with an API key instead starts the run with `--auth api`.

**Sandboxes.** The agents agengo starts need network access and read access
to their login files in the user's home directory. If your own sandbox blocks
these, tell the user that agengo has to run outside it.
