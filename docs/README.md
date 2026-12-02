# agengo documentation

English is the canonical language of the project. Translations follow the English text and point back to it.

| Document | For | Contents |
|---|---|---|
| [README](../README.md) · [Tiếng Việt](../README.vi.md) | Newcomers | Overview, principles, features, how it works, quick start, FAQ |
| [The agengo DNA](dna.md) · [Tiếng Việt](vi/adn.md) | Users, coding agents, contributors | What agengo promises, the invariants D1–D8, what it is not, repository layout, naming, task shaping, where decisions go, how to judge a proposed change |
| [User guide](guide.md) · [Tiếng Việt](vi/huong-dan.md) | Users | Requirements, plan format, every CLI command, workflow and states, answering `Y-xx` requests, quality gates, storage and cleanup, adapter protocol, Claude Code permissions, security limits, testing |
| [Glossary](glossary.md) | Everyone | Canonical terms, CLI output labels, Vietnamese equivalents |
| [CHANGELOG](../CHANGELOG.md) | Upgraders | Changes per release and upgrade notes |
| [SEO and launch kit](seo.md) | Maintainers | Messaging, GitHub About and topics, crates.io metadata, website meta tags, keywords, launch checklist |
| [Brand assets](../assets/src/README.md) | Maintainers | Logo, colors, fonts, and how to regenerate the images |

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
