# Hướng dẫn sử dụng agengo

Bản dịch tiếng Việt của [docs/guide.md](../guide.md). Bản tiếng Anh là bản chuẩn; khi hai bản khác nhau, theo bản tiếng Anh. Phần giới thiệu nằm ở [README.vi.md](../../README.vi.md); các quy tắc agengo không bao giờ nới, bố cục repo và quy ước đặt tên nằm ở [ADN của agengo](adn.md).

> **Lưu ý:** mọi output của CLI (nhãn, thông báo, lỗi) đều bằng tiếng Anh. Xem nghĩa các thuật ngữ trong [bảng thuật ngữ](../glossary.md), có cột tiếng Việt.

**Mục lục:** [Yêu cầu](#yêu-cầu) · [Bắt đầu nhanh](#bắt-đầu-nhanh) · [Làm rõ ý tưởng](#làm-rõ-ý-tưởng) · [Định dạng kế hoạch](#định-dạng-kế-hoạch) · [Lệnh](#lệnh) · [Quy trình và trạng thái](#quy-trình-và-trạng-thái) · [Trả lời yêu cầu](#trả-lời-yêu-cầu) · [Cổng chất lượng](#cổng-chất-lượng) · [Số liệu](#số-liệu) · [Lưu trữ và dọn dẹp](#lưu-trữ-và-dọn-dẹp) · [Giao thức adapter](#giao-thức-adapter) · [Bảo mật](#giới-hạn-bảo-mật) · [Kiểm thử](#kiểm-thử)

## Yêu cầu

- Linux, macOS hoặc Windows 10/11. Trên Windows, Claude Code cần [Git for Windows](https://git-scm.com/downloads/win). Repo có cây thư mục sâu như `node_modules` nên bật `git config --global core.longpaths true` (agengo chỉ bật cho lệnh Git của chính nó, không cho lệnh của agent).
- Rust/Cargo 1.90+ và trình biên dịch C (cho SQLite đóng gói sẵn).
- Git 2.31+ đã cấu hình `user.name` và `user.email`.
- Khi dùng WSL, đặt repo trong thư mục home của Linux thay vì `/tmp`: WSL tự tắt sau một lúc không dùng và có thể xóa `/tmp`, kéo theo trạng thái run trong `.git/agent-flow/`.
- Một trong hai:
  - [Claude Code](https://claude.com/claude-code) trên `PATH`, đã đăng nhập; hoặc
  - Một adapter riêng, truyền vào bằng `--agent <executable>` (xem [Giao thức adapter](#giao-thức-adapter)).

Cài binary build sẵn (Linux và macOS, x64 và arm64; Windows, x64) bằng npm, script shell hoặc script PowerShell, hoặc build từ mã nguồn:

```bash
npm install -g agengo            # Node.js 14.18+; hoặc chạy không cần cài: npx agengo --help
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/nguyentan510/agengo/releases/latest/download/agengo-installer.sh | sh
powershell -ExecutionPolicy ByPass -c "irm https://github.com/nguyentan510/agengo/releases/latest/download/agengo-installer.ps1 | iex"  # Windows
cargo install agengo --locked    # từ crates.io, build từ mã nguồn
cargo install --path . --locked  # từ bản checkout local
agengo --help
```

## Bắt đầu nhanh

1. Viết kế hoạch `.agengo/plans/demo.yaml` (mỗi run một file kế hoạch, đặt tên theo run ID; xem [ADN của agengo](adn.md#đặt-tên)), hoặc nhờ agent soạn bằng `agengo plan --goal "..." --format yaml > .agengo/plans/demo.yaml`. `agengo init` tạo sẵn thư mục `.agengo/plans/`. Nếu mục tiêu mới chỉ là ý tưởng sơ khởi, hãy chốt nó trước bằng `agengo spec` (xem [Làm rõ ý tưởng](#làm-rõ-ý-tưởng)).

```yaml
schema_version: 1
goal: Thêm lệnh chào
tasks:
  - id: greet
    title: Hàm chào
    goal: Add greet(name) to src/greet.py returning "Hello, <name>!".
    owns: [src/greet.py, tests/test_greet.py]
    acceptance: ["greet('An') returns 'Hello, An!'"]
    verify: [["python3", "-m", "pytest", "-q", "tests/test_greet.py"]]
  - id: cli
    goal: Expose greet through `python3 -m app NAME`.
    depends: [greet]
    owns: [src/app]
    acceptance: ["python3 -m app An prints Hello, An!"]
    verify: [["python3", "-m", "pytest", "-q"]]
final_verify: [["python3", "-m", "pytest", "-q"]]
```

2. Kiểm tra kế hoạch mà không chạy agent: `agengo plan --file .agengo/plans/demo.yaml --brief`.
3. Chạy: `agengo run .agengo/plans/demo.yaml --id demo --jobs 2`. Thêm `--await-approval` nếu muốn duyệt kế hoạch trước khi agent bắt đầu.
4. Theo dõi bằng `agengo status demo` và `agengo inbox demo`. Mỗi yêu cầu cần bạn trả lời đều kèm sẵn câu lệnh `agengo respond ...`.
5. Khi run báo `[DELIVERED]`, xem kết quả bằng `git log af/demo`, rồi tự merge.

Mã thoát: `0` là đã bàn giao, `2` là đang chờ người trả lời (dùng `resume` sau khi trả lời), `1` là lỗi, `130` là bị ngắt bằng Ctrl‑C (dùng `resume` để chạy tiếp).

## Làm rõ ý tưởng

Ý tưởng một dòng buộc planner phải đoán, và những gì nó đoán không hiện ra ở đâu. `agengo spec` biến ý tưởng thành `.agengo/spec.yaml`, nói rõ làm gì và vì sao, không nói làm thế nào: bài toán, người dùng, các user story có ưu tiên (P1 là lát nhỏ nhất dùng được) kèm kịch bản Given/When/Then, yêu cầu `FR-n`, tiêu chí thành công đo được `SC-n`, những gì không làm, và các giả định agent đã đặt ra, mỗi giả định ghi rõ điều gì phải đổi nếu nó sai.

```sh
agengo spec --idea "app bán hàng cho shop quần áo"       # vòng 1; exit 2 khi còn câu hỏi
agengo spec .agengo/spec.yaml --answer Q-1=B --answer Q-2=yes    # trả lời, spec được sửa theo
agengo spec .agengo/spec.yaml --proceed                          # nhận mọi phương án gợi ý còn lại
agengo spec .agengo/spec.yaml --approve                          # kiểm tra độ sẵn sàng, khóa bằng digest
```

- Agent (vai trò `specify`, chỉ đọc) chỉ hỏi khi câu trả lời làm đổi phạm vi, quyền riêng tư hoặc trải nghiệm người dùng. Mỗi câu có lý do, 2–4 lựa chọn kèm hệ quả bằng lời thường, và một phương án gợi ý. Không bao giờ hỏi chuyện công nghệ: agent tự quyết và ghi thành giả định.
- agengo, không phải agent, giữ các giới hạn. Nó bỏ những câu hỏi sai luật (ví dụ câu hỏi về công nghệ, hoặc chỉ có một lựa chọn), giữ tối đa **5** câu đang mở (ở mức mặc định) theo thứ tự quan trọng, và đánh số `Q-n` không bao giờ dùng lại. Vòng **3**, hoặc `--proceed`, là vòng cuối: mọi điểm còn mơ hồ thành giả định.
- Trả lời bằng key của lựa chọn, `yes` để nhận phương án gợi ý, hoặc bằng lời của bạn (`--answer "Q-3=chỉ ngày thường"`). Câu trả lời được lưu trong `clarifications` kèm vòng và nguồn.
- `--depth quick|standard|deep` đặt mức hỏi: tối đa 3 câu mỗi vòng trong 2 vòng, 5 câu trong 3 vòng (mặc định), hoặc 8 câu trong 4 vòng. Đây là mức trần; agent hỏi ít hơn khi không cần nhiều. Mức này được lưu trong spec, đổi bằng `agengo spec .agengo/spec.yaml --depth …`.
- Phương án gợi ý ưu tiên kết quả có thể kiểm tra tự động ở nơi agent chạy, và `feasibility` ghi rõ phần nào (nếu có) bạn sẽ phải tự kiểm tra bằng tay.
- `agengo spec .agengo/spec.yaml` hiện spec mà không gọi agent; `--json` in câu hỏi đang mở và độ sẵn sàng cho script và agent.
- `--approve` đòi hỏi: không còn câu hỏi impact cao, có ít nhất một story P1, story nào cũng có kịch bản, story P1 nào cũng có yêu cầu, có tiêu chí thành công, `out_of_scope` không rỗng, đã nêu bài toán và người dùng. Lệnh ghi `approved: {digest, at}`; sửa spec sau đó làm digest lệch và spec hiện là chưa duyệt.

Định dạng file: [specs/spec.schema.json](../../specs/spec.schema.json). Thiết kế nằm ở [thiet-ke-spec.md](thiet-ke-spec.md).

### Lập kế hoạch từ spec

```sh
agengo plan --spec .agengo/spec.yaml --format yaml > .agengo/plans/p1-sales.yaml     # các story P1
agengo plan --spec .agengo/spec.yaml --stories P2 --format yaml > .agengo/plans/p2-sales.yaml   # hoặc US-3,US-4
```

Planner chỉ thấy các story được chọn và yêu cầu của chúng, cùng tiêu chí thành công, phần không làm, ràng buộc, giả định và ghi chú khả thi. Mỗi tiêu chí nghiệm thu nó viết có `refs` nêu các yêu cầu (`FR-n`) và tiêu chí thành công (`SC-n`) mà nó kiểm tra, và kế hoạch ghi `spec: {path, digest, stories}`. agengo đối chiếu kế hoạch với spec mỗi khi soạn, xác thực (`plan --file`), chạy, sửa (`amend`) hoặc thay kế hoạch:

| Luật | Kiểm tra | Kết quả |
|---|---|---|
| C0 | Spec đã duyệt, chưa sửa từ lúc duyệt, đúng phiên bản dùng để soạn kế hoạch; các story có tồn tại | lỗi |
| C1 | Mọi ref đều trỏ tới yêu cầu hoặc tiêu chí thành công có trong spec | lỗi |
| C2 | Mọi yêu cầu của các story được chọn đều nằm trong `refs` của ít nhất một tiêu chí nghiệm thu | lỗi |
| C3 | Một ref trỏ tới yêu cầu của story khác | cảnh báo |
| C4 | Một tiêu chí nghiệm thu không có `refs` | cảnh báo |

Khi có spec, planner tự quyết các chuyện kỹ thuật và cách kiểm tra. Nếu một phần kết quả không thể kiểm tra ở nơi agent chạy (ví dụ chương trình Windows dựng trên Linux), kế hoạch tự động kiểm tra những gì kiểm được, và mục tiêu của đầu việc ghi rõ bạn phải tự kiểm tra gì bằng tay. Planner chỉ hỏi khi câu trả lời làm đổi thứ bạn nhận được hoặc cách chấm tiêu chí thành công. Nếu bản nháp vẫn còn `questions`, `plan --spec` in bản nháp, liệt kê câu hỏi ra stderr kèm bước tiếp theo, và thoát với mã `2`; `agengo run` không chạy bản nháp như vậy. Hãy ghi câu trả lời vào spec, để spec đã duyệt vẫn là nơi duy nhất lưu các quyết định:

```sh
agengo spec .agengo/spec.yaml --decision "Không in hóa đơn"
# [SPEC] … · ready to approve
# Changed this round:
#   + out_of_scope: Printed receipts
# Command — agengo plan --spec .agengo/spec.yaml --approve-spec 3f9a2c71   (approve this version and draft the plan)

agengo plan --spec .agengo/spec.yaml --approve-spec 3f9a2c71 --format yaml > .agengo/plans/p1-sales.yaml
```

`--decision` chạy thêm một vòng spec với quyết định như một câu trả lời (lưu trong `clarifications` với mã `Q-n` mới), bỏ trạng thái đã duyệt, và liệt kê những gì vòng đó đã đổi: mỗi story, yêu cầu, tiêu chí thành công hay giả định được thêm (`+`), bỏ (`-`) hoặc sửa (`~`), và mọi thay đổi ở bài toán, người dùng, phạm vi, ràng buộc hay ghi chú khả thi. Hãy xem kỹ các dòng đó; agent có thể đổi nhiều hơn chính quyết định.

Mã duyệt là phần đầu digest của spec đã sửa. `plan --spec S --approve-spec MÃ` duyệt spec và soạn kế hoạch trong một bước, nhưng chỉ khi spec vẫn đúng là phiên bản đã in ra mã đó; nếu ở giữa có ai sửa file hoặc chạy thêm một vòng, agengo từ chối và yêu cầu xem lại. Cách cũ `agengo spec S --approve` rồi `plan --spec S` vẫn dùng được. Với `--json`, `agengo spec` trả thêm `changes` và `approval_code`.

Khi bản nháp từ spec còn câu hỏi, agengo giữ nó trong `.git/agent-flow/drafts/`. Lần `plan --spec` kế tiếp với cùng spec và story sẽ gửi bản nháp đó cho planner dưới tên `previous_draft`, kèm các quyết định đã ghi từ đó, và yêu cầu sửa bản nháp thay vì làm lại từ đầu: các task không bị quyết định ảnh hưởng giữ nguyên ID, phạm vi và lệnh kiểm tra. Khi có kế hoạch hoàn chỉnh, bản nháp được giữ sẽ bị xoá; bản nháp cũ hơn một tuần hoặc không đọc được thì bị bỏ qua.

Câu trả lời không làm đổi thứ bạn nhận được thì có thể đưa thẳng cho planner bằng `--context "..."`.

Mỗi run giữ một bản sao spec, nên sửa file sau đó không đổi những gì agent của run đọc. Builder và Reviewer nhận `context.spec`: các yêu cầu mà tiêu chí của việc đó trỏ tới (mọi yêu cầu của các story trong run với review toàn nhánh), toàn bộ tiêu chí thành công và phần không làm. `status` hiện spec, digest và các story.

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
| `spec` | | `{path, digest, stories}`, do `plan --spec` ghi; xem [Lập kế hoạch từ spec](#lập-kế-hoạch-từ-spec) |

Lệnh luôn ở dạng argv (`["cmd", "arg"]`), không đi qua shell. Muốn dùng cú pháp shell thì viết `["sh", "-c", "..."]`.

## Lệnh

| Lệnh | Mục đích |
|---|---|
| `spec --idea I` / `spec FILE` | Biến ý tưởng thành spec bằng cách trả lời câu hỏi (`--answer Q-n=…`, `--decision`, `--proceed`, `--approve`, `--depth`, `--json`, `-o`, `--force` để ghi đè file spec có sẵn). Exit `2` khi còn câu hỏi |
| `plan --file F` / `--goal G` / `--from F` / `--spec S` | Xác thực kế hoạch, hoặc nhờ agent soạn (`--brief`, `--format yaml`, `--context`; `--stories` và `--approve-spec MÃ` đi với `--spec`). Exit `2` khi bản nháp từ `--spec` còn câu hỏi |
| `run PLAN [--id ID] [--jobs N] [--base REV]` | Bắt đầu run. Không có `--id` thì kế hoạch nằm trong `.agengo/plans/` có tên file là run ID hợp lệ sẽ đặt tên cho run (`.agengo/plans/p1-admin.yaml` → `p1-admin`); nếu không agengo tự sinh, nên chạy lại một `plan.yaml` dùng lại vẫn được. Nếu run đó hoặc nhánh `af/<id>` đã có, hãy truyền `--id` (hoặc `agengo resume <id>`). Trước khi agent nào chạy, lệnh in ra agent, cách đăng nhập, chế độ bàn giao, số job, các giới hạn và timeout. Các tuỳ chọn khác: `--review-limit` (mặc định 3), `--gate-limit` (mặc định 2), `--timeout` giây cho mỗi lượt agent (mặc định 900), `--builder-handoff worktree\|commit`, `--agent`, `--roles`, `--await-approval` |
| `resume ID` | Tiếp tục hoặc phục hồi run |
| `resume ID --task T` / `pause ID --task T` | Bỏ tạm dừng / tạm dừng một việc |
| `status ID [--json]` | Kế hoạch, trạng thái việc, yêu cầu, bằng chứng (`--json` có đủ request/result của từng lượt) |
| `status ID --watch [--interval GIÂY]` | In lại trạng thái, số lượt và chi phí đến lúc đó mỗi 10 giây (hoặc GIÂY). Dừng khi run đã bàn giao hoặc thất bại, có yêu cầu chờ bạn, không còn tiến trình agengo nào điều khiển run, hoặc khi nhấn Ctrl+C. Chỉ đọc |
| `inbox ID [--json]` | Các yêu cầu đang chờ, kèm lệnh trả lời |
| `respond ID Y-xx ...` | Trả lời yêu cầu (xem dưới) |
| `resolve ID T --note N` | Ghi hướng xử lý và mở lại việc đang bị chặn |
| `amend ID PLAN --note N` | Duyệt bản kế hoạch mới (chỉ được đổi các việc chưa bắt đầu hoặc đang bị chặn) |
| `metrics ID [--json]` | Thời gian, token và chi phí theo vai trò, theo đầu việc và tổng; số lượt làm lại; số liệu độ tin cậy (xem [Số liệu](#số-liệu)) |
| `metrics --all [--json]` | Mỗi run trong cơ sở dữ liệu trạng thái một dòng, thêm một dòng tổng hợp và các dòng theo model (xem [Số liệu](#số-liệu)) |
| `clean ID` | Xoá worktree của run. Với run đã bàn giao thì xoá cả các ref tạm |
| `init [--no-agents-md]` | Cài skill agengo cho Claude Code (`.claude/skills/agengo/`) và Codex (`.agents/skills/agengo/`), thêm một mục vào `AGENTS.md`, để agent trong repo biết khi nào giao việc cho agengo, và tạo `.agengo/principles.md` cùng thư mục `.agengo/plans/` |
| `roles [--file F]` | Kiểm tra bộ vai trò và prompt tuỳ chỉnh |

`-C <dir>` chọn repo, mặc định là thư mục hiện tại.

## Quy trình và trạng thái

```
pending → building → [verifying] → ready_review → reviewing → passed → integrated
              ↘──────────────── blocked (chờ người) ───────────────↙
```

1. **Build.** Builder làm việc trong worktree mới, trên nhánh `af-work/<run>/<task>/<attempt>`. Có hai chế độ bàn giao:
   - `worktree` (mặc định với Claude Code): Builder chỉ sửa file. agengo tự ghi lại thay đổi thành commit và ghim nó tại `refs/agengo/builds/...`.
   - `commit` (mặc định với `--agent`): Builder tự commit lên nhánh được giao.
2. **Kiểm tra bản build.** `setup` và `verify` của việc chạy trên commit ứng viên, trong worktree sạch. Reviewer chỉ nhận commit đã đạt bước này.
3. **Review.** Reviewer phải trả lời đúng SHA được giao. Nếu yêu cầu sửa, các finding (`F-01`…) được chuyển cho Builder ở lượt sau. Mỗi finding có mức độ nghiêm trọng: `critical` và `high` chặn task, còn `medium` và `low` được ghi với trạng thái `advisory` trong `status --json` và không gửi lại cho Builder. Review vẫn có thể pass khi có finding advisory. Quá `--review-limit` lượt thì run hỏi ý bạn.
4. **Tích hợp.** agengo chạy `merge --no-ff` vào `af/<run>`, rồi chạy `verify` của việc và `integration_verify`. Lỗi tích hợp được giao lại cho Builder; quá `--gate-limit` lần thì hỏi ý bạn.
5. **Kiểm tra cuối.** Chạy `setup`, `final_verify`, các lệnh `quality.checks`, cổng trùng lặp và review toàn nhánh (nếu bật). Đạt thì bàn giao và dọn worktree.

Mọi trạng thái nằm trong SQLite. Bị ngắt ở bất kỳ bước nào, kể cả giữa lúc tích hợp, thì `resume` chạy tiếp từ đúng chỗ đó. Mỗi run chỉ có một coordinator chạy tại một thời điểm, nhờ khoá file.

## Trả lời yêu cầu

Mỗi yêu cầu có mã `Y-xx`. `status`, `inbox` và thông báo đều in kèm dòng `Command — ...` để sao chép.

| Loại | Khi nào | Cách trả lời |
|---|---|---|
| `approval` | `run --await-approval` | `respond ID Y-xx --choice approve` (hoặc `reject`) |
| `decision` | Hết lượt review hoặc tích hợp; Builder cần chọn hướng; **agent gặp sự cố** (crash, quá thời gian, trả lời sai hợp đồng); kiểm tra cuối thất bại | `--choice A --note "hướng xử lý"` để thử lại theo kế hoạch hiện tại, hoặc `--choice B --note "lý do" --plan plan-moi.yaml` để duyệt kế hoạch mới |
| `action` | Thiếu điều kiện bên ngoài, ví dụ lệnh kiểm tra chưa cài, Claude Code chưa đăng nhập | Làm xong việc đó, rồi `respond ID Y-xx --note "đã cài ..."` |
| `information` | Agent cần thêm thông tin | `respond ID Y-xx --note "câu trả lời"` |

Sau khi trả lời, chạy `agengo resume ID`.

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

`agengo metrics ID` báo cáo một run; `agengo metrics --all` báo cáo mọi run trong cơ sở dữ liệu trạng thái. Cả hai chỉ đọc cơ sở dữ liệu trạng thái, không gọi agent nào. Thêm `--json` để lấy toàn bộ tài liệu JSON. Output dạng chữ in cùng các số liệu đó; với `metrics ID`, khối `[RELIABILITY]` nằm sau các dòng usage. Tỉ lệ nào bị lược khỏi JSON thì được in là `n/a`.

`metrics ID --json` có các khoá `run_id`, `roles` (thời gian, số lượt và usage theo vai trò), `tasks` (số lượt build và review cùng usage theo đầu việc), `usage_total`, `additional_task_attempts` (số lượt build và review vượt quá lượt đầu tiên, theo từng đầu việc và vai trò) và `reliability`.

### Object `reliability`

Ở đây chỉ tính các lượt build và review của đầu việc: lượt có vai trò `build` hoặc `review` và gắn với một đầu việc. Lượt đầu tiên của một đầu việc là lượt được ghi sớm nhất. Một lượt review **có kết luận** khi agengo ghi nó là `pass` hoặc `changes_requested`. Lượt review không có kết luận (còn `active`, hoặc kết thúc ở `blocked`, `error`, `interrupted`, `superseded`) không được tính, nên một lượt review bị ngắt hay bị lỗi không bị coi là trượt lượt review đầu, cũng không tính là một vòng review. Lượt review có mọi finding chặn đều bị bước kiểm chứng finding bác bỏ được ghi là `pass`.

| Khoá | Ý nghĩa |
|---|---|
| `tasks_reviewed` | Số đầu việc có ít nhất một lượt review có kết luận |
| `first_review_pass` | Số đầu việc có kết luận review đầu tiên là `pass` |
| `first_review_pass_rate` | `first_review_pass / tasks_reviewed`, từ 0 đến 1. **Bị lược** khi `tasks_reviewed` bằng 0 |
| `review_rounds` | `{"mean", "max"}`: số lượt review có kết luận của mỗi đầu việc đã review, lấy trung bình trên `tasks_reviewed`, và số lớn nhất. **Bị lược** khi `tasks_reviewed` bằng 0 |
| `build_attempts` | Số lượt build của mọi đầu việc, ở bất kỳ trạng thái nào, kể cả lượt đang chạy |
| `integrated_tasks` | Số đầu việc đã gộp vào `af/<run-id>` |
| `build_attempts_per_integrated_task` | `build_attempts / integrated_tasks`. **Bị lược** khi `integrated_tasks` bằng 0 |
| `gate_failures` | Tổng, trên các đầu việc, số lần tích hợp thất bại được tính vào `--gate-limit`. Lần thất bại cần một `action` (thiếu điều kiện tiên quyết) không được tính |
| `review_failures` | Tổng, trên các đầu việc, số lượt review `changes_requested` được tính vào `--review-limit` |
| `findings.total` | Số finding review đã ghi trong run |
| `findings.by_state` | Số finding theo trạng thái: `open`, `advisory`, `resolved`, `superseded`. Trạng thái không có finding nào thì không xuất hiện |
| `findings.by_severity` | Số finding theo mức độ: `critical`, `high`, `medium`, `low`. Finding được lưu không có mức độ tính là `high`, giống mặc định agengo dùng để quyết định finding có chặn hay không. Mức độ không có finding nào thì không xuất hiện |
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
| Trạng thái, bằng chứng | `.git/agent-flow/state.sqlite3` (dùng chung giữa các worktree của repo) |
| Worktree của agent | `~/.cache/agengo/worktrees/<repo>-<id>/<run>/<bước>/<lượt>`. Thứ tự ưu tiên: `$AGENGO_WORKTREES`, rồi `$XDG_CACHE_HOME/agengo/worktrees`, rồi trên Windows là `%LOCALAPPDATA%\agengo\worktrees`. Vị trí được chọn lần đầu sẽ ghi vào `.git/agent-flow/worktree-root` |
| Nhánh kết quả | `refs/heads/af/<run>` |
| Ref tạm | `refs/heads/af-work/<run>/…`, `refs/agengo/builds/<run>/…` |

Worktree nằm **ngoài `.git`**, vì Claude Code từ chối ghi file dưới thư mục `.git/`. Worktree của từng bước được xoá ngay khi bước đó xong. Riêng worktree của Builder bị chặn được giữ lại để bạn xem. Khi bàn giao, agengo xoá mọi worktree và ref tạm của run. `agengo clean ID` dọn thủ công. Với run chưa bàn giao, lệnh này giữ lại các ref tạm vì commit của các việc dở dang vẫn cần chúng.

## Giao thức adapter

Với `--agent <exe>`, mỗi lượt agengo chạy `<exe>` một lần. Thư mục làm việc là worktree được giao. Yêu cầu là một JSON gửi qua **stdin**, theo [specs/request.schema.json](../../specs/request.schema.json). Adapter in đúng một JSON ra **stdout**, theo [specs/outcome.schema.json](../../specs/outcome.schema.json) (vai trò `plan` theo [specs/planner-output.schema.json](../../specs/planner-output.schema.json), vai trò `specify` theo [specs/specify-output.schema.json](../../specs/specify-output.schema.json)). Biến môi trường được kế thừa từ agengo. Trên Windows, adapter phải là file `.exe`, `.cmd` hoặc `.bat`; muốn dùng script thì bọc nó trong một file `.cmd` (ví dụ `@python "%~dp0adapter.py" %*`). Tên không kèm đường dẫn được tìm trên `PATH` theo `PATHEXT`, các lệnh trong `verify` và `setup` cũng vậy, nên `["npm", "test"]` sẽ chạy `npm.cmd`.

Yêu cầu `specify` gồm `idea`, `spec` (các phần hiện tại, `null` ở vòng 1), `answers` (`id`, `question`, `answer`), `round` và `finalize`; nó chạy ở thư mục gốc của repo.

Các trường chính của yêu cầu: `role` (`plan`/`specify`/`build`/`review`/`verify`), `run_id`, `attempt_id`, `plan_revision`, `task` (id, goal, owns, acceptance, verify…), `head`, `base`, `integration_sha`, `worktree`, `builder_handoff`, `merge_parent` (khi có), `feedback`, `decisions`, `context` (`acceptance`, `decisions`, `open_findings`, và `spec` khi kế hoạch có spec) và `relationships`. Yêu cầu `plan` soạn bằng `--spec` có thêm `spec`, tức phần spec cần lập kế hoạch.

Kết quả:

```json
{"status": "done", "head": "<sha>", "summary": "…", "blocker": null,
 "findings": [], "finding_resolutions": [], "resolved_conflicts": []}
```

- Builder, chế độ `commit`: `done` cùng SHA HEAD mới (worktree phải sạch, nhánh không đổi). Chế độ `worktree`: `ready` cùng `head` là commit xuất phát, và không được động vào index.
- Reviewer: `pass` hoặc `changes_requested`, `head` phải là SHA được giao. Finding mới ghi vào `findings` với `acceptance_id` và `severity` (`critical`, `high`, `medium` hoặc `low`; mặc định `high` nếu bỏ trống). `pass` chỉ cho phép finding mới mức `medium`/`low`, còn `changes_requested` cần ít nhất một finding `critical` hoặc `high`, mới hoặc còn mở. Finding cũ trả lời qua `finding_resolutions`.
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
- Với Claude Code, agengo tự đọc `usage`, `total_cost_usd` và `modelUsage` từ JSON của `claude -p`.

Ánh xạ từ các nhà cung cấp phổ biến (tên trường theo API của từng bên):

| Trường agengo | Anthropic API | OpenAI Chat Completions | OpenAI Responses | Gemini (`usageMetadata`) | Ollama |
|---|---|---|---|---|---|
| `input_tokens` | `input_tokens` | `prompt_tokens − prompt_tokens_details.cached_tokens` | `input_tokens − input_tokens_details.cached_tokens` | `promptTokenCount − cachedContentTokenCount` | `prompt_eval_count` |
| `output_tokens` | `output_tokens` | `completion_tokens` | `output_tokens` | `candidatesTokenCount + thoughtsTokenCount` | `eval_count` |
| `cache_read_tokens` | `cache_read_input_tokens` | `prompt_tokens_details.cached_tokens` | `input_tokens_details.cached_tokens` | `cachedContentTokenCount` | — |
| `cache_write_tokens` | `cache_creation_input_tokens` | — | — | — | — |

Nếu agent của bạn gọi model nhiều lần trong một lượt, hãy cộng dồn trước khi trả về.


### Claude Code

Khi không có `--agent`, agengo gọi `claude -p --output-format json --json-schema … --strict-mcp-config` với prompt trong [specs/prompts](../../specs/prompts). Ở chế độ `-p` không có người để duyệt quyền, nên quyền được cấp sẵn theo vai trò:

| Vai trò | Công cụ | Quyền |
|---|---|---|
| plan, specify | Read, Grep, Glob | `default` (chỉ đọc) |
| build | Read, Grep, Glob, Edit, Write, Bash | `acceptEdits` và cho phép `Bash` |
| review | Read, Grep, Glob, Bash | `default` và cho phép `Bash` |

Có thể thay prompt bằng `--roles path/roles.yaml` (xem [specs/roles.yaml](../../specs/roles.yaml); kiểm tra bằng `agengo roles --file ...`).

## Tích hợp agent và xác thực

**`agengo init`** cài skill agengo vào `.claude/skills/agengo/SKILL.md` (Claude Code) và `.agents/skills/agengo/SKILL.md` (Codex và các agent đọc thư mục này), đồng thời thêm một mục nằm giữa `<!-- agengo:begin -->` và `<!-- agengo:end -->` vào `AGENTS.md` (bỏ qua bằng `--no-agents-md`). Chạy lại sau khi nâng cấp agengo để cập nhật. Nên commit các file này. Với ý tưởng còn sơ khởi, skill dặn agent chạy `agengo spec` trước, đưa từng câu hỏi vào khung chọn nhiều đáp án của agent (`AskUserQuestion` trong Claude Code), và để người dùng tự trả lời và tự duyệt spec.

**Nguyên tắc dự án.** `agengo init` còn tạo `.agengo/principles.md`, một mẫu ngắn gồm bốn mục: **Stack**, **Commands**, **Conventions** và **Never**. Điền những gì áp dụng, bằng ngôn ngữ nào cũng được. agengo gửi file này (đã bỏ các chú thích hướng dẫn) cho agent viết spec (`agengo spec`) và agent lập kế hoạch (`agengo plan`), để chúng dùng đúng lệnh test và quy ước của dự án thay vì đoán, và không hỏi lại những gì file đã chốt. Khi mọi mục còn trống, agengo bỏ qua file; file dài quá 32 KiB thì bị từ chối. Chạy lại `init` không bao giờ ghi đè file này. `init` cũng tạo thư mục trống `.agengo/plans/`, nơi giữ kế hoạch của mỗi run dưới tên `<run-id>.yaml`. Lần đầu, skill đề nghị điền file từ những gì repo cho thấy và chỉ ghi khi bạn đồng ý.

**`--auth subscription|api`** (cho `run` và `plan`, mặc định `subscription`). Claude Code và Codex ưu tiên API key trong biến môi trường hơn gói subscription đã đăng nhập. Ở chế độ `subscription`, agengo xoá `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `OPENAI_API_KEY`, `CODEX_API_KEY`, `GEMINI_API_KEY` và `GOOGLE_API_KEY` khỏi môi trường của mọi agent, kể cả adapter riêng, nhưng giữ `CLAUDE_CODE_OAUTH_TOKEN`. Đăng nhập một lần bằng `claude` rồi `/login`, hoặc `codex login`. `--auth api` giữ nguyên môi trường. Chế độ được lưu theo run nên `resume` dùng lại đúng chế độ đó. Khi lỗi xác thực, việc đó dừng ở một yêu cầu `action` hướng dẫn cách đăng nhập; đăng nhập xong thì chạy `agengo resume ID`.

## Giới hạn bảo mật

- Lệnh trong kế hoạch (`setup`, `verify`, …) chạy với quyền của bạn. Chỉ chạy kế hoạch bạn đã đọc; `--await-approval` giúp bắt buộc bước duyệt.
- Builder và Reviewer được dùng Bash và **không chạy trong sandbox**. Worktree tách thư mục làm việc nhưng dùng chung `.git` với repo, nên về lý thuyết agent có thể đọc hoặc sửa ref và file trạng thái. Các bước kiểm tra sau mỗi lượt (HEAD, index, phạm vi `owns`, SHA, ref `af/<run>`) bắt được phần lớn sai lệch, nhưng không thay được sandbox. Với mã hoặc agent không tin cậy, hãy chạy agengo trong container hoặc VM.
- Các lệnh Git của chính agengo chạy với hook và `core.fsmonitor` bị tắt, nên hook do agent cài vào không bao giờ chạy bên trong agengo. Trong lúc chạy, agengo còn theo dõi `config`, `config.worktree`, `hooks/` và `info/attributes` của repo: nếu chúng thay đổi trong một lượt agent hoặc một lệnh kiểm tra, kết quả bị từ chối và task chờ một yêu cầu `action`. Hãy xem lại các file đó, xoá những gì bạn không tự thêm, rồi `respond` và `resume`; trạng thái lúc đó trở thành mốc mới. Lệnh setup tự cài hook (ví dụ husky hoặc pre-commit) sẽ kích hoạt việc này một lần.
- Nếu một nhánh hoặc tag của bạn (ngoài `af/` và `af-work/`) bị dịch chuyển trong lúc agent đang chạy, agengo in cảnh báo kèm lệnh `git reflog` để kiểm tra. Run không bị dừng, vì có thể chính bạn đang commit trong cùng repo.
- Lệnh con nhận đủ biến môi trường của bạn, kể cả token.
- agengo không bao giờ push và không sửa nhánh hiện tại của bạn.

## Kiểm thử

```bash
cargo test --locked                  # unit test + system test với adapter giả lập
AGENGO_CLAUDE_E2E=1 cargo test --locked --test system   # thêm một run thật với Claude Code (tốn phí API)
```

`tests/support/mod.rs` dựng repo Git tạm và một adapter giả lập. Các kịch bản được chọn qua biến `AGENGO_SYSTEM_TEST_SCENARIO`. System test chạy song song, mỗi CPU một luồng; đặt `AGENGO_TEST_THREADS=1` để chạy lần lượt từng ca. Lịch sử thay đổi xem trong [CHANGELOG.md](../../CHANGELOG.md).
