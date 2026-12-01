# SEO and launch kit

Ready-to-use copy for GitHub, crates.io, a website or docs site, and social media. Length-limited strings have been counted. Replace `https://YOUR-DOMAIN` if you publish a website.

## 1. Positioning and messaging

**One-liner:** agengo is an open-source CLI that runs AI coding agents like Claude Code under control: every task is built, verified, independently reviewed and integrated in its own Git worktree.

**Tagline:** *Your AI agents write the code. agengo makes sure it's verified.*

**Three key messages** (use them across the README, website and posts):
1. **Scope control:** each task may only change the files listed in `owns`.
2. **Verified, not trusted:** a task is done only when your tests pass and an independent Reviewer attests the exact commit.
3. **People decide:** approve plans, choose A/B, amend the plan as a new revision; agengo never merges or pushes on its own.

**Audience:** developers and engineering teams using Claude Code or other coding agents who want to run several tasks in parallel without giving up review and testing.

**Do not claim** (keeps credibility; each of these would be challenged):
- agengo is **not a sandbox**: agents can still use Bash.
- Windows is not supported natively; use WSL.
- agengo does not make the agent "smarter"; it adds guardrails and a process around it.
- No speed-up or token-saving numbers. Benefits depend on the agent, task size and test time. Quote real `agengo metrics` output instead. In the bundled demo, the review cost about as much as the build.

## 2. GitHub

**About / Description** (190/350 characters):

```
Local orchestrator for AI coding agents (Claude Code or your own): builds, verifies, independently reviews and integrates tasks in isolated Git worktrees, with a human in the loop. Rust CLI.
```

**Website:** `https://YOUR-DOMAIN`, or `https://github.com/nguyentan510/agengo/blob/main/docs/guide.md`.

**Topics** (up to 20, lowercase, hyphenated):

```
ai-agents  coding-agent  claude  claude-code  llm  ai-coding  agentic-workflow
multi-agent  orchestration  git  git-worktree  code-review  automation
developer-tools  devtools  cli  rust  human-in-the-loop  sqlite  tree-sitter
```

**Social preview:** upload [assets/social-preview.png](../assets/social-preview.png) (1280×640) under Settings → General → Social preview.

**Release `v0.3.0`:** title *agengo 0.3.0 — Claude Code works end to end, English-first CLI, automatic worktree cleanup, token and cost metrics*; body from [CHANGELOG](../CHANGELOG.md).

**CI badge:** already in the README:

```markdown
[![CI](https://github.com/nguyentan510/agengo/actions/workflows/ci.yml/badge.svg)](https://github.com/nguyentan510/agengo/actions/workflows/ci.yml)
```

## 3. crates.io (`Cargo.toml`)

Already set:

```toml
description = "Orchestrate AI coding agents (Claude Code) to build, verify, review and integrate tasks in isolated Git worktrees"
keywords = ["ai-agent", "claude-code", "git-worktree", "code-review", "orchestration"]
categories = ["command-line-utilities", "development-tools"]
```

To fill in before `cargo publish`:

```toml
license = "…"                                       # required by crates.io; the owner chooses
repository = "https://github.com/nguyentan510/agengo"
homepage = "https://github.com/nguyentan510/agengo"
documentation = "https://github.com/nguyentan510/agengo/blob/main/docs/guide.md"
```

## 4. Website and docs site

| Tag | English | Tiếng Việt |
|---|---|---|
| `<title>` (≤ 60) | `agengo – AI coding agent orchestrator for Claude Code & Git` (59) | `agengo – Điều phối agent lập trình AI (Claude Code) trên Git` (60) |
| `meta description` (≤ 160) | `Open-source Rust CLI that orchestrates AI coding agents like Claude Code: build, verify, independently review and integrate tasks in isolated Git worktrees.` (156) | `CLI mã nguồn mở bằng Rust giúp giao việc cho agent AI như Claude Code: build, kiểm tra, review độc lập và tích hợp trong Git worktree riêng.` (140) |

Sample `<head>` (for the Vietnamese page, change `lang`, `title`, `description` and `og:locale` to `vi_VN`):

```html
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>agengo – AI coding agent orchestrator for Claude Code &amp; Git</title>
  <meta name="description" content="Open-source Rust CLI that orchestrates AI coding agents like Claude Code: build, verify, independently review and integrate tasks in isolated Git worktrees.">
  <link rel="canonical" href="https://YOUR-DOMAIN/">
  <link rel="alternate" hreflang="en" href="https://YOUR-DOMAIN/">
  <link rel="alternate" hreflang="vi" href="https://YOUR-DOMAIN/vi/">
  <link rel="icon" type="image/png" sizes="32x32" href="/favicon-32.png">
  <link rel="apple-touch-icon" href="/apple-touch-icon.png">
  <meta property="og:type" content="website">
  <meta property="og:title" content="agengo – AI coding agent orchestrator">
  <meta property="og:description" content="Build, verify, review and integrate AI-written code in isolated Git worktrees, with a human in the loop.">
  <meta property="og:url" content="https://YOUR-DOMAIN/">
  <meta property="og:image" content="https://YOUR-DOMAIN/social-preview.png">
  <meta property="og:locale" content="en_US">
  <meta name="twitter:card" content="summary_large_image">
  <script type="application/ld+json">
  {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    "name": "agengo",
    "softwareVersion": "0.3.0",
    "applicationCategory": "DeveloperApplication",
    "operatingSystem": "Linux, macOS",
    "description": "Open-source Rust CLI that orchestrates AI coding agents like Claude Code: build, verify, independently review and integrate tasks in isolated Git worktrees.",
    "url": "https://YOUR-DOMAIN/",
    "codeRepository": "https://github.com/nguyentan510/agengo",
    "programmingLanguage": "Rust",
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}
  }
  </script>
</head>
```

The favicon and touch icon are in [assets/](../assets/). For MkDocs or Docusaurus, give every page front matter:

```yaml
---
title: agengo user guide
description: Plan format, CLI commands, the build–review–integrate workflow, adapter protocol and security limits of agengo.
---
```

## 5. Keywords

| Group | English | Tiếng Việt | Landing page |
|---|---|---|---|
| Primary | AI coding agent orchestrator, Claude Code orchestration | điều phối agent AI, agent lập trình AI | README |
| Features | automated code review, parallel coding agents, git worktree isolation | code review tự động, chạy agent song song | README, guide |
| Process | human-in-the-loop AI coding, agentic workflow | duyệt kế hoạch cho agent | README (Features, FAQ) |
| Technical | coding agent adapter protocol, token usage per task, Rust CLI | adapter agent JSON, CLI Rust | Guide (Adapter protocol) |
| Long tail | how to run Claude Code on multiple tasks; verify AI generated code before merge | cách cho Claude Code làm nhiều việc cùng lúc | Blog posts (section 6) |

Rule: each page targets one group. The main keyword appears in the H1, the first sentence and at least one H2. Write naturally; never stuff keywords.

## 6. Content ideas

1. *Running Claude Code on parallel tasks safely with Git worktrees.*
2. *"The agent says it's done" is not done: verifying AI-written code with tests and an independent reviewer.*
3. *What does a reviewed AI change cost? Real token numbers from `agengo metrics`.*
4. *Plug your in-house agent into agengo in 50 lines*, using [tests/support/mod.rs](../tests/support/mod.rs) as the example.
5. A 30-second terminal recording (asciinema or GIF): `plan --brief` → `run` → `inbox` → `respond` → `[DELIVERED]`.

## 7. Short posts

- **X/Twitter (208 characters):** agengo: run Claude Code (or any coding agent) on many tasks in parallel, each in its own Git worktree, with mandatory tests and an independent reviewer before anything is merged. Open source, written in Rust.
- **Hacker News / Reddit:** `Show HN: agengo – run coding agents in isolated Git worktrees with verified hand-off`. In the body, state the problem you hit, how agengo addresses it, and its limits (not a sandbox, Linux/macOS only).

## 8. Launch checklist

- [x] English-first README, guide and glossary; Vietnamese translations.
- [x] CI badge in the README (CI passes on Linux and macOS).
- [x] Logo, favicon, workflow diagrams, social preview and demo screenshot in `assets/`.
- [ ] Choose and add a `LICENSE`; set `license` in `Cargo.toml`.
- [ ] Set `repository`, `homepage` and `documentation` in `Cargo.toml`.
- [ ] Set the GitHub About text, topics and social preview.
- [ ] Tag `v0.3.0` and create a GitHub Release from the CHANGELOG.
- [ ] (Optional) Record a terminal demo and add it to the README.
- [ ] (Optional) `cargo publish`, then add a crates.io badge.
- [ ] Check all links in the README and `docs/` (`lychee` or `markdown-link-check`).
