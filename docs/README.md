# agengo documentation

English is the canonical language of the project. Translations follow the English text and point back to it. Each page is one kind of document, so you know what you are reading before you open it.

## Where to start

| You are | Read in this order |
|---|---|
| New to agengo | [README](../README.md) → [User guide](guide.md): Quick start → the guide section for what you want to do → [Reference](reference.md) when you need exact syntax |
| Contributing | [README](../README.md) → [CONTRIBUTING](../CONTRIBUTING.md) → [Architecture](architecture.md) → [design records](design/spec-stage.md) |
| A coding agent working on agengo | [AGENTS.md](../AGENTS.md) → [CONTRIBUTING](../CONTRIBUTING.md) → [Architecture](architecture.md) |

## Pages

| Page | Kind | Contents |
|---|---|---|
| [README](../README.md) · [Tiếng Việt](../README.vi.md) | Overview | Why agengo, principles, features, installation, quick start, FAQ |
| [User guide](guide.md) · [Tiếng Việt](vi/huong-dan.md) | Tutorial and how-to | Requirements, quick start, settling an idea, answering `Y-xx` requests, connecting coding agents, authentication, running in a container, security limits, repository layout and naming conventions |
| [Reference](reference.md) · [Tiếng Việt](vi/tra-cuu.md) | Reference | Plan format, every CLI command, workflow and states, quality gates, metrics, storage and cleanup, adapter protocol |
| [Platforms](platforms.md) · [Tiếng Việt](vi/nen-tang.md) | Explanation | Which environments are supported at which level, and how to set up WSL2 |
| [Sample dev container](devcontainer/README.md) | Example files | A `Dockerfile`, `devcontainer.json` and firewall to run agengo and its agents in a container |
| [Glossary](glossary.md) | Reference | Canonical terms, CLI output labels, Vietnamese equivalents |
| [Architecture](architecture.md) | Explanation | Which module does what, how a run flows, where state lives |
| [CONTRIBUTING](../CONTRIBUTING.md) | Contributor guide | Build and test, how a change goes in, documentation rules, the invariants D1–D8, how to judge a change |
| [AGENTS.md](../AGENTS.md) | Agent instructions | What a coding agent needs to know to work on agengo |
| [Design records](design/spec-stage.md) · [archive](design/archive/) | Explanation (ADR) | Why a design was chosen; finished ones are in the archive |
| [CHANGELOG](../CHANGELOG.md) | Release history | Changes per release and upgrade notes |
| [Brand assets](../assets/src/README.md) | Maintainer | Logo, colors, fonts, and how to regenerate the images |
| [Launch kit](../.github/launch-kit.md) | Maintainer | Messaging, GitHub About and topics, crates.io metadata, keywords, launch checklist |

## Machine-readable specs

| File | Description |
|---|---|
| [specs/plan.schema.json](../specs/plan.schema.json) | JSON Schema for plans |
| [specs/request.schema.json](../specs/request.schema.json) | Request agengo sends to an adapter (stdin) |
| [specs/outcome.schema.json](../specs/outcome.schema.json) | Result a Builder or Reviewer returns (stdout) |
| [specs/usage.schema.json](../specs/usage.schema.json) | Optional token and cost usage an adapter reports with its result |
| [specs/planner-output.schema.json](../specs/planner-output.schema.json) | Draft plan returned by the `plan` role |
| [specs/spec.schema.json](../specs/spec.schema.json) | The `.agengo/spec.yaml` file written by `agengo spec` |
| [specs/specify-output.schema.json](../specs/specify-output.schema.json) | Spec sections and candidate questions returned by the `specify` role |
| [specs/roles.yaml](../specs/roles.yaml), [specs/prompts/](../specs/prompts) | Default roles and prompts; override with `--roles` |
| [specs/state.sql](../specs/state.sql) | SQLite schema for run state |
