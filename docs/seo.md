# Bộ SEO và giới thiệu dự án

Tài liệu này gom sẵn nội dung để đăng agengo lên GitHub, crates.io, website hoặc trang tài liệu, và mạng xã hội. Các chuỗi có giới hạn độ dài đã được đếm ký tự. Chỗ cần điền ghi là `OWNER/REPO` hoặc `https://YOUR-DOMAIN`.

## 1. Định vị và thông điệp

**Một câu (vi):** agengo là CLI mã nguồn mở giúp bạn giao việc cho agent lập trình AI như Claude Code một cách có kiểm soát: mỗi việc được build, kiểm tra, review độc lập và tích hợp trong Git worktree riêng.

**One-liner (en):** agengo is an open-source CLI that runs AI coding agents like Claude Code under control: every task is built, verified, independently reviewed and integrated in its own Git worktree.

**Tagline ngắn:**
- vi: *Agent AI viết code — agengo bảo đảm nó đã được kiểm chứng.*
- en: *Your AI agents write the code. agengo makes sure it's verified.*

**Ba thông điệp chính** (dùng xuyên suốt README, website, bài viết):
1. **Kiểm soát phạm vi:** mỗi việc chỉ được sửa các file khai báo trong `owns`.
2. **Kiểm chứng, không tin lời:** việc chỉ "xong" khi test của bạn đạt và một Reviewer độc lập xác nhận đúng commit.
3. **Con người quyết định:** duyệt kế hoạch, chọn hướng A/B, sửa kế hoạch có phiên bản; agengo không bao giờ tự merge hay push.

**Đối tượng:** lập trình viên và đội kỹ thuật đang dùng Claude Code hoặc agent AI khác, muốn chạy nhiều việc song song mà vẫn có quy trình review và kiểm thử.

**Không được hứa** (giữ uy tín, tránh bị phản bác):
- agengo **không phải sandbox**: agent vẫn có quyền Bash.
- Chưa hỗ trợ Windows native; dùng qua WSL.
- agengo không làm agent "thông minh hơn"; nó thêm rào chắn và quy trình quanh agent.
- Không đưa ra con số tăng tốc. Mức lợi ích phụ thuộc agent, kích thước việc và thời gian chạy test.

## 2. GitHub

**About / Description** (190/350 ký tự):

```
Local orchestrator for AI coding agents (Claude Code or your own): builds, verifies, independently reviews and integrates tasks in isolated Git worktrees, with a human in the loop. Rust CLI.
```

**Website:** `https://YOUR-DOMAIN` (hoặc liên kết tới `docs/huong-dan.md`).

**Topics** (tối đa 20; dùng chữ thường, nối bằng gạch ngang):

```
ai-agents  coding-agent  claude  claude-code  llm  ai-coding  agentic-workflow
multi-agent  orchestration  git  git-worktree  code-review  automation
developer-tools  devtools  cli  rust  human-in-the-loop  sqlite  tree-sitter
```

**Social preview** (Settings → Social preview, ảnh 1280×640 px):
- Dòng lớn: `agengo`
- Dòng phụ: `Build → Verify → Review → Integrate — AI coding agents in isolated Git worktrees`
- Góc ảnh: logo Rust và Claude Code, kèm sơ đồ luồng thu nhỏ lấy từ README.

**Release `v0.3.0`:** dùng tiêu đề *agengo 0.3.0 — Claude Code works end to end, automatic worktree cleanup*, phần nội dung lấy từ [CHANGELOG](../CHANGELOG.md).

**CI badge** (thêm vào đầu README khi đã có repo):

```markdown
[![CI](https://github.com/OWNER/REPO/actions/workflows/ci.yml/badge.svg)](https://github.com/OWNER/REPO/actions/workflows/ci.yml)
```

## 3. crates.io (`Cargo.toml`)

Các trường đã điền sẵn trong `Cargo.toml`:

```toml
description = "Orchestrate AI coding agents (Claude Code) to build, verify, review and integrate tasks in isolated Git worktrees"
keywords = ["ai-agent", "claude-code", "git-worktree", "code-review", "orchestration"]
categories = ["command-line-utilities", "development-tools"]
```

Cần điền trước khi `cargo publish`, vì chưa biết giá trị thật:

```toml
license = "…"                                # bắt buộc với crates.io; chủ dự án chọn
repository = "https://github.com/OWNER/REPO"
homepage = "https://YOUR-DOMAIN"
documentation = "https://github.com/OWNER/REPO/blob/main/docs/huong-dan.md"
```

## 4. Website và trang tài liệu

| Thẻ | Tiếng Việt | English |
|---|---|---|
| `<title>` (≤ 60) | `agengo – Điều phối agent lập trình AI (Claude Code) trên Git` (60) | `agengo – AI coding agent orchestrator for Claude Code & Git` (59) |
| `meta description` (≤ 160) | `CLI mã nguồn mở bằng Rust giúp giao việc cho agent AI như Claude Code: build, kiểm tra, review độc lập và tích hợp trong Git worktree riêng.` (140) | `Open-source Rust CLI that orchestrates AI coding agents like Claude Code: build, verify, independently review and integrate tasks in isolated Git worktrees.` (156) |

Đoạn `<head>` mẫu (bản tiếng Anh; bản tiếng Việt đổi `lang`, `title`, `description` và `og:locale` thành `vi_VN`):

```html
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>agengo – AI coding agent orchestrator for Claude Code &amp; Git</title>
  <meta name="description" content="Open-source Rust CLI that orchestrates AI coding agents like Claude Code: build, verify, independently review and integrate tasks in isolated Git worktrees.">
  <link rel="canonical" href="https://YOUR-DOMAIN/">
  <link rel="alternate" hreflang="en" href="https://YOUR-DOMAIN/">
  <link rel="alternate" hreflang="vi" href="https://YOUR-DOMAIN/vi/">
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
    "codeRepository": "https://github.com/OWNER/REPO",
    "programmingLanguage": "Rust",
    "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}
  }
  </script>
</head>
```

Nếu dựng trang tài liệu bằng MkDocs hoặc Docusaurus, đặt front matter cho từng trang:

```yaml
---
title: Hướng dẫn sử dụng agengo
description: Định dạng kế hoạch, lệnh CLI, quy trình build–review–tích hợp, giao thức adapter và bảo mật của agengo.
---
```

## 5. Từ khoá

| Nhóm | Tiếng Việt | English | Trang đích |
|---|---|---|---|
| Chính | điều phối agent AI, agent lập trình AI, Claude Code | AI coding agent orchestrator, Claude Code orchestration | README |
| Tính năng | code review tự động, chạy agent song song, git worktree | automated code review, parallel coding agents, git worktree isolation | README, Hướng dẫn |
| Quy trình | human-in-the-loop, duyệt kế hoạch cho agent | human-in-the-loop AI coding, agentic workflow | README (Tính năng, FAQ) |
| Kỹ thuật | adapter agent JSON, CLI Rust | coding agent adapter protocol, Rust CLI | Hướng dẫn (Giao thức adapter) |
| Câu dài | cách cho Claude Code làm nhiều việc cùng lúc; kiểm soát agent AI sửa code | how to run Claude Code on multiple tasks; verify AI generated code before merge | Bài blog (mục 6) |

Nguyên tắc: mỗi trang tập trung một nhóm từ khoá; từ khoá chính xuất hiện trong tiêu đề H1, câu đầu tiên và ít nhất một tiêu đề H2. Viết tự nhiên, không nhồi từ khoá.

## 6. Nội dung gợi ý để kéo lượt tìm kiếm

1. *Cho Claude Code làm 5 việc song song mà không phá repo: hướng dẫn agengo từng bước* (vi) / *Running Claude Code on parallel tasks safely with Git worktrees* (en).
2. *Vì sao "agent nói xong" chưa phải là xong: kiểm chứng code do AI viết bằng test và review độc lập.*
3. *Viết adapter để đưa agent nội bộ của bạn vào agengo trong 50 dòng.* Dùng [tests/support/mod.rs](../tests/support/mod.rs) làm ví dụ.
4. Một bản ghi terminal ngắn (asciinema hoặc GIF, khoảng 30 giây): `plan --brief` → `run` → `inbox` → `respond` → `[BÀN GIAO]`. Đặt ngay dưới phần giới thiệu của README.

## 7. Bài đăng ngắn

- **X/Twitter (vi, 191 ký tự):** agengo: giao việc cho Claude Code hoặc agent AI bất kỳ, chạy song song trong Git worktree riêng, mỗi việc phải qua test và review độc lập trước khi gộp vào nhánh. Mã nguồn mở, viết bằng Rust.
- **X/Twitter (en, 208 ký tự):** agengo: run Claude Code (or any coding agent) on many tasks in parallel, each in its own Git worktree, with mandatory tests and an independent reviewer before anything is merged. Open source, written in Rust.
- **Hacker News / Reddit:** tiêu đề `Show HN: agengo – run coding agents in isolated Git worktrees with verified hand-off`. Phần nội dung nói rõ vấn đề bạn gặp, cách agengo giải quyết, và giới hạn (không phải sandbox, chỉ Linux/macOS).

## 8. Checklist trước khi công bố

- [ ] Chọn và thêm `LICENSE`, điền `license` trong `Cargo.toml`.
- [ ] Điền `repository`, `homepage`, `documentation` trong `Cargo.toml`; thay `OWNER/REPO` ở mục 2.
- [ ] Đặt About, Topics, Social preview cho repo GitHub.
- [ ] Thêm CI badge vào README sau lần chạy CI đầu tiên.
- [ ] Gắn tag `v0.3.0` và tạo GitHub Release từ CHANGELOG.
- [ ] Ghi bản demo terminal và chèn vào README.
- [ ] (Tuỳ chọn) `cargo publish`, rồi thêm badge crates.io.
- [ ] (Tuỳ chọn) Đăng trang tài liệu (GitHub Pages hoặc MkDocs) với thẻ meta ở mục 4.
- [ ] Kiểm tra mọi liên kết trong README và `docs/` (chạy `lychee` hoặc `markdown-link-check`).
