# Tra cứu agengo

Bản dịch tiếng Việt của [docs/reference.md](../reference.md). Bản tiếng Anh là bản chuẩn; khi hai bản khác nhau, theo bản tiếng Anh. Hành vi chính xác của agengo 0.4: định dạng kế hoạch, mọi lệnh CLI, quy trình và trạng thái, cổng chất lượng, số liệu, lưu trữ và dọn dẹp, giao thức adapter. Trang này nói mỗi thứ làm gì, không nói khi nào nên dùng; phần đó ở [hướng dẫn](huong-dan.md).

> **Lưu ý:** mọi output của CLI đều bằng tiếng Anh. Nghĩa các thuật ngữ nằm trong [bảng thuật ngữ](../glossary.md).

**Mục lục:** [Định dạng kế hoạch](#định-dạng-kế-hoạch) · [Lệnh](#lệnh) · [Quy trình và trạng thái](#quy-trình-và-trạng-thái) · [Cổng chất lượng](#cổng-chất-lượng) · [Số liệu](#số-liệu) · [Lưu trữ và dọn dẹp](#lưu-trữ-và-dọn-dẹp) · [Giao thức adapter](#giao-thức-adapter)

## Định dạng kế hoạch

Kế hoạch là YAML hoặc JSON, xác thực theo [specs/plan.schema.json](../../specs/plan.schema.json). agengo từ chối trường lạ, phụ thuộc vòng và đường dẫn ra ngoài repo.

| Trường | Bắt buộc | Ý nghĩa |
|---|---|---|
| `goal` | ✔ | Mục tiêu chung của run |
| `tasks[].id` | ✔ | 1–64 ký tự `A-Z a-z 0-9 _ -`, không trùng |
| `tasks[].goal`, `title` | goal ✔ | Mô tả việc cho agent / tiêu đề ngắn cho người |
| `tasks[].owns` | ✔ | File hoặc thư mục (tương đối với gốc repo) mà Builder được phép sửa. Sửa ngoài phạm vi này sẽ bị chặn. Các việc có `owns` chồng nhau không chạy song song |
| `tasks[].acceptance` | ✔ | Tiêu chí nghiệm thu: chuỗi, hoặc `{id, text}`. Chuỗi được đánh mã `AC-1`, `AC-2`…. Khi có `spec`, dạng object có thể thêm `refs: [FR-1, SC-2]` |
| `tasks[].verify` | ✔ | Danh sách lệnh argv, chạy trên bản build trước khi review và khi tích hợp |
| `tasks[].depends` | | Việc phải tích hợp xong trước |
| `tasks[].setup` | | Lệnh chuẩn bị worktree cho riêng việc này (cộng với `setup` chung) |
| `tasks[].dependency_context`, `related_to` | | Giải thích quan hệ cho agent (`needed_for` / `reason`, `refs`) |
| `setup` | | Lệnh chuẩn bị mọi worktree, ví dụ `[["npm","ci"]]` |
| `integration_verify` | | Lệnh chạy sau mỗi lần tích hợp |
| `final_verify` | ✔ | Lệnh chạy trên nhánh cuối trước khi bàn giao |
| `quality` | | Xem [Cổng chất lượng](#cổng-chất-lượng) |
| `spec` | | `{path, digest, stories}`, do `plan --spec` ghi; xem [Lập kế hoạch từ spec](huong-dan.md#lập-kế-hoạch-từ-spec) |

Lệnh luôn ở dạng argv (`["cmd", "arg"]`), không đi qua shell. Muốn dùng cú pháp shell thì viết `["sh", "-c", "..."]`.

## Lệnh

| Lệnh | Mục đích |
|---|---|
| `spec --idea I` / `spec FILE` | Biến ý tưởng thành spec bằng cách trả lời câu hỏi (`--answer Q-n=…`, `--decision`, `--proceed`, `--approve`, `--depth`, `--json`, `-o`, `--force` để ghi đè file spec có sẵn). Exit `2` khi còn câu hỏi |
| `plan --file F` / `--goal G` / `--from F` / `--spec S` | Xác thực kế hoạch, hoặc nhờ agent soạn (`--brief`, `--format yaml`, `--context`, `--lane single` cho đúng một task vẫn có review độc lập; `--stories` và `--approve-spec MÃ` đi với `--spec`). Exit `2` khi bản nháp từ `--spec` còn câu hỏi |
| `run PLAN [--id ID] [--jobs N\|auto] [--base REV]` | Bắt đầu run. `--jobs` là số task chạy cùng lúc (mặc định 1); `auto` lấy số nhỏ nhất trong: số task kế hoạch cho phép chạy cùng lúc (theo `depends` và `owns`), số lõi của máy và 4, và nói rõ đã chọn bao nhiêu. Không có `--jobs` mà kế hoạch cho phép nhiều hơn thì agengo nói và gợi ý tuỳ chọn; nhiều agent cùng lúc dùng hạn mức của gói nhanh gấp nhiều lần nên mặc định vẫn là 1. Không có `--id` thì kế hoạch nằm trong `.agengo/plans/` có tên file là run ID hợp lệ sẽ đặt tên cho run (`.agengo/plans/p1-admin.yaml` → `p1-admin`); nếu không agengo tự sinh, nên chạy lại một `plan.yaml` dùng lại vẫn được. Nếu run đó hoặc nhánh `agengo/<id>` đã có, hãy truyền `--id` (hoặc `agengo resume <id>`). Trước khi agent nào chạy, lệnh in ra agent, cách đăng nhập, chế độ bàn giao, số job, các giới hạn và timeout. Các tuỳ chọn khác: `--review-limit` (mặc định 3), `--gate-limit` (mặc định 2), `--timeout` giây cho mỗi lượt agent (mặc định 900), `--builder-handoff worktree\|commit`, `--agent`, `--roles`, `--await-approval`, `--budget USD` (ngừng bắt đầu task mới khi chi phí các agent đã báo đạt mức này; các lượt đang chạy vẫn chạy nốt nên tổng có thể vượt, lượt không báo chi phí không được tính, và run thoát với mã 2 kèm danh sách task chưa bắt đầu) và `--estimate` (in khoảng chi phí từ các run trước trong chính repo này rồi thoát, không bắt đầu run; xem [Ước tính chi phí](#ước-tính-chi-phí)) |
| `resume ID [--agent A] [--budget USD]` | Tiếp tục hoặc phục hồi run. `--budget` đặt hoặc nâng mức chi phí của run. `--agent` tiếp tục run bằng agent khác (`claude`, `codex`, `agy` hoặc đường dẫn adapter tuỳ biến) và lưu lựa chọn đó, dùng khi agent ban đầu không còn dùng được. Không có cờ thì run giữ agent của nó, và lệnh báo nếu agent đó chưa được cài |
| `resume ID --task T` / `pause ID --task T` | Bỏ tạm dừng / tạm dừng một việc |
| `status ID [--json]` | Kế hoạch, trạng thái việc, yêu cầu, bằng chứng (`--json` có đủ request/result của từng lượt). Khi run đang ở trạng thái `running` mà không còn tiến trình agengo nào điều khiển (coordinator bị tắt hoặc máy khởi động lại), lệnh báo rõ điều đó, liệt kê các lượt còn đánh dấu active là bị treo, và in `agengo resume ID`; `--json` thêm `driven` và `resume_command`. Chỉ đọc: không bao giờ tự resume run |
| `status ID --watch [--interval GIÂY]` | In lại trạng thái, số lượt và chi phí đến lúc đó mỗi 10 giây (hoặc GIÂY). Dừng khi run đã bàn giao hoặc thất bại, có yêu cầu chờ bạn, không còn tiến trình agengo nào điều khiển run, hoặc khi nhấn Ctrl+C. Chỉ đọc |
| `go [Ý TƯỞNG]` | Xem repo đang ở bước nào (chưa có spec, spec chưa duyệt, đã duyệt chưa có plan, plan chưa chạy, đang có run) rồi làm hoặc in đúng bước kế tiếp, dừng ở mỗi cổng duyệt. Không tự duyệt, tự chạy hay merge |
| `inbox ID [--json] [--next]` | Các yêu cầu đang chờ, kèm lệnh trả lời, và `agengo resume ID` khi run `running` không còn tiến trình agengo nào điều khiển |
| `respond ID Y-xx --choice A\|B\|C\|approve\|reject --note N [--plan F]` | Trả lời yêu cầu; tuỳ chọn nào dùng cho loại yêu cầu nào nằm ở [Trả lời yêu cầu](huong-dan.md#trả-lời-yêu-cầu) |
| `resolve ID T --note N` | Ghi hướng xử lý và mở lại việc đang bị chặn |
| `amend ID PLAN --note N` | Duyệt bản kế hoạch mới (chỉ được đổi các việc chưa bắt đầu hoặc đang bị chặn) |
| `metrics ID [--json]` | Thời gian, token và chi phí theo vai trò, theo đầu việc và tổng; số lượt làm lại; số liệu độ tin cậy (xem [Số liệu](#số-liệu)) |
| `metrics --all [--json]` | Mỗi run trong cơ sở dữ liệu trạng thái một dòng, thêm một dòng tổng hợp và các dòng theo model (xem [Số liệu](#số-liệu)) |
| `clean ID` | Xoá worktree của run. Với run đã bàn giao thì xoá cả các ref tạm |
| `init [--no-agents-md] [--git-init] [--skip-checks] [--json] [--verbose]` | Kiểm tra điều kiện trước: dừng khi chưa có git (kèm lệnh cài theo hệ điều hành), git cũ hơn 2.31, thư mục chưa là repo git (`--git-init`, hoặc trả lời `y` trên terminal, sẽ chạy `git init`) hoặc repo là bare; cảnh báo Windows gốc, repo WSL2 nằm trên `/mnt/c`, git là bản Windows, thiếu git identity, chưa có commit, thiếu Python hoặc Python giả của Store. `--skip-checks` bỏ qua các điểm dừng có thể xử lý được và ẩn cảnh báo. `--json` in một đối tượng (`ok`, `findings` có `level` và `code` ổn định, `changes`, `next_steps`) và không bao giờ hỏi. Trên terminal, sau báo cáo, `init` hỏi có/không cho hai việc, không bao giờ làm im lặng và không hỏi khi có `--json`: commit đầu tiên khi repo chưa có commit (bỏ qua khi git chưa có danh tính hoặc có file trông như bí mật như `.env`, `*.pem`), và trên Linux/WSL2 là cài công cụ sandbox bằng `agengo setup --apply`. `init` không đề nghị `git init` ở thư mục home hoặc `/`. Sau đó cài skill agengo cho Claude Code (`.claude/skills/agengo/`) và Codex (`.agents/skills/agengo/`), thêm một mục vào `AGENTS.md`, để agent trong repo biết khi nào giao việc cho agengo, và tạo `.agengo/principles.md` cùng thư mục `.agengo/plans/` |
| `doctor [--verbose]` | Kiểm tra git (2.31+, danh tính), repo đã có commit và cây làm việc sạch, đã chạy `init`, các agent lập trình nào đã cài (Claude Code, Codex, Antigravity), lệnh sẽ dùng agent nào, và Claude Code đã đăng nhập khi nó là agent đó. Thoát với mã 1 nếu một lần chạy sẽ thất bại |
| `agent check [TÊN]` | Yêu cầu agent (đang được chọn, hoặc TÊN) ghi một tệp và chạy `git --version` trong một repo tạm, đúng đường đi của một run, rồi nói rõ nó không làm được việc nào trong ba việc: trả lời đúng định dạng, ghi tệp, chạy lệnh, kèm cách sửa. Tốn một yêu cầu ngắn. Mã thoát 1 nếu có việc thất bại. Agent thử nghiệm (`agy`) chưa qua kiểm tra sẽ bị `run` cảnh báo. |
| `agent` / `agent use TÊN` | Liệt kê các agent lập trình đã cài và agent các lệnh sẽ dùng, hoặc chọn một agent cho repo này trong `.agengo/config.yaml` (`agent: TÊN`). `agent use auto` bỏ lựa chọn. Xem [Chọn agent](#chọn-agent) |
| `config` / `config set KHÓA GIÁ_TRỊ` / `config unset KHÓA` | Xem cài đặt của repo, hoặc đổi một mục trong `.agengo/config.yaml`. Khóa: `agent`, `think.model`, `think.effort`, `build.model`, `build.effort` (`low`, `medium`, `high`, `max`), và `think.models.AGENT` / `build.models.AGENT`. Giá trị làm file không hợp lệ bị từ chối và không ghi gì; chú thích trong file không được giữ. Xem [Model và effort](#model-và-effort) |
| `roles [--file F]` | Kiểm tra bộ vai trò và prompt tuỳ chỉnh |

`-C <dir>` (`--repo`) chọn repo, mặc định là thư mục hiện tại.

## Quy trình và trạng thái

```
pending → building → [verifying] → ready_review → reviewing → passed → integrated
              ↘──────────────── blocked (chờ người) ───────────────↙
```

1. **Build.** Builder làm việc trong worktree mới, trên nhánh `agengo-work/<run>/<task>/<attempt>`. Có hai chế độ bàn giao:
   - `worktree` (mặc định với Claude Code và Codex): Builder chỉ sửa file. agengo tự ghi lại thay đổi thành commit và ghim nó tại `refs/agengo/builds/...`.
   - `commit` (mặc định với adapter tuỳ biến hoặc `--agent agy`): Builder tự commit lên nhánh được giao.
2. **Kiểm tra bản build.** `setup` và `verify` của việc chạy trên commit ứng viên, trong worktree sạch. Reviewer chỉ nhận commit đã đạt bước này.
3. **Review.** Reviewer phải trả lời đúng SHA được giao. Nếu yêu cầu sửa, các finding (`F-01`…) được chuyển cho Builder ở lượt sau. Mỗi finding có mức độ nghiêm trọng: `critical` và `high` chặn task, còn `medium` và `low` được ghi với trạng thái `advisory` trong `status --json` và không gửi lại cho Builder. Review vẫn có thể pass khi có finding advisory. Quá `--review-limit` lượt thì run hỏi ý bạn; một tiêu chí bị chặn lần thứ hai, hoặc một finding có nguyên nhân không phải `product`, thì hỏi sớm hơn. Các yêu cầu nêu tên tiêu chí nghiệm thu còn cho chọn C, một ngoại lệ (waiver): lý do được lưu trong danh sách `waivers` của `status --json`, các finding đang mở của tiêu chí đó thành `waived`, và task được review lại với các tiêu chí trong `context.waived`. Với `mode: delegate` trong `.agengo/frame.yaml` (mặc định `supervise`; `limits.amends_per_task` mặc định 2), agent có thể trả lời các quyết định bằng `respond … --choice A|B --by conductor`; agengo từ chối duyệt, hành động, lựa chọn C, và kế hoạch thay thế đổi liên kết spec, bỏ tiêu chí nghiệm thu, mở rộng quyền sở hữu file hoặc vượt giới hạn. Các câu trả lời này bắt đầu bằng `[conductor]` và được liệt kê trong `decision_log` của `status --json`.
4. **Tích hợp.** agengo chạy `merge --no-ff` vào `agengo/<run>`, rồi chạy `verify` của việc và `integration_verify`. Lỗi tích hợp được giao lại cho Builder; quá `--gate-limit` lần thì hỏi ý bạn.
5. **Kiểm tra cuối.** Chạy `setup`, `final_verify`, các lệnh `quality.checks`, cổng trùng lặp và review toàn nhánh (nếu bật). Đạt thì bàn giao và dọn worktree.

Mọi trạng thái nằm trong SQLite. Bị ngắt ở bất kỳ bước nào, kể cả giữa lúc tích hợp, thì `resume` chạy tiếp từ đúng chỗ đó. Mỗi run chỉ có một coordinator chạy tại một thời điểm, nhờ khoá file.

## Cổng chất lượng

```yaml
quality:
  python_duplicates: warn   # off | warn (mặc định) | block
  ignore_paths: [vendor]    # bỏ qua khi tìm trùng lặp
  checks: [["ruff", "check", "."]]   # lệnh bổ sung ở bước kiểm tra cuối
  review: false             # true: thêm một lượt review toàn nhánh
  verify_findings: false    # true: thử bác bỏ các finding chặn trước khi trả về Builder
```

**Kiểm chứng finding** (`verify_findings: true`). Khi Reviewer yêu cầu sửa, một agent kiểm chứng (vai trò `verify`) mở đúng commit đó và cố chứng minh từng finding `critical` hoặc `high` mới là sai. Finding chỉ được gỡ khi bị bác bỏ với độ tin cậy từ 0.8 trở lên; khi đó nó được lưu ở trạng thái `advisory` kèm đối tượng `refuted` (`confidence`, `reasoning`). Kết luận không chắc chắn, thiếu kết luận, hoặc agent kiểm chứng gặp lỗi thì finding vẫn chặn. Nếu mọi finding chặn đều bị bác bỏ và không còn finding cũ nào mở, lượt review được tính là pass: task không quay lại Builder và không tốn một lượt `--review-limit`. Review toàn nhánh cũng áp dụng như vậy. Token và chi phí của agent kiểm chứng được cộng vào lượt review, còn các kết luận nằm trong `result.verification` của lượt đó.

**Trùng lặp Python** so sánh dấu vân tay cú pháp (tree-sitter) của các hàm. Tên tham số và biến cục bộ được chuẩn hoá, nên chép một hàm rồi đổi tên biến vẫn bị phát hiện. Các hàm chỉ gán giá trị vào thuộc tính (kiểu boilerplate `self.x = x` trong `__init__`) được bỏ qua. Chỉ trùng lặp mới, hoặc làm tăng số bản sao so với `base`, mới bị tính.
- `warn`: ghi kết quả vào lượt `quality_duplicates` và vẫn bàn giao, kèm câu cảnh báo.
- `block`: kiểm tra ở **mỗi lần tích hợp**, nên việc nào tạo ra trùng lặp thì Builder của việc đó phải sửa. Ở bước kiểm tra cuối, phát hiện trùng lặp sẽ chặn bàn giao.
- Giá trị `true`/`false` từ kế hoạch 0.2.x vẫn được nhận, tương đương `block`/`off`.

## Số liệu

`agengo report ID` (thêm `--json`) liệt kê từng tiêu chí nghiệm thu của run và bằng chứng chứng minh nó. Tiêu chí có thể mang `check`: một lệnh trong `verify` của task, hoặc `manual`. Trạng thái là `machine_proven` khi lệnh đó đã pass do agengo chạy và task đã tích hợp, `manual_pending` với `manual`, `waived` khi bạn chấp nhận bằng lựa chọn C, và `unproven` trong các trường hợp còn lại (kể cả tiêu chí không có `check`). Khi run có spec với `done_when`, mỗi câu được liệt kê cùng trạng thái yếu nhất của các tiêu chí kiểm các success criteria của nó. Lệnh cũng cảnh báo tiêu chí không có `check` và các tiêu chí của một task dùng chung một lệnh. Các quyết định của điều phối viên được liệt kê sau cùng. Lệnh chỉ đọc cơ sở dữ liệu trạng thái.

`agengo metrics ID` báo cáo một run; `agengo metrics --all` báo cáo mọi run trong cơ sở dữ liệu trạng thái. Cả hai chỉ đọc cơ sở dữ liệu trạng thái, không gọi agent nào. Thêm `--json` để lấy toàn bộ tài liệu JSON. Output dạng chữ in cùng các số liệu đó; với `metrics ID`, khối `[RELIABILITY]` nằm sau các dòng usage. Tỉ lệ nào bị lược khỏi JSON thì được in là `n/a`.

`metrics ID --json` có các khoá `run_id`, `roles` (thời gian, số lượt và usage theo vai trò), `tasks` (số lượt build và review cùng usage theo đầu việc), `role_models` (usage theo vai trò và model: tiền đi đâu), `usage_total`, `additional_task_attempts` (số lượt build và review vượt quá lượt đầu tiên, theo từng đầu việc và vai trò), `parallelism` và `reliability`.

`parallelism` là `{"agent_ms", "wall_ms", "factor"}`: tổng thời gian của mọi lượt build, review và verify cộng lại, thời gian thực từ lượt đầu bắt đầu đến lượt cuối kết thúc, và tỷ lệ giữa hai số. 1,0 nghĩa là chạy lần lượt từng việc; `--jobs 3` chỉ tiến gần 3,0 khi plan có các đầu việc chạy được cùng lúc. Khoá này bị **lược** (`null`) với run ghi trước khi agengo lưu thời điểm kết thúc của từng lượt. `roles[].turns` và `role_models` xuất hiện khi agent báo `turns` (Claude Code có) hoặc usage theo model (Claude Code có, qua `modelUsage`).

### Ước tính chi phí

`agengo run PLAN --estimate` in một khoảng cho plan dựa trên chi phí các run trước **trong chính repo này**: trung vị, cùng giá trị nhỏ nhất và lớn nhất (hoặc, từ tám task trở lên, các tứ phân vị) của chi phí agent đã báo cho từng task đã tích hợp, nhân với số task của plan mới, và tương tự theo từng tiêu chí nghiệm thu. Lệnh chỉ đọc chi phí đã được báo, không bao giờ dùng bảng giá. Chưa có run nào thì nó nói "No cost history in this repository yet" và không in con số. Một vòng review gửi task quay lại thêm khoảng một lượt build và một lượt review của task đó; chi phí soạn spec và plan không tính. Đây là một khoảng từ lịch sử của chính bạn, không phải cam kết.

### Object `reliability`

Ở đây chỉ tính các lượt build và review của đầu việc: lượt có vai trò `build` hoặc `review` và gắn với một đầu việc. Lượt đầu tiên của một đầu việc là lượt được ghi sớm nhất. Một lượt review **có kết luận** khi agengo ghi nó là `pass` hoặc `changes_requested`. Lượt review không có kết luận (còn `active`, hoặc kết thúc ở `blocked`, `error`, `interrupted`, `superseded`) không được tính, nên một lượt review bị ngắt hay bị lỗi không bị coi là trượt lượt review đầu, cũng không tính là một vòng review. Lượt review có mọi finding chặn đều bị bước kiểm chứng finding bác bỏ được ghi là `pass`.

| Khoá | Ý nghĩa |
|---|---|
| `tasks_reviewed` | Số đầu việc có ít nhất một lượt review có kết luận |
| `first_review_pass` | Số đầu việc có kết luận review đầu tiên là `pass` |
| `first_review_pass_rate` | `first_review_pass / tasks_reviewed`, từ 0 đến 1. **Bị lược** khi `tasks_reviewed` bằng 0 |
| `review_rounds` | `{"mean", "max"}`: số lượt review có kết luận của mỗi đầu việc đã review, lấy trung bình trên `tasks_reviewed`, và số lớn nhất. **Bị lược** khi `tasks_reviewed` bằng 0 |
| `build_attempts` | Số lượt build của mọi đầu việc, ở bất kỳ trạng thái nào, kể cả lượt đang chạy |
| `integrated_tasks` | Số đầu việc đã gộp vào `agengo/<run-id>` |
| `build_attempts_per_integrated_task` | `build_attempts / integrated_tasks`. **Bị lược** khi `integrated_tasks` bằng 0 |
| `gate_failures` | Tổng, trên các đầu việc, số lần tích hợp thất bại được tính vào `--gate-limit`. Lần thất bại cần một `action` (thiếu điều kiện tiên quyết) không được tính |
| `review_failures` | Tổng, trên các đầu việc, số lượt review `changes_requested` được tính vào `--review-limit` |
| `findings.total` | Số finding review đã ghi trong run |
| `findings.by_state` | Số finding theo trạng thái: `open`, `advisory`, `resolved`, `superseded`. Trạng thái không có finding nào thì không xuất hiện |
| `findings.by_severity` | Số finding theo mức độ: `critical`, `high`, `medium`, `low`. Finding được lưu không có mức độ tính là `high`, giống mặc định agengo dùng để quyết định finding có chặn hay không. Mức độ không có finding nào thì không xuất hiện |
| `findings.by_cause` | Số finding theo nguyên nhân: `product`, `measure_wrong`, `requirement_wrong`, `infeasible`, `env`. Finding được lưu không có nguyên nhân tính là `product`. Nguyên nhân không có finding nào thì không xuất hiện |
| `by_model` | Mỗi model đã báo [usage](#số-liệu-token-và-chi-phí-tuỳ-chọn) một mục, sắp theo model; xem bên dưới |

`gate_failures` và `review_failures` là các bộ đếm theo đầu việc mà các giới hạn sử dụng. agengo đặt lại bộ đếm của một đầu việc về 0 khi mở lại đầu việc đó qua `resolve`, `respond` (lựa chọn A) hoặc `amend`, nên chúng đếm số lần thất bại kể từ lần mở lại gần nhất, không phải trong toàn bộ lịch sử của đầu việc.

Mỗi mục của `by_model`:

| Khoá | Ý nghĩa |
|---|---|
| `model` | `model` mà lượt chạy báo trong usage; là `null` khi usage không có model |
| `attempts` | Số lượt thuộc mọi vai trò trong run đã báo usage với model này |
| `cost_usd` | Tổng `cost_usd` của các lượt đó. **Bị lược** khi không lượt nào báo chi phí |
| `tasks_first_built` | Số đầu việc có lượt build đầu tiên báo model này |
| `tasks_reviewed` | Trong các đầu việc đó, số đầu việc có ít nhất một lượt review đã kết thúc |
| `first_review_pass` | Trong các đầu việc đó, số đầu việc có lượt review đã kết thúc đầu tiên là `pass` |
| `first_review_pass_rate` | `first_review_pass / tasks_reviewed`. **Bị lược** khi `tasks_reviewed` bằng 0 |

`tasks_first_built`, `tasks_reviewed`, `first_review_pass` và tỉ lệ chỉ ghi công mỗi đầu việc cho model của lượt build đầu tiên, kể cả khi lượt build sau dùng model khác. Đầu việc có lượt build đầu tiên không báo model (hoặc không báo usage) được ghi cho mục `"model": null` nếu có, nếu không thì không ghi cho model nào. `attempts` và `cost_usd` đếm mọi lượt của model, kể cả lượt làm lại.

### `metrics --all`

`metrics --all --json` trả về `{"runs": [...], "combined": {...}, "by_model": [...]}`. Các run được liệt kê theo thứ tự tạo.

| Khoá | Ý nghĩa |
|---|---|
| `runs[].run_id` · `runs[].state` | ID và trạng thái của run |
| `runs[].tasks` | Số đầu việc trong phiên bản kế hoạch hiện tại của run |
| `runs[].agent_attempts` | Số lượt build và review của đầu việc (tổng `agent_attempts` trong các dòng `tasks` của run) |
| `runs[].tasks_reviewed` · `first_review_pass` · `first_review_pass_rate` · `gate_failures` | Như trong object `reliability` của run, kể cả khi tỉ lệ bị lược |
| `runs[].cost_usd` | Tổng chi phí đã báo của run (`usage_total.cost_usd`). **Bị lược** khi không lượt nào báo chi phí |
| `combined.runs` | Số run |
| `combined.tasks` · `agent_attempts` · `tasks_reviewed` · `first_review_pass` · `gate_failures` · `cost_usd` | Tổng của các dòng run. `cost_usd` **bị lược** khi không run nào có chi phí |
| `combined.first_review_pass_rate` | `combined.first_review_pass / combined.tasks_reviewed`, không phải trung bình tỉ lệ của các run. **Bị lược** khi `combined.tasks_reviewed` bằng 0 |
| `by_model[]` | Các mục `by_model` của các run, gộp theo model: `model`, `runs` (số run mà model đã báo usage), và tổng của `attempts`, `cost_usd` (**bị lược** khi không run nào báo chi phí cho model), `tasks_first_built`, `tasks_reviewed` và `first_review_pass`. `first_review_pass_rate` được tính từ các tổng và **bị lược** khi `tasks_reviewed` bằng 0 |

Các số liệu này chỉ so sánh được agent và model trong chừng mực các run cho phép: đầu việc khác nhau về kích thước và độ khó, nên hãy so sánh model trên các kế hoạch tương tự.

## Lưu trữ và dọn dẹp

| Dữ liệu | Vị trí |
|---|---|
| Nguyên tắc dự án, spec và kế hoạch | `.agengo/principles.md`, `.agengo/spec.yaml`, `.agengo/plans/<run-id>.yaml`. Hãy commit; chúng ghi lại những gì đã quyết và đã lên kế hoạch |
| Trạng thái, bằng chứng | `.git/agengo/state.sqlite3` (dùng chung giữa các worktree của repo) |
| Worktree của agent | `~/.cache/agengo/worktrees/<repo>-<id>/<run>/<bước>/<lượt>`. Thứ tự ưu tiên: `$AGENGO_WORKTREES`, rồi `$XDG_CACHE_HOME/agengo/worktrees`, rồi trên Windows là `%LOCALAPPDATA%\agengo\worktrees`. Vị trí được chọn lần đầu sẽ ghi vào `.git/agengo/worktree-root` |
| Nhánh kết quả | `refs/heads/agengo/<run>` |
| Ref tạm | `refs/heads/agengo-work/<run>/…`, `refs/agengo/builds/<run>/…` |

Worktree nằm **ngoài `.git`**, vì Claude Code từ chối ghi file dưới thư mục `.git/`. Worktree của từng bước được xoá ngay khi bước đó xong. Riêng worktree của Builder bị chặn được giữ lại để bạn xem. Khi bàn giao, agengo xoá mọi worktree và ref tạm của run. `agengo clean ID` dọn thủ công. Với run chưa bàn giao, lệnh này giữ lại các ref tạm vì commit của các việc dở dang vẫn cần chúng.

## Giao thức adapter

Với `--agent <exe>`, mỗi lượt agengo chạy `<exe>` một lần. Thư mục làm việc là worktree được giao. Yêu cầu là một JSON gửi qua **stdin**, theo [specs/request.schema.json](../../specs/request.schema.json). Adapter in đúng một JSON ra **stdout**, theo [specs/outcome.schema.json](../../specs/outcome.schema.json) (vai trò `plan` theo [specs/planner-output.schema.json](../../specs/planner-output.schema.json), vai trò `specify` theo [specs/specify-output.schema.json](../../specs/specify-output.schema.json)). Biến môi trường được kế thừa từ agengo. Trên Windows, adapter phải là file `.exe`, `.cmd` hoặc `.bat`; muốn dùng script thì bọc nó trong một file `.cmd` (ví dụ `@python "%~dp0adapter.py" %*`). Tên không kèm đường dẫn được tìm trên `PATH` theo `PATHEXT`, các lệnh trong `verify` và `setup` cũng vậy, nên `["npm", "test"]` sẽ chạy `npm.cmd`.

Yêu cầu `specify` gồm `idea`, `spec` (các phần hiện tại, `null` ở vòng 1), `answers` (`id`, `question`, `answer`), `round` và `finalize`; nó chạy ở thư mục gốc của repo.

Các trường chính của yêu cầu: `role` (`plan`/`specify`/`build`/`review`/`verify`), `run_id`, `attempt_id`, `plan_revision`, `task` (id, goal, owns, acceptance, verify…), `head`, `base`, `integration_sha`, `worktree`, `builder_handoff`, `merge_parent` (khi có), `feedback`, `decisions`, `context` (`acceptance`, `decisions`, `open_findings`, `waived` (khi bạn đã cho ngoại lệ tiêu chí của task), và `spec` khi kế hoạch có spec) và `relationships`. Yêu cầu `plan` soạn bằng `--spec` có thêm `spec`, tức phần spec cần lập kế hoạch.

Kết quả:

```json
{"status": "done", "head": "<sha>", "summary": "…", "blocker": null,
 "findings": [], "finding_resolutions": [], "resolved_conflicts": []}
```

- Builder, chế độ `commit`: `done` cùng SHA HEAD mới (worktree phải sạch, nhánh không đổi). Chế độ `worktree`: `ready` cùng `head` là commit xuất phát, và không được động vào index.
- Reviewer: `pass` hoặc `changes_requested`, `head` phải là SHA được giao. Finding mới ghi vào `findings` với `acceptance_id`, `severity` (`critical`, `high`, `medium` hoặc `low`; mặc định `high` nếu bỏ trống) và `cause` (`product`, `measure_wrong`, `requirement_wrong`, `infeasible` hoặc `env`; mặc định `product` nếu bỏ trống). `pass` chỉ cho phép finding mới mức `medium`/`low`, còn `changes_requested` cần ít nhất một finding `critical` hoặc `high`, mới hoặc còn mở. Finding cũ trả lời qua `finding_resolutions`.
- Agent kiểm chứng (chỉ khi `quality.verify_findings: true`): yêu cầu là yêu cầu review với `role` là `verify` và thêm danh sách `findings` chứa các finding chặn của Reviewer, mỗi finding có `finding` là vị trí của nó trong kết quả của Reviewer. Adapter trả về `{"verdicts": [{"finding": 0, "refuted": true, "confidence": 0.9, "reasoning": "…"}]}` theo [specs/verification.schema.json](../../specs/verification.schema.json), có thể kèm `usage`, và không được sửa worktree.
- Mọi vai trò trừ agent kiểm chứng đều có thể trả về `blocked` cùng `blocker` (`action`/`decision`/`information`). agengo sẽ chuyển nó thành yêu cầu `Y-xx`.
- Thoát với mã khác 0, in ra dữ liệu không phải JSON, hoặc quá `--timeout` đều được coi là sự cố. Việc đó bị chặn và sinh yêu cầu `decision`.
- agengo kiểm tra kết quả ngay khi nhận: `status`, `blocker.kind`, `blocker.recommended_choice` và `finding_resolutions[].status` phải là một trong các giá trị đã liệt kê, `summary` phải là chuỗi không rỗng, và mọi trường phải đúng kiểu trong schema. Kết quả vi phạm được coi là sự cố, với thông báo nêu rõ trường sai, ví dụ `invalid agent reply: unknown variant "finished"`. Danh sách bị thiếu được coi là rỗng, trường lạ bị bỏ qua nên adapter có thể thêm dữ liệu riêng. Nếu kết quả có lặp lại `attempt_id`, `run_id`, `plan_revision` hoặc `task_id` thì phải khớp với request.

Ví dụ adapter đầy đủ: [`tests/support/mod.rs`](../../tests/support/mod.rs) (hàm `adapter`).

### Số liệu token và chi phí (tuỳ chọn)

Adapter có thể thêm một object `usage` ở cấp ngoài cùng của kết quả, bên cạnh `status`, theo [specs/usage.schema.json](../../specs/usage.schema.json). agengo lưu số liệu này cho từng lượt, hiển thị trong `status --json` và cộng dồn trong `agengo metrics` theo vai trò, theo đầu việc và cho cả run. Trường `model` được báo là căn cứ để nhóm [số liệu độ tin cậy](#số-liệu) theo model.

```json
{"status": "done", "head": "<sha>", "summary": "…", "blocker": null,
 "findings": [], "finding_resolutions": [], "resolved_conflicts": [],
 "usage": {"input_tokens": 1200, "output_tokens": 300, "cache_read_tokens": 0,
           "cache_write_tokens": 0, "cost_usd": 0.012, "model": "my-model"}}
```

- Mọi trường đều không bắt buộc. Trường sai kiểu hoặc âm bị bỏ qua; lượt chạy không bao giờ thất bại chỉ vì số liệu này.
- `input_tokens` là phần input **không** đọc từ cache.
- agengo không tự tính giá. Nếu biết chi phí, adapter tự điền `cost_usd`.
- Lượt không báo `usage` được ghi là "chưa có số liệu", không phải 0. Lượt bị huỷ vì quá thời gian không có số liệu.
- `turns` (số nguyên, tuỳ chọn) là số lượt model mà attempt đã dùng.
- Với Claude Code, agengo tự đọc `usage`, `total_cost_usd`, `num_turns` và `modelUsage` từ JSON của `claude -p`. Một lần gọi có thể dùng nhiều model (model phụ nhỏ bên cạnh model chính): `model` của attempt là model tốn nhiều nhất, còn token và chi phí của từng model được giữ cho `role_models`.

Ánh xạ từ các nhà cung cấp phổ biến (tên trường theo API của từng bên):

| Trường agengo | Anthropic API | OpenAI Chat Completions | OpenAI Responses | Gemini (`usageMetadata`) | Ollama |
|---|---|---|---|---|---|
| `input_tokens` | `input_tokens` | `prompt_tokens − prompt_tokens_details.cached_tokens` | `input_tokens − input_tokens_details.cached_tokens` | `promptTokenCount − cachedContentTokenCount` | `prompt_eval_count` |
| `output_tokens` | `output_tokens` | `completion_tokens` | `output_tokens` | `candidatesTokenCount + thoughtsTokenCount` | `eval_count` |
| `cache_read_tokens` | `cache_read_input_tokens` | `prompt_tokens_details.cached_tokens` | `input_tokens_details.cached_tokens` | `cachedContentTokenCount` | — |
| `cache_write_tokens` | `cache_creation_input_tokens` | — | — | — | — |

Nếu agent của bạn gọi model nhiều lần trong một lượt, hãy cộng dồn trước khi trả về.


### Chọn agent

agengo không cố định agent khi cài đặt. Mỗi lệnh khởi chạy agent (`spec`, `plan`, `run`) chọn theo thứ tự:

1. `--agent TÊN` (`claude`, `codex`, `agy` hoặc đường dẫn adapter tuỳ biến).
2. Biến môi trường `AGENGO_AGENT`, cùng các giá trị đó.
3. `agent: TÊN` trong `.agengo/config.yaml`, do `agengo agent use TÊN` ghi. `auto`, hoặc không có giá trị, thì chuyển sang bước sau.
4. Agent đang chạy lệnh, nếu đã cài: trong Claude Code (có `CLAUDECODE` hoặc `AI_AGENT=claude-code…`) là `claude`, trong Codex (có `CODEX_THREAD_ID` hoặc `CODEX_CI`) là `codex`. Có cả hai dấu hiệu thì agengo không đoán. Một dòng ghi chú cho biết đã dùng cái nào. Antigravity chưa nhận diện theo cách này.
5. Agent duy nhất đã cài: trong `claude`, `codex` và `agy`, cái có chương trình trên `PATH`. Một dòng ghi chú cho biết đã dùng cái nào, trừ Claude Code.

`agengo init` chạy từ trong Claude Code hoặc Codex chỉ nói lệnh sẽ dùng agent nào, không lưu gì: `.agengo/config.yaml` được commit và dùng chung nên máy của một người không được chọn thay cả nhóm. Dùng `agengo agent use TÊN` để lưu lựa chọn.

Không có agent nào thì agengo nói cần cài gì. **Có nhiều agent, chưa chọn và không có agent chủ** thì agengo không đoán, vì lựa chọn quyết định dùng đăng nhập nào và ai trả tiền: ở terminal nó hỏi một lần và giữ câu trả lời trong `.agengo/config.yaml`; không có terminal (script, hoặc agent gọi agengo) thì nó dừng và in lệnh cần chạy, ví dụ `agengo agent use codex`. Run lưu agent nó bắt đầu bằng; `agengo resume ID --agent TÊN` tiếp tục run bằng agent khác.

### Model và effort

Các vai dùng hai bậc: `think` cho `plan`, `specify`, `review` và `verify`, và `build` cho `build`. Đặt trong `.agengo/config.yaml`; mặc định không đặt gì, nên mỗi agent dùng model mặc định của nó.

```yaml
think: {model: opus, effort: high}
build: {model: sonnet, effort: low}
```

`effort` là `low`, `medium`, `high` hoặc `max`. agengo không biết hay kiểm tra tên model: nó chuyển nguyên cho agent và ghi lại model agent báo về. Để mỗi nền tảng một tên khác, thêm bảng `models:` vào bậc (`think: {model: opus, models: {codex: gpt-5.5}}`); mục của agent đang dùng thắng `model`. Agent không có cờ model hoặc effort thì được ghi chú và dùng cài đặt riêng. Adapter tuỳ biến nhận `tier`, `model` và `effort` trong request khi chúng được đặt. Các lệnh in các bậc đang dùng trước khi agent nào chạy.

### Agent gọi theo tên

`--agent codex` và `--agent agy` chạy các agent dòng lệnh đó bằng đăng nhập riêng của chúng, nên công việc dùng được model của nền tảng bạn đã trả tiền. Danh sách ở [specs/agents.yaml](../../specs/agents.yaml): lệnh, nơi đặt prompt, cờ cho vai chỉ đọc và cho Builder, và vị trí tin nhắn cuối trong đầu ra.

Khác với adapter, các agent này không bị yêu cầu trả JSON ra stdout. agengo gửi hướng dẫn của vai trò, request và schema của kết quả làm prompt, yêu cầu agent kết thúc bằng một object JSON, tìm object JSON cuối cùng trong đầu ra (có hàng rào mã hay lời dẫn quanh nó cũng được) và kiểm tra như mọi kết quả khác. Nếu đầu ra không có object JSON, agengo hỏi thêm một lần; lần hai vẫn thiếu thì báo lỗi. Số liệu `usage` không được đọc, nên các lượt này không báo token hay model.

| Tên | Chạy | Vai chỉ đọc | Builder |
|---|---|---|---|
| `codex` | `codex exec -` (prompt qua stdin) | `--sandbox read-only` (plan, specify); `--sandbox workspace-write` cho review và verify | `--sandbox workspace-write` |
| `agy` (thử nghiệm) | `agy --output-format json -p PROMPT` | mặc định của agy | mặc định của agy |

`agy` ở mức thử nghiệm: cờ lấy từ tài liệu của nó và chưa được thử với một agy đã đăng nhập, và prompt đi qua đối số nên prompt dài hơn 30.000 byte bị từ chối. Codex trên Linux cần `bubblewrap` cho sandbox. Tên không có trong file được hiểu là đường dẫn của adapter tuỳ biến, như trước.

### Sandbox

`--sandbox off|auto|strict` (trên mọi lệnh; hoặc `sandbox:` trong `.agengo/config.yaml`, `--sandbox` thắng) quyết định agengo giam agent đến đâu. Mặc định là `auto`; `--sandbox off` (hoặc `sandbox: off` trong file cấu hình) cho hành vi cũ: agengo không giam gì và truyền nguyên môi trường cho agent.

- `off`: không sandbox từ agengo, môi trường truyền nguyên vẹn.
- `auto`: Bash của Claude Code chạy trong sandbox của nó khi khởi động được (nếu không thì in một ghi chú); agent khác in ghi chú là không có sandbox; agent chỉ nhận một danh sách ngắn biến môi trường.
- `strict`: như `auto`, nhưng sandbox không khởi động được thì dừng lượt đó, và agent mà agengo không đảm bảo được bị từ chối: `agy` (nó lặng lẽ bỏ qua `--sandbox` khi sandbox không có) và adapter tuỳ biến luôn bị từ chối, còn Codex được chấp nhận ở nơi sandbox của nó khởi động được (macOS, Windows, Linux có `bwrap`). Với `agy`, `auto` và `strict` thêm cờ `--sandbox`.

Với Claude Code, Builder, Reviewer và verifier nhận `--settings` có `sandbox.enabled`, `failIfUnavailable`, `allowUnsandboxedCommands: false`, không cho host mạng nào, cùng các luật chặn ở trên. Sandbox cho lệnh shell ghi trong worktree và thư mục tạm; `git commit` vẫn chạy vì ghi vào `.git` chung được phép (`hooks/` và `config` chỉ đọc). Cần `bubblewrap` và `socat` trên Linux và WSL2, dùng Seatbelt trên macOS, không có trên Windows native. Nó chỉ bao Bash: tool Read, Edit, Write theo luật quyền, và đọc được gần cả máy. `agengo doctor` cho biết có dùng được không.

Sandbox của Codex luôn áp dụng cho agent agengo gọi theo tên (`read-only` cho vai chỉ đọc là plan và specify; `workspace-write` cho Builder, Reviewer và verifier vì họ chạy các lệnh kiểm tra như `pytest` cần thư mục tạm ghi được; `.git` chỉ đọc, mạng đóng). Vì `.git` của worktree nằm ngoài workspace, với `--agent codex` agengo mặc định `--builder-handoff worktree` để chính agengo commit.

Ở `auto` và `strict`, agent nhận `PATH`, `HOME`, locale, thư mục tạm, proxy, chứng chỉ, thư mục công cụ phổ biến (`CARGO_HOME`, `GOPATH`…) và biến bắt đầu bằng `CLAUDE`, `CODEX`, `ANTIGRAVITY`, `AGY_`, `ANTHROPIC_`, `OPENAI_`, `GEMINI_`, `XDG_`, `LC_`. Token như `GITHUB_TOKEN`, `AWS_*`, `NPM_TOKEN` không đi qua; thêm tên cần dùng vào `sandbox_env:` trong `.agengo/config.yaml`. Lệnh trong plan (`setup`, `verify`…) cũng nhận danh sách ngắn này ở `auto` và `strict`, không kèm biến API key; thêm thứ chúng cần (ví dụ `NPM_TOKEN`) vào `sandbox_env:`. Trên Linux có `bubblewrap` chúng còn chạy trong sandbox: hệ thống file chỉ đọc, trừ worktree, thư mục Git của nó, `/tmp` tạm, `~/.cargo`, `~/.npm`, `~/.cache`, thư mục cache của công cụ mà file dự án nhắc tới (`~/go/pkg` cho `go.mod`, đọc từ bản checkout của bạn chứ không từ worktree của agent, `~/.local/share/pnpm`, `~/.yarn`, `~/.m2`, `~/.gradle`, `~/.bundle`; chỉ khi thư mục đã tồn tại) và thư mục khai trong `sandbox_write:`; `~/.ssh`, `~/.aws`, `~/.gnupg`, `~/.kube`, `~/.docker`, `~/.azure`, `~/.config/gh`, `~/.config/gcloud`, `~/.netrc`, `~/.git-credentials` bị ẩn; `verify`, `final_verify` và các lệnh kiểm tra khác không có mạng (`setup` vẫn có; `sandbox_check_network: true` cho cả lệnh kiểm tra dùng mạng). Nơi không làm được (macOS, Windows, thiếu `bwrap`) thì `auto` báo một lần và chạy như trước, còn `strict` từ chối chạy chúng.

### Claude Code

Khi không có `--agent`, agengo gọi `claude -p --output-format json --json-schema … --strict-mcp-config` với prompt trong [specs/prompts](../../specs/prompts). Ở chế độ `-p` không có người để duyệt quyền, nên quyền được cấp sẵn theo vai trò:

| Vai trò | Công cụ | Quyền |
|---|---|---|
| plan, specify | Read, Grep, Glob | `default` (chỉ đọc) |
| build | Read, Grep, Glob, Edit, Write, Bash | `acceptEdits` và cho phép `Bash` |
| review | Read, Grep, Glob, Bash | `default` và cho phép `Bash` |

Có thể thay prompt bằng `--roles path/roles.yaml` (xem [specs/roles.yaml](../../specs/roles.yaml); kiểm tra bằng `agengo roles --file ...`).
