---
name: agengo
description: Hand multi-step coding work to agengo, which builds each task with a separate coding agent in its own Git worktree, runs the project's checks, has an independent reviewer approve it, and merges the result into a branch named af/<run-id>. Use when the user mentions agengo, a plan.yaml, or "run the plan"; when they ask to build a feature or change that splits into several tasks, to run work in parallel or in the background, or to have it reviewed before it lands; or when the work should be checked by tests before anyone sees it. Not for a one-line fix, a question, or reading code.
---

# agengo

agengo is a command-line tool installed on this machine. It does not write
code itself: for every task in a plan it starts a coding agent (Claude Code by
default), runs the plan's `verify` commands, starts a second agent to review
the exact commit, and merges passing work into the local branch `af/<run-id>`.
It never touches `main` and never pushes.

## When the user's request fits

1. **Write the plan.** Either draft it with agengo:

   ```sh
   agengo plan --goal "<the user's goal, in their words>" --format yaml > plan.yaml
   ```

   or write `plan.yaml` yourself. Each task needs `id`, `goal`, `owns` (the
   files or directories it may change), `acceptance` (criteria a reviewer can
   check) and `verify` (argv commands, e.g. `[["npm", "test"]]`). The plan
   also needs `final_verify`. Run `agengo plan --help` or read the schema in
   the agengo repository (`specs/plan.schema.json`) when unsure. Keep tasks
   small, give tasks that touch the same files a `depends` order, and use the
   project's real test commands.

2. **Validate it without calling an agent**, then show the user the task list
   and wait for their approval:

   ```sh
   agengo plan --file plan.yaml --brief
   ```

3. **Run it.** Runs take minutes to hours, so start it in the background if
   your environment allows, and pick a short run id:

   ```sh
   agengo run plan.yaml --id <run-id>          # add --jobs N for parallel tasks
   ```

4. **Read the exit code.**
   - `0`: delivered. Show the user `git log --oneline main..af/<run-id>` and
     let them decide whether to merge.
   - `2`: agengo is waiting for a person. Run `agengo inbox <run-id>`, put
     each `Y-xx` request to the user with its recommendation, record their
     answer with the command the inbox prints (`agengo respond ...`), then run
     `agengo resume <run-id>`. Do not answer requests on the user's behalf.
   - `1`: an error. Show the user the message.
   - `130`: interrupted. `agengo resume <run-id>` continues.

   `agengo status <run-id>` shows progress; `agengo metrics <run-id>` shows
   tokens and cost.

## If agengo fails

Report the failure to the user and stop. Do not build the plan's tasks
yourself in this chat instead: the user chose agengo for its isolated builds,
checks and independent review, and work done here gets none of them.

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
