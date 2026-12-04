# Kế hoạch triển khai: áp dụng ý tưởng từ everything-claude-code vào agengo

Tài liệu này biến các đề xuất P1/P2 (rút ra từ việc phân tích `WorldFlowAI/everything-claude-code`) thành **plan chạy được bằng chính agengo**. Mỗi file `ecc-*.yaml` trong `.agengo/plans/` là một run độc lập, đặt tên theo run ID của nó (quy ước trong [quy ước đặt tên](../../docs/vi/huong-dan.md#đặt-tên)); chạy lần lượt, merge `agengo/<run-id>` vào `main` rồi mới chạy run tiếp theo.

> Plan viết bằng tiếng Anh vì đó là ngôn ngữ nguồn của repo và của prompt cho agent. Tài liệu thiết kế này viết bằng tiếng Việt.

## 0. Điều kiện tiên quyết

1. Chạy trên nhánh `main` đã có `verify_findings` (PR #9) và reliability metrics (PR #12, từ v0.4.0). Plan `03-reliability-metrics` đã được thực hiện nên đã bị bỏ khỏi thư mục này. agengo lấy `--base` từ commit, không lấy từ working tree, nên hãy commit trước khi chạy.
2. agengo chạy được trên Linux, macOS và Windows (từ v0.4.0).
3. Kiểm tra từng plan trước khi chạy: `agengo plan --file .agengo/plans/ecc-security-review.yaml --brief`.

## 1. Thứ tự chạy và lý do

| # | File | Đề xuất gốc | Vì sao ở vị trí này |
|---|---|---|---|
| 1 | ~~`ecc-fix-mode.yaml`~~ (đã làm, #31 và #32; file plan đã xoá) | P1.3 build-error-resolver | Nhỏ nhất. Phần lớn đã có sẵn: `engine::checks` đưa 1500 ký tự cuối của log lỗi vào `feedback`. Chỉ còn thiếu dữ liệu lỗi có cấu trúc và kỷ luật sửa lỗi trong prompt. |
| 2 | `ecc-security-review.yaml` | P1.1 security-reviewer | Theo đúng mẫu sẵn có của whole-branch review (`review_scope: integrated`). Thêm một lens, không đổi state machine. |
| 3 | `ecc-red-tests.yaml` | P1.2 tdd-guide | Lớn nhất: chạm `verify_candidate` và cả hai chế độ handoff. Để cuối để tận dụng dữ liệu lỗi có cấu trúc của run 2. |

Các run phải chạy **nối tiếp**, vì chúng cùng chạm `src/engine.rs`, `src/contract.rs` và `specs/prompts/*`. Trong mỗi run, các task phụ thuộc nhau theo `depends`. Task nào có `owns` chồng nhau thì agengo tự xếp nối tiếp.

Cấu hình chung cho mọi plan:
- `final_verify`: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (giống CI).
- `integration_verify`: `cargo fmt --check` và clippy, để chặn lỗi format hoặc lint ngay khi merge từng task.
- `quality.review: true` (whole-branch review cho chính thay đổi của agengo) và `python_duplicates: off` (repo Rust).
- `verify` của task chạy **toàn bộ** `cargo test --locked`. Lưu ý: `cargo test <filter>` mà không khớp test nào vẫn trả về exit 0, nên lọc theo tên không chứng minh được gì. Tên test bắt buộc được ghi trong acceptance để Reviewer kiểm tra.

Gợi ý lệnh chạy:

```bash
agengo run .agengo/plans/ecc-security-review.yaml --await-approval   # run ID ecc-security-review, taken from the file name
agengo metrics --all                # so sánh với các run trước (pass@1, số vòng review)
```

## 2. Thiết kế chi tiết

### 2.1 Builder fix mode (đã triển khai: #31, #32; giữ lại làm tài liệu thiết kế)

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

### 2.2 Security review lens (`ecc-security-review.yaml`)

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

### 2.3 RED proof cho TDD (`ecc-red-tests.yaml`)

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
| 04 fix mode | 2 | 4 + 1 | `context.rs`, `prompts/build.md`, `request.schema.json` |
| 01 security | 4 | 8 + 1 | `quality.rs`, `adapter.rs`, `contract.rs`, `engine.rs`, prompt mới |
| 02 red tests | 4 | 8 + 1 | `engine.rs`, `contract.rs`, `context.rs`, `process.rs`, prompts |

Chi phí thực tế xem bằng `agengo metrics <run>`. Lệnh `agengo metrics --all` cho phép so sánh các run.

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
