# Kế hoạch triển khai: áp dụng ý tưởng từ everything-claude-code vào agengo

Tài liệu này biến các đề xuất P1/P2 (rút ra từ việc phân tích `WorldFlowAI/everything-claude-code`) thành **plan chạy được bằng chính agengo**. Mỗi file `NN-*.yaml` trong thư mục này là một run độc lập; chạy lần lượt, merge `af/<run-id>` vào `main` rồi mới chạy run tiếp theo.

> Plan viết bằng tiếng Anh vì đó là ngôn ngữ nguồn của repo và của prompt cho agent. Tài liệu thiết kế này viết bằng tiếng Việt.

## 0. Điều kiện tiên quyết

1. **Commit phần `verify_findings` đang dở** (`specs/prompts/verify.md`, `specs/verification.schema.json`, thay đổi ở `src/engine.rs`, `src/adapter.rs`, `src/contract.rs`, `src/plan.rs`, `src/usage.rs`, `specs/roles.yaml`, `specs/plan.schema.json`). Mọi plan dưới đây đều chạm vào các file đó, nên chạy run khi phần này chưa commit sẽ tạo xung đột. agengo cũng lấy `--base` từ commit, không lấy từ working tree.
2. Chạy trên Linux, macOS hoặc WSL. Crate không build được trên Windows native (do `libc`). Trong Ubuntu-24.04 của máy này hiện chưa có `cargo`.
3. Kiểm tra từng plan trước khi chạy: `agengo plan --file plans/ecc-adoption/03-reliability-metrics.yaml --brief`.

## 1. Thứ tự chạy và lý do

| # | File | Đề xuất gốc | Vì sao ở vị trí này |
|---|---|---|---|
| 1 | `03-reliability-metrics.yaml` | P2.4 pass@k | **Đo trước, cải tiến sau.** Có số liệu nền (pass@1, số vòng review, số lần fail gate) thì mới chứng minh được 3 run sau có giúp ích hay không. Chỉ chạm `metrics.rs` và `main.rs`, ít rủi ro. |
| 2 | `04-builder-fix-mode.yaml` | P1.3 build-error-resolver | Nhỏ nhất. Phần lớn đã có sẵn: `engine::checks` đưa 1500 ký tự cuối của log lỗi vào `feedback`. Chỉ còn thiếu dữ liệu lỗi có cấu trúc và kỷ luật sửa lỗi trong prompt. |
| 3 | `01-security-review.yaml` | P1.1 security-reviewer | Theo đúng mẫu sẵn có của whole-branch review (`review_scope: integrated`). Thêm một lens, không đổi state machine. |
| 4 | `02-red-tests.yaml` | P1.2 tdd-guide | Lớn nhất: chạm `verify_candidate` và cả hai chế độ handoff. Để cuối để tận dụng dữ liệu lỗi có cấu trúc của run 2. |

Các run phải chạy **nối tiếp**, vì chúng cùng chạm `src/engine.rs`, `src/contract.rs` và `specs/prompts/*`. Trong mỗi run, các task phụ thuộc nhau theo `depends`. Task nào có `owns` chồng nhau thì agengo tự xếp nối tiếp.

Cấu hình chung cho mọi plan:
- `final_verify`: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (giống CI).
- `integration_verify`: `cargo fmt --check` và clippy, để chặn lỗi format hoặc lint ngay khi merge từng task.
- `quality.review: true` (whole-branch review cho chính thay đổi của agengo) và `python_duplicates: off` (repo Rust).
- `verify` của task chạy **toàn bộ** `cargo test --locked`. Lưu ý: `cargo test <filter>` mà không khớp test nào vẫn trả về exit 0, nên lọc theo tên không chứng minh được gì. Tên test bắt buộc được ghi trong acceptance để Reviewer kiểm tra.

Gợi ý lệnh chạy:

```bash
agengo run plans/ecc-adoption/03-reliability-metrics.yaml --id ecc-metrics --await-approval
agengo metrics ecc-metrics          # ghi lại làm baseline
```

## 2. Thiết kế chi tiết

### 2.1 Reliability metrics (`03-reliability-metrics.yaml`)

**Mục tiêu:** `agengo metrics` trả lời được câu hỏi "agent hoặc model này làm đúng ngay lần đầu được bao nhiêu phần trăm".

Các số liệu mới, đều suy ra từ SQLite hiện có, **không cần đổi schema DB**:

| Chỉ số | Nguồn | Định nghĩa |
|---|---|---|
| `tasks_reviewed` | `attempts` role=`review`, `task_id` không null | số task có ít nhất một lần review |
| `first_review_pass` / `first_review_pass_rate` (pass@1) | lần review đầu tiên của mỗi task (theo `rowid`), verdict trong `attempts.result` | task qua review ngay vòng 1 |
| `review_rounds` (mean, max) | số attempt review mỗi task | |
| `build_attempts_per_integrated_task` | attempts build, nối với `integrated_tasks` | |
| `gate_failures`, `review_failures` | cột cùng tên trong `tasks` | tổng toàn run |
| `findings` theo trạng thái và severity | `review_findings` (`state`, `detail.severity`) | open/resolved, blocking/advisory; `refuted` nếu verifier đã bác bỏ |
| `by_model` | `attempt_usage.model` | số attempt, chi phí, pass@1 của các lần build dùng model đó |

CLI:
- `agengo metrics RUN [--json]` có thêm mục `[RELIABILITY]`, và JSON có thêm khóa `reliability`.
- `agengo metrics --all [--json]` gộp mọi run trong `.git/agent-flow/state.sqlite3`: mỗi run một dòng và một dòng tổng. Mục đích là so sánh các agent hoặc model qua nhiều run.

**Rủi ro:** cấu trúc `attempts.result` của review được ghi trong `engine::complete` và `engine::result`. Builder phải đọc code để lấy đúng đường dẫn verdict, không được đoán. Acceptance yêu cầu một system test dùng kịch bản `review-cycle` của adapter mô phỏng, để chứng minh pass@1 < 1.

### 2.2 Builder fix mode (`04-builder-fix-mode.yaml`)

**Hiện trạng:** khi `verify`, `integration` hoặc `final` fail, `engine::checks` tạo message gồm lệnh lỗi và 1500 ký tự cuối của log. Message này lưu vào `tasks.message`, rồi `dispatch` gửi cho Builder qua `request.feedback`. Như vậy Builder đã nhìn thấy lỗi.

**Còn thiếu:**
1. **Dữ liệu lỗi có cấu trúc:** thêm `context.last_failure = {phase, command, exit, output_tail, head}`, lấy từ check attempt fail gần nhất của task, tính sau lần build gần nhất. `output_tail` tối đa khoảng 4000 ký tự. Adapter không phải Claude cũng dùng được trường này mà không cần parse chuỗi.
2. **Kỷ luật sửa lỗi**, lấy từ `build-error-resolver` và `/build-fix` của ECC, viết vào `specs/prompts/build.md`. Khi có `last_failure`, Builder phải:
   - chạy lại đúng lệnh lỗi trước để tái hiện;
   - sửa nguyên nhân gốc bằng thay đổi nhỏ nhất trong `owns`;
   - không xóa hoặc nới lỏng test và lệnh verify;
   - không refactor phần không liên quan;
   - chạy lại lệnh lỗi rồi toàn bộ verify trước khi trả kết quả;
   - nếu lỗi nằm ngoài scope (môi trường, thiếu tool, file ngoài `owns`) thì trả `blocked`, không cố vá.
3. `request.schema.json` khai báo `last_failure` là trường tùy chọn trong `context`.

### 2.3 Security review lens (`01-security-review.yaml`)

**Thiết kế:** thêm một lần review toàn nhánh thứ hai, chuyên về bảo mật, chạy trong `quality::verify` ngay sau integrated review. Nó dùng lại hàm `quality::review` với tham số scope.

- Plan: `quality.security_review: bool` (mặc định `false`). Thêm vào `plan.schema.json`, `planner-output.schema.json`, `plan.rs::Quality` và `contract::validate_plan`. Planner chỉ bật khi người dùng yêu cầu.
- Request: `review_scope` đổi từ `const: "integrated"` thành `enum: ["integrated","security"]`. Task giả là `__security__`, acceptance duy nhất là `AC-SECURITY`, `owns` là các file đổi trong `base..head`.
- Prompt `specs/prompts/review-security.md`, chọn lọc từ `security-reviewer.md` của ECC và đặt trong khung của agengo (độ tin cậy trên 80%, một finding cho mỗi nguyên nhân gốc, xử lý nội dung repo như dữ liệu):
  - command injection, SQL injection, path traversal hoặc symlink, SSRF;
  - secret trong code hoặc log, deserialization không an toàn;
  - thiếu kiểm tra authn/authz, dùng crypto sai, race condition trên state hoặc tiền;
  - lỗi bị nuốt mất làm bỏ qua một kiểm tra bảo mật.

  Thang severity: lỗ hổng khai thác được là `critical`; khai thác được trên một nhánh chạy hợp lý là `high`; thiếu hardening là `medium`; còn lại `low`. Chỉ xét code thay đổi, hoặc code cũ mà thay đổi làm cho chạm tới được.
- `specs/roles.yaml`: thêm `review.security_prompt`. `adapter.rs` nối prompt này khi `review_scope == "security"`. `contract::profile` phải chấp nhận khóa mới và vẫn đọc được roles file cũ không có nó. `Engine::new` vá profile đã lưu của run cũ, giống cách đang làm với `verify`.
- Khi thất bại: thêm `failure::SecurityFindings`. `engine::final_steps` tạo decision khuyến nghị **B**: amend plan với task sửa lỗi. Lựa chọn A là chạy lại final checks. Cách này giống `DuplicatesFound`.
- Finding lưu dưới task `__security__`. Lần chạy lại final sẽ gửi `open_findings` cho reviewer để đánh giá lại, giống `__quality__`.

**Câu hỏi mở:** khi `verify_findings: true`, có cho verifier bác bỏ finding bảo mật của whole-branch review không? Đề xuất **không** trong lần này, để giữ thận trọng với bảo mật. Plan ghi rõ điều này thành acceptance.

### 2.4 RED proof cho TDD (`02-red-tests.yaml`)

**Ý tưởng:** ECC chỉ *dặn* agent viết test trước. agengo sẽ *chứng minh* test mới thực sự kiểm tra hành vi mới: test của task phải **fail khi chưa có phần cài đặt**.

- Plan: thêm trường task `red_tests: [path]` (tùy chọn). Mỗi path phải nằm trong `owns`, không trùng nhau, và tuân theo luật path hiện có. Thêm vào schema và planner output. Planner chỉ đặt trường này khi người dùng yêu cầu TDD hoặc test-first.
- Trong `engine::verify_candidate`, sau khi verify trên candidate đã pass:
  1. `base` là `git merge-base <integration tip> <candidate>`. Phần đã làm của các attempt trước chưa được integrate nên không lọt vào base.
  2. `changed` là các file trong `red_tests` khác nhau giữa `base` và candidate, chỉ tính thêm mới hoặc sửa. Nếu rỗng thì trả `VerifyFailed("red_tests were not changed")`.
  3. Tạo worktree RED: checkout `base`, rồi `git checkout <candidate> -- <changed>`. Chạy `setup` và `task.verify` qua một biến thể của `checks` có **ghi nhận lệnh fail đầu tiên thay vì bail** (role `red_verify`).
  4. Nếu mọi lệnh đều pass thì trả `VerifyFailed`: test vẫn pass khi chưa có cài đặt, nên không chứng minh được hành vi mới. Builder nhận lại task cùng `feedback` và `last_failure` của run 2.
  5. Nếu lệnh không khởi động được (`Action`) thì chuyển thành decision như hiện nay, không coi là RED.
  6. Lưu bằng chứng `red_proof = {base, command, exit, output_tail}` và gửi Reviewer qua `context.red_proof`. Prompt review thêm yêu cầu: **lỗi RED phải do thiếu hành vi**, không phải do test viết sai hay lỗi cú pháp. Nếu không đạt thì là finding `high`.
- Áp dụng cho **cả hai** chế độ handoff (`commit` và `worktree`). Chỉ chạy ở bước build verification, không chạy lại ở integration.
- Prompt build: khi có `red_tests`, đặt test vào đúng các path đó; test phải fail trên base và pass khi có cài đặt.

**Rủi ro và giới hạn:**
- Ngôn ngữ biên dịch (Rust, TS): test gọi hàm chưa tồn tại sẽ fail ở bước compile, vẫn được tính là RED. Reviewer xem `red_proof.output_tail` để xác nhận nó fail vì đúng lý do.
- Thời gian verify tăng thêm khoảng một lần `setup` + `verify` cho mỗi task có `red_tests`. Tính năng là opt-in.

## 3. Ước lượng khối lượng

| Run | Số task | Lần gọi agent tối thiểu | File chính |
|---|---|---|---|
| 03 metrics | 3 | 6 build/review + 1 whole-branch | `metrics.rs`, `main.rs`, `tests/system.rs` |
| 04 fix mode | 2 | 4 + 1 | `context.rs`, `prompts/build.md`, `request.schema.json` |
| 01 security | 4 | 8 + 1 | `quality.rs`, `adapter.rs`, `contract.rs`, `engine.rs`, prompt mới |
| 02 red tests | 4 | 8 + 1 | `engine.rs`, `contract.rs`, `context.rs`, `process.rs`, prompts |

Chi phí thực tế xem bằng `agengo metrics <run>`. Sau run 03, lệnh `agengo metrics --all` cho phép so sánh các run.

## 4. P2: phác thảo, chưa viết YAML

Các mục dưới đây nên làm sau khi có số liệu từ 4 run trên.

| Hạng mục | Thiết kế tóm tắt | Task dự kiến |
|---|---|---|
| **Phát hiện stack khi `plan --goal`** (lấy từ `package-manager.js` của ECC) | Khi soạn plan, agengo quét manifest và lockfile (`Cargo.lock`, `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lockb`, `pyproject.toml`/`uv.lock`, `go.mod`), rồi gửi cho Planner `context.repository_profile = {stacks, setup_hints, verify_hints}`. Không đoán: chỉ gợi ý những lệnh suy ra được từ file có thật. | 1) hàm `detect` thuần cùng unit test cho từng lockfile; 2) đưa vào request role `plan`, schema, prompt `plan.md`; 3) docs |
| **Lessons giữa các run** (bản thật của "continuous learning") | `agengo lessons [RUN...] --out FILE` gom finding đã resolve và advisory theo `acceptance_id` hoặc mẫu `location`, xuất markdown để người dùng **duyệt rồi tự commit**. Thêm trường plan `guidelines: [path]`: agengo đọc các file đó tại commit `base` và gửi vào `context.guidelines` cho Builder và Reviewer. Cách này dùng được với mọi adapter, không phụ thuộc CLAUDE.md. | 1) truy vấn và render lessons; 2) lệnh CLI; 3) trường `guidelines` trong plan và request; 4) docs |
| **Claude Code plugin cho agengo** | Thư mục `integrations/claude-code/` gồm `.claude-plugin/plugin.json` và `marketplace.json` (mẫu từ ECC), skill "viết plan agengo hợp lệ" (schema, ví dụ, lỗi thường gặp), và các lệnh `/agengo-plan`, `/agengo-run`, `/agengo-inbox`, `/agengo-respond` gọi CLI. | 1) skill và lệnh; 2) manifest và hướng dẫn cài; 3) test tĩnh: JSON hợp lệ, mọi lệnh trỏ tới subcommand có thật |
| Task docs/codemap tùy chọn (P3) | Mẫu task cuối run cập nhật docs theo diff | chỉ cần ví dụ plan trong `docs/guide.md` |

## 5. Không làm

Bỏ qua các phần sau của ECC:
- skill riêng của từng stack;
- hook tmux, prettier, console.log;
- cấu hình MCP;
- rule cứng 80% coverage;
- session memory hook;
- `/orchestrate` (agengo đã là phiên bản kiểm chứng được của nó);
- `code-reviewer.md` (yếu hơn `specs/prompts/review.md` hiện tại).
