# Glossary

agengo uses English as its single source language: code, CLI output, specs and documentation. This glossary fixes the canonical terms. Use them consistently in code, messages and docs. The Vietnamese column is for translators and for [README.vi.md](../README.vi.md) / [docs/vi/](vi/huong-dan.md); it is never used in the program itself. The rules these terms serve, and the repository layout and naming conventions, are in the [user guide](guide.md#conventions).

## Core concepts

| Term | Meaning | Tiếng Việt |
|---|---|---|
| **run** | One execution of a plan, identified by a run ID; produces branch `agengo/<run-id>` | lượt chạy (run) |
| **plan** | YAML/JSON document with the goal, tasks and checks; versioned as revisions (`v1`, `v2`, …) | kế hoạch |
| **plan revision** | A numbered version of the plan approved during a run (`amend`, choice B) | phiên bản kế hoạch |
| **task** | One unit of work in a plan, with `owns`, `acceptance` and `verify` | đầu việc (task) |
| **attempt** | One execution of a role or check for a task; has its own worktree, timing and usage | lượt (attempt) |
| **role** | `specify`, `plan`, `build`, `review` or `verify`; also internal check roles such as `build_verify`, `integration`, `final` | vai trò |
| **spec** | What to build and why, in the user's words: stories `US-n`, requirements `FR-n`, success criteria `SC-n`; kept in `.agengo/spec.yaml` and locked by a digest when approved | đặc tả (spec) |
| **principles** | The project's own rules for agents, in `.agengo/principles.md` | nguyên tắc dự án |
| **invariant** | One of the rules D1–D8 in [CONTRIBUTING](../CONTRIBUTING.md#the-invariants) that no option may weaken | bất biến |
| **Builder** | The agent in the `build` role; changes code within the task's scope | Builder |
| **Reviewer** | The agent in the `review` role; checks the exact candidate SHA against acceptance criteria | Reviewer |
| **adapter** | An executable that speaks the JSON protocol so agengo can drive any agent | adapter |
| **coordinator** | The agengo process that drives a run; one per run, enforced by a lock. It is code, not an agent, so it cannot be talked into accepting work | bộ điều phối |
| **request / plan / progress** | The three documents of a run: the request is the approved **spec** (what to build), the **plan** is the tasks and their checks, and progress is `status` and `report`. Phase 1 (scope) ends with an approved spec, phase 2 (execute) with a delivered branch | yêu cầu / kế hoạch / tiến độ |
| **read-only roles** | `specify`, `plan`, `review` and `verify`: they read the repository and never change it; only the Builder writes, and only inside `owns` | vai trò chỉ đọc |
| **light path** | A plan with a single task: one build, its checks and one review, with no ordering or scope conflicts to manage | đường nhẹ |

## Scope and verification

| Term | Meaning | Tiếng Việt |
|---|---|---|
| **scope** (`owns`) | Paths a task may change | phạm vi |
| **acceptance criteria** | Statements a task must satisfy, with IDs `AC-1`, … | tiêu chí nghiệm thu |
| **verify** | A task's own check commands (`tasks[].verify`). In prose, prefer "checks" or "verify commands" | lệnh kiểm tra của task |
| **finding verifier** | The optional `verify` role (`quality.verify_findings`) that tries to refute blocking review findings; it runs no tests. Never call it just "verify" | bộ phản biện finding |
| **candidate** | The commit produced by a build attempt, before review | commit ứng viên |
| **handoff** | How a Builder returns work: `worktree` (agengo commits) or `commit` (Builder commits) | bàn giao của Builder |
| **finding** | A review problem tied to an acceptance criterion, with ID `F-01`, … | finding (vấn đề review) |
| **integration** | Merging a passed task into `agengo/<run-id>` and running checks | tích hợp |
| **final checks** | `final_verify`, quality checks and gates on the final branch | kiểm tra cuối |
| **audit** | The whole closing stage of a run on the final branch: the final checks, the quality gates and the optional whole-branch review. A run is delivered only after it passes. A way to talk about the stage; no command or label uses the word | kiểm toán cuối run |
| **quality gate** | A check that can warn or block delivery, such as the Python duplicate gate | cổng chất lượng |
| **delivery** | The run's end state: all tasks integrated and final checks passed | bàn giao (delivery) |
| **rework** | Extra build or review attempts for the same task | làm lại |

## Human in the loop

| Term | Meaning | Tiếng Việt |
|---|---|---|
| **request** | Something that needs a person, identified by a `Y-xx` code | yêu cầu |
| **inbox** | The list of open requests (`agengo inbox`) | hộp quyết định |
| **approval** | Request to approve or reject a plan | duyệt |
| **decision** | Request to choose A (one more attempt under the current plan) or B (approve a new plan) | quyết định A/B |
| **action** | Request to fix an external prerequisite, then confirm | thao tác |
| **information** (shown as QUESTION) | Request for missing information | thông tin |
| **incident** | A technical failure of an attempt (crash, timeout, contract violation); becomes a decision | sự cố |
| **blocked** | Task state while it waits for a person | bị chặn |
| **paused** | Task held by `pause` until `resume --task` | tạm dừng |
| **guidance** (`--note`) | Free text you give the agent when answering | hướng xử lý |

## CLI output labels

| Label | Shown when |
|---|---|
| `[PROGRESS]` | Run started or progressed |
| `[APPROVAL]` · `[DECISION]` · `[ACTION]` · `[QUESTION]` | A request needs you (with a `Y-xx` code) |
| `[CONTROL]` | Your command was applied (pause, respond, amend, …) |
| `[EVENT]` | Something worth noting happened, such as rework |
| `[INCIDENT]` | Legacy label for incidents recorded by agengo 0.2 |
| `[DELIVERED]` | The run delivered its branch |
| `[INBOX]` · `[METRICS]` · `[CLEANUP]` | Output of `inbox`, `metrics`, `clean` |
| `[GO]` | Output of `agengo go`: which step of the two phases the repository is at |
| `[RELIABILITY]` | Reliability figures in the output of `metrics ID` |

Detail lines use: **Situation**, **Recommendation**, **Reason**, **Response**, **Impact**, **Command**, **Respond by**.

## Usage

| Term | Meaning |
|---|---|
| **usage** | Token and cost data an attempt reports |
| `input_tokens` | Input tokens not read from a cache |
| `output_tokens` | Generated tokens, including reasoning tokens |
| `cache_read_tokens` / `cache_write_tokens` | Prompt-cache reads / writes |
| `cost_usd` | Cost reported by the agent; agengo never prices tokens itself |

## Reliability

Defined in full in the [user guide](reference.md#metrics).

| Term | Meaning | Tiếng Việt |
|---|---|---|
| **first-review pass** | A task whose first review verdict (`pass` or `changes_requested`) is `pass` | đạt ngay lượt review đầu |
| **first-review pass rate** | First-review passes divided by tasks reviewed; omitted when no task was reviewed | tỉ lệ đạt ngay lượt review đầu |
| **review rounds** | Finished review attempts per reviewed task (mean and max) | số vòng review |
| **gate failure** | An integration failure counted toward `--gate-limit` | thất bại ở cổng tích hợp |
| **review failure** | A `changes_requested` review counted toward `--review-limit` | review yêu cầu sửa |
| **first build model** | The model reported by a task's first build attempt; per-model pass figures credit the task to it | model build đầu tiên |
