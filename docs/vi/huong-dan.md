# Hướng dẫn sử dụng agengo

Bản dịch tiếng Việt của [docs/guide.md](../guide.md). Bản tiếng Anh là bản chuẩn; khi hai bản khác nhau, theo bản tiếng Anh. Cách dùng agengo: cài đặt, chạy lần đầu, biến ý tưởng thành spec, trả lời yêu cầu, nối với coding agent và giữ repository gọn gàng. Cú pháp chính xác (mọi lệnh, định dạng kế hoạch, giao thức adapter, số liệu) nằm ở [tra cứu](tra-cuu.md). Phần giới thiệu nằm ở [README.vi.md](../../README.vi.md).

> **Lưu ý:** mọi output của CLI (nhãn, thông báo, lỗi) đều bằng tiếng Anh. Xem nghĩa các thuật ngữ trong [bảng thuật ngữ](../glossary.md), có cột tiếng Việt.

**Mục lục:** [Yêu cầu](#yêu-cầu) · [Bắt đầu nhanh](#bắt-đầu-nhanh) · [Làm rõ ý tưởng](#làm-rõ-ý-tưởng) · [Trả lời yêu cầu](#trả-lời-yêu-cầu) · [Tích hợp agent và xác thực](#tích-hợp-agent-và-xác-thực) · [Giới hạn bảo mật](#giới-hạn-bảo-mật) · [Quy ước](#quy-ước)

## Yêu cầu

- Linux (gồm WSL2 và dev container), macOS, hoặc Windows 10/11 ở mức thử nghiệm; xem [Nền tảng](nen-tang.md). Trên Windows gốc, Claude Code cần [Git for Windows](https://git-scm.com/downloads/win). Repo có cây thư mục sâu như `node_modules` nên bật `git config --global core.longpaths true` (agengo chỉ bật cho lệnh Git của chính nó, không cho lệnh của agent).
- Rust/Cargo 1.90+ và trình biên dịch C (cho SQLite đóng gói sẵn).
- Git 2.31+ đã cấu hình `user.name` và `user.email`.
- Khi dùng WSL, đặt repo trong thư mục home của Linux thay vì `/tmp`: WSL tự tắt sau một lúc không dùng và có thể xóa `/tmp`, kéo theo trạng thái run trong `.git/agengo/`. Cũng đừng dùng `/mnt/c`: khi thử với repo này, `git status` mất khoảng 0,5 giây ở đó so với 0,01 giây trong home của Linux, còn `cargo test` lâu gấp hai đến sáu lần. Đặt các bản agent của Linux lên đầu `PATH`: WSL nối thêm `PATH` của Windows, nên `claude`, `codex` hay `agy` có thể trỏ vào bản Windows (`agy` không có bản Linux).
- Một trong hai:
  - [Claude Code](https://claude.com/claude-code), Codex hoặc Antigravity trên `PATH`, đã đăng nhập (xem [Chọn agent](tra-cuu.md#chọn-agent)); hoặc
  - Một adapter riêng, truyền vào bằng `--agent <executable>` (xem [Giao thức adapter](tra-cuu.md#giao-thức-adapter)).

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

1. Viết kế hoạch `.agengo/plans/demo.yaml` (mỗi run một file kế hoạch, đặt tên theo run ID; xem [Quy ước](#đặt-tên)), hoặc nhờ agent soạn bằng `agengo plan --goal "..." --format yaml > .agengo/plans/demo.yaml`. `agengo init` tạo sẵn thư mục `.agengo/plans/`. Nếu mục tiêu mới chỉ là ý tưởng sơ khởi, hãy chốt nó trước bằng `agengo spec` (xem [Làm rõ ý tưởng](#làm-rõ-ý-tưởng)).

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
5. Khi run báo `[DELIVERED]`, xem kết quả bằng `git log agengo/demo`, rồi tự merge.

Mã thoát: `0` là đã bàn giao, `2` là đang chờ người trả lời (dùng `resume` sau khi trả lời), `1` là lỗi, `130` là bị ngắt bằng Ctrl‑C (dùng `resume` để chạy tiếp).

Nếu chính tiến trình agengo bị tắt (đóng terminal, máy khởi động lại hoặc hết tài nguyên), run vẫn ở trạng thái `running`. Khi đó `agengo status ID` và `agengo inbox ID` báo rằng không còn tiến trình agengo nào điều khiển run, liệt kê các lượt còn đánh dấu active là bị treo, và in `agengo resume ID`. Hai lệnh này không bao giờ tự resume.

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

Định dạng file: [specs/spec.schema.json](../../specs/spec.schema.json). Thiết kế (tiếng Anh) nằm ở [spec-stage.md](../design/spec-stage.md).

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
| C5 | Một lệnh dùng tệp mà chỉ một đầu việc nó không chờ mới tạo ra: trong `integration_verify` (chạy sau mọi đầu việc) hoặc trong `verify` của một đầu việc. Tệp đã có sẵn trong repo không bị báo; kiểm tra này không cần spec | cảnh báo |

Khi có spec, planner tự quyết các chuyện kỹ thuật và cách kiểm tra. Nếu một phần kết quả không thể kiểm tra ở nơi agent chạy (ví dụ chương trình Windows dựng trên Linux), kế hoạch tự động kiểm tra những gì kiểm được, và mục tiêu của đầu việc ghi rõ bạn phải tự kiểm tra gì bằng tay. Planner chỉ hỏi khi câu trả lời làm đổi thứ bạn nhận được hoặc cách chấm tiêu chí thành công. Nếu bản nháp vẫn còn `questions`, `plan --spec` in bản nháp, liệt kê câu hỏi ra stderr kèm bước tiếp theo, và thoát với mã `2`; `agengo run` không chạy bản nháp như vậy. Hãy ghi câu trả lời vào spec, để spec đã duyệt vẫn là nơi duy nhất lưu các quyết định:

```sh
agengo spec .agengo/spec.yaml --decision "Không in hóa đơn"
# [SPEC] … · ready to approve
# Changed this round:
#   + out_of_scope: Printed receipts
# Command — agengo plan --spec .agengo/spec.yaml --approve-spec 3f9a2c71 --format yaml > .agengo/plans/<run-id>.yaml   (approve this version and draft the plan; the plan is printed, so save it)

agengo plan --spec .agengo/spec.yaml --approve-spec 3f9a2c71 --format yaml > .agengo/plans/p1-sales.yaml
```

`--decision` chạy thêm một vòng spec với quyết định như một câu trả lời (lưu trong `clarifications` với mã `Q-n` mới), bỏ trạng thái đã duyệt, và liệt kê những gì vòng đó đã đổi: mỗi story, yêu cầu, tiêu chí thành công hay giả định được thêm (`+`), bỏ (`-`) hoặc sửa (`~`), và mọi thay đổi ở bài toán, người dùng, phạm vi, ràng buộc hay ghi chú khả thi. Hãy xem kỹ các dòng đó; agent có thể đổi nhiều hơn chính quyết định.

Mã duyệt là phần đầu digest của spec đã sửa. `plan --spec S --approve-spec MÃ` duyệt spec và soạn kế hoạch trong một bước, nhưng chỉ khi spec vẫn đúng là phiên bản đã in ra mã đó; nếu ở giữa có ai sửa file hoặc chạy thêm một vòng, agengo từ chối và yêu cầu xem lại. Cách cũ `agengo spec S --approve` rồi `plan --spec S` vẫn dùng được. Với `--json`, `agengo spec` trả thêm `changes` và `approval_code`.

Khi bản nháp từ spec còn câu hỏi, agengo giữ nó trong `.git/agengo/drafts/`. Lần `plan --spec` kế tiếp với cùng spec và story sẽ gửi bản nháp đó cho planner dưới tên `previous_draft`, kèm các quyết định đã ghi từ đó, và yêu cầu sửa bản nháp thay vì làm lại từ đầu: các task không bị quyết định ảnh hưởng giữ nguyên ID, phạm vi và lệnh kiểm tra. Khi có kế hoạch hoàn chỉnh, bản nháp được giữ sẽ bị xoá; bản nháp cũ hơn một tuần hoặc không đọc được thì bị bỏ qua.

Câu trả lời không làm đổi thứ bạn nhận được thì có thể đưa thẳng cho planner bằng `--context "..."`.

Mỗi run giữ một bản sao spec, nên sửa file sau đó không đổi những gì agent của run đọc. Builder và Reviewer nhận `context.spec`: các yêu cầu mà tiêu chí của việc đó trỏ tới (mọi yêu cầu của các story trong run với review toàn nhánh), toàn bộ tiêu chí thành công và phần không làm. `status` hiện spec, digest và các story.

## Trả lời yêu cầu

Mỗi yêu cầu có mã `Y-xx`. `status`, `inbox` và thông báo đều in kèm dòng `Command — ...` để sao chép.

| Loại | Khi nào | Cách trả lời |
|---|---|---|
| `approval` | `run --await-approval` | `respond ID Y-xx --choice approve` (hoặc `reject`) |
| `decision` | Hết lượt review hoặc tích hợp; Builder cần chọn hướng; **agent gặp sự cố** (crash, quá thời gian, trả lời sai hợp đồng); kiểm tra cuối thất bại | `--choice A --note "hướng xử lý"` để thử lại theo kế hoạch hiện tại, hoặc `--choice B --note "lý do" --plan plan-moi.yaml` để duyệt kế hoạch mới. Khi review bị kẹt ở một số tiêu chí nghiệm thu, yêu cầu còn liệt kê các tiêu chí đó và cho chọn `--choice C --note "vì sao có thể chưa đạt"`: agengo ghi một ngoại lệ (waiver), đánh dấu các finding đang mở của tiêu chí đó là `waived` và review lại task với các tiêu chí trong `context.waived`. Reviewer vẫn phải cho pass phần còn lại, và chỉ con người mới trả lời được C |
| `action` | Thiếu điều kiện bên ngoài, ví dụ lệnh kiểm tra chưa cài, Claude Code chưa đăng nhập | Làm xong việc đó, rồi `respond ID Y-xx --note "đã cài ..."` |
| `information` | Agent cần thêm thông tin | `respond ID Y-xx --note "câu trả lời"` |

Sau khi trả lời, chạy `agengo resume ID`.

## Tích hợp agent và xác thực

**`agengo init`** cài skill agengo vào `.claude/skills/agengo/SKILL.md` (Claude Code) và `.agents/skills/agengo/SKILL.md` (Codex và các agent đọc thư mục này), đồng thời thêm một mục nằm giữa `<!-- agengo:begin -->` và `<!-- agengo:end -->` vào `AGENTS.md` (bỏ qua bằng `--no-agents-md`). Trước khi ghi, `init` kiểm tra điều kiện: dừng khi chưa có git hoặc git cũ hơn 2.31, hoặc thư mục chưa là repo git (đề nghị `git init`, hoặc tự chạy với `--git-init`); và cảnh báo kèm lệnh sửa về Windows gốc, repo nằm trên `/mnt/c` trong WSL2, git bản Windows, chưa có git identity, chưa có commit, chưa có Python dùng được. Cuối cùng nó liệt kê những gì còn thiếu trước lần chạy đầu (agent, công cụ sandbox). Chạy lại sau khi nâng cấp agengo để cập nhật. Nên commit các file này. Với ý tưởng còn sơ khởi, skill dặn agent chạy `agengo spec` trước, đưa từng câu hỏi vào khung chọn nhiều đáp án của agent (`AskUserQuestion` trong Claude Code), và để người dùng tự trả lời và tự duyệt spec.

**Nguyên tắc dự án.** `agengo init` còn tạo `.agengo/principles.md`, một mẫu ngắn gồm bốn mục: **Stack**, **Commands**, **Conventions** và **Never**. Điền những gì áp dụng, bằng ngôn ngữ nào cũng được. agengo gửi file này (đã bỏ các chú thích hướng dẫn) cho agent viết spec (`agengo spec`) và agent lập kế hoạch (`agengo plan`), để chúng dùng đúng lệnh test và quy ước của dự án thay vì đoán, và không hỏi lại những gì file đã chốt. Khi mọi mục còn trống, agengo bỏ qua file; file dài quá 32 KiB thì bị từ chối. Chạy lại `init` không bao giờ ghi đè file này. `init` cũng tạo thư mục trống `.agengo/plans/`, nơi giữ kế hoạch của mỗi run dưới tên `<run-id>.yaml`. Lần đầu, skill đề nghị điền file từ những gì repo cho thấy và chỉ ghi khi bạn đồng ý.

**`--auth subscription|api`** (cho `run` và `plan`, mặc định `subscription`). Claude Code và Codex ưu tiên API key trong biến môi trường hơn gói subscription đã đăng nhập. Ở chế độ `subscription`, agengo xoá `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `OPENAI_API_KEY`, `CODEX_API_KEY`, `GEMINI_API_KEY` và `GOOGLE_API_KEY` khỏi môi trường của mọi agent, kể cả adapter riêng, nhưng giữ `CLAUDE_CODE_OAUTH_TOKEN`. Đăng nhập một lần bằng `claude` rồi `/login`, hoặc `codex login`. `--auth api` giữ nguyên môi trường. Chế độ được lưu theo run nên `resume` dùng lại đúng chế độ đó. Khi lỗi xác thực, việc đó dừng ở một yêu cầu `action` hướng dẫn cách đăng nhập; đăng nhập xong thì chạy `agengo resume ID`.

## Chạy trong container

Với mã hoặc agent không tin cậy, hoặc trên Windows (Claude Code không có sandbox ở đó), hãy chạy agengo trong container hoặc VM. Container là ranh giới: nó chỉ chứa repo và đăng nhập của agent, không có gì khác từ máy bạn, và tường lửa giới hạn nơi nó gửi được dữ liệu. Cách này bao phủ mọi agent (cả Codex và `agy`) và lệnh trong plan, thứ mà `--sandbox` chưa giam.

[docs/devcontainer](../devcontainer/README.md) có một bản mẫu (chưa chạy thử đầy đủ): `Dockerfile`, `devcontainer.json` và script tường lửa chỉ cho phép GitHub và một danh sách host ngắn. Chép nó thành `.devcontainer/` rồi thêm công cụ của dự án. Trong container vẫn nên dùng `--sandbox auto` để agent và lệnh plan chỉ nhận danh sách biến ngắn; sandbox riêng của Claude Code không chạy trong container không đặc quyền nên `auto` sẽ báo một lần. Container không làm repo độc hại thành an toàn: mọi thứ bên trong, kể cả đăng nhập agent trong volume, agent vẫn chạm tới được.

## Giới hạn bảo mật

- Lệnh trong kế hoạch (`setup`, `verify`, …) chạy với quyền của bạn. Chỉ chạy kế hoạch bạn đã đọc; `--await-approval` giúp bắt buộc bước duyệt.
- Builder và Reviewer được dùng Bash và, với `--sandbox off`, trên Windows native hoặc với `agy`, **không chạy trong sandbox**. Worktree tách thư mục làm việc nhưng dùng chung `.git` với repo, nên về lý thuyết agent có thể đọc hoặc sửa ref và file trạng thái. Các bước kiểm tra sau mỗi lượt (HEAD, index, phạm vi `owns`, SHA, ref `agengo/<run>`) bắt được phần lớn sai lệch, nhưng không thay được sandbox. Với mã hoặc agent không tin cậy, hãy chạy agengo trong container hoặc VM.
- `--sandbox auto` (hoặc `strict`) bật sandbox của Claude Code cho Builder và Reviewer khi nó chạy được (bubblewrap và socat trên Linux, Seatbelt trên macOS, không có trên Windows native) và chỉ đưa cho agent một danh sách ngắn biến môi trường thay vì toàn bộ. Đây là mặc định; `--sandbox off` để tắt. Lệnh trong plan cũng nhận danh sách ngắn này (không kèm API key) và trên Linux có `bubblewrap` chạy với hệ thống file chỉ đọc (trừ worktree và cache), thư mục credential bị ẩn, lệnh kiểm tra không có mạng; trên macOS và Windows chưa giam được nên `strict` từ chối chạy chúng; agent khác Claude Code chưa có sandbox từ agengo. Chi tiết: [Sandbox](tra-cuu.md#sandbox).
- Các lệnh Git của chính agengo chạy với hook và `core.fsmonitor` bị tắt, nên hook do agent cài vào không bao giờ chạy bên trong agengo. Trong lúc chạy, agengo còn theo dõi `config`, `config.worktree`, `hooks/` và `info/attributes` của repo: nếu chúng thay đổi trong một lượt agent hoặc một lệnh kiểm tra, kết quả bị từ chối và task chờ một yêu cầu `action`. Hãy xem lại các file đó, xoá những gì bạn không tự thêm, rồi `respond` và `resume`; trạng thái lúc đó trở thành mốc mới. Lệnh setup tự cài hook (ví dụ husky hoặc pre-commit) sẽ kích hoạt việc này một lần.
- Nếu một nhánh hoặc tag của bạn (ngoài `agengo/` và `agengo-work/`) bị dịch chuyển trong lúc agent đang chạy, agengo in cảnh báo kèm lệnh `git reflog` để kiểm tra. Run không bị dừng, vì có thể chính bạn đang commit trong cùng repo.
- Lệnh con nhận đủ biến môi trường của bạn, kể cả token.
- agengo không bao giờ push và không sửa nhánh hiện tại của bạn.

## Quy ước

### Bố cục repository

```
<repo>/
├── .agengo/                       # hãy commit thư mục này: nó ghi lại những gì đã quyết và đã lên kế hoạch
│   ├── principles.md              # stack, lệnh, quy ước của dự án, và những gì agent không được làm
│   ├── spec.yaml                  # spec đã duyệt (đầu ra mặc định của `agengo spec --idea`)
│   └── plans/
│       ├── p1-admin.yaml          # mỗi run một kế hoạch, đặt tên theo run ID
│       └── p2-voucher.yaml
├── .claude/skills/agengo/SKILL.md # do `agengo init` cài (Claude Code)
├── .agents/skills/agengo/SKILL.md # do `agengo init` cài (Codex và agent khác)
├── AGENTS.md                      # có thêm một mục ngắn về agengo
└── … code của bạn
```

Ngoài thư mục làm việc:

- `.git/agengo/state.sqlite3`: trạng thái run, gồm bản sao mọi phiên bản kế hoạch đã duyệt và spec. Không commit.
- `~/.cache/agengo/worktrees` (`%LOCALAPPDATA%\agengo\worktrees` trên Windows, hoặc `AGENGO_WORKTREES`): worktree tạm, bị xóa sau khi bàn giao hoặc bằng `agengo clean`.

File kế hoạch chỉ là đầu vào của run. Khi run đã bắt đầu, cơ sở dữ liệu trạng thái giữ bản sao riêng, nên sửa hay ghi đè file không làm thay đổi run đang chạy; muốn đổi thì dùng `agengo amend`.

Mặc định mỗi repository một spec. Với một dòng sản phẩm thứ hai độc lập, truyền `-o .agengo/specs/<tên>.yaml`.

### Đặt tên

| Đối tượng | Quy ước | Ví dụ |
|---|---|---|
| Run ID | `<giai-đoạn>-<phạm-vi>`, chữ thường, ngắn | `p1-admin`, `p2-voucher`, `fix-login` |
| File kế hoạch | `.agengo/plans/<run-id>.yaml` | `.agengo/plans/p1-admin.yaml` |
| Nhánh | `agengo/<run-id>`, do agengo tạo | `agengo/p1-admin` |
| Task ID | cụm danh từ hoặc động từ ngắn dạng kebab-case, không trùng trong kế hoạch | `admin-login`, `voucher-api` |

Không có `--id`, `agengo run` đặt tên run theo file kế hoạch nằm trong `.agengo/plans/`, để kế hoạch, nhánh và `status`/`inbox`/`metrics` dùng chung một tên. Kế hoạch ở chỗ khác (như `plan.yaml` dùng lại) hoặc tên file không phải run ID hợp lệ thì agengo tự sinh. Nếu đã có run trùng tên, agengo dừng và gợi ý `resume` hoặc `--id`.

Các ID do agengo cấp không bao giờ bị đổi tên hay dùng lại: `US-n` (story), `FR-n` (yêu cầu), `SC-n` (tiêu chí thành công), `Q-n` (câu hỏi), `AC-n` (tiêu chí nghiệm thu), `F-nn` (finding review), `Y-xx` (yêu cầu gửi con người).

### Chia task

- **Một task, một thay đổi review được.** Nếu reviewer không thể đánh giá trong một lần ngồi, hãy tách ra.
- **`owns` rời nhau thì mới song song.** Các task dùng chung file sẽ chạy lần lượt, dù `--jobs` cho phép bao nhiêu. Code chia theo tính năng (`routers/admin.py`, `schemas/admin.py`, `tests/test_admin.py`) chạy song song được; một file `main.py` lớn mà task nào cũng sửa thì không.
- **Phần đăng ký dùng chung để cuối.** Khi các tính năng phải được nối vào một file chung (index router, `main.py`), hãy cho phần nối đó một task nhỏ riêng, `depends` vào các task tính năng.
- **Lệnh kiểm tra là lệnh thật.** `verify` dùng lệnh test của chính dự án, ghi trong `.agengo/principles.md`, và chạy trong vài phút.

### Quyết định ghi ở đâu

| Câu hỏi là về… | Ghi bằng | Vì sao |
|---|---|---|
| Người dùng nhận được gì (phạm vi, hành vi, ưu tiên) | `agengo spec .agengo/spec.yaml --decision "…"`, xem các thay đổi nó liệt kê, rồi `agengo plan --spec .agengo/spec.yaml --approve-spec <mã>` | Spec là nơi duy nhất ghi quyết định về sản phẩm (D6) |
| Cách build hoặc kiểm tra, không đổi gì với người dùng | `agengo plan … --context "…"` | Không phải câu hỏi của người dùng; hãy nói rõ đã quyết gì |
| Một task bị chặn trong lúc chạy | `agengo respond`, `agengo resolve` hoặc `agengo amend` | Được ghi gắn với run (D7) |
