<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
  <img src="assets/logo.svg" alt="agengo" height="96">
</picture>

**Điều phối agent lập trình AI (Claude Code) ngay trên máy bạn: viết code, kiểm tra, review và tích hợp trong Git worktree riêng biệt, chỉ bàn giao khi mọi kiểm tra đạt.**

[![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)](https://www.rust-lang.org)
[![CI](https://github.com/nguyentan510/agengo/actions/workflows/ci.yml/badge.svg)](https://github.com/nguyentan510/agengo/actions/workflows/ci.yml)
[![Nền tảng: Linux · macOS · Windows (thử nghiệm)](https://img.shields.io/badge/n%E1%BB%81n%20t%E1%BA%A3ng-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows%20(th%E1%BB%AD%20nghi%E1%BB%87m)-blue)](docs/vi/huong-dan.md#yêu-cầu)
[![Claude Code](https://img.shields.io/badge/agent-Claude%20Code-d97757)](https://claude.com/claude-code)
[![crates.io](https://img.shields.io/crates/v/agengo?logo=rust)](https://crates.io/crates/agengo)
[![npm](https://img.shields.io/npm/v/agengo?logo=npm)](https://www.npmjs.com/package/agengo)

[Tính năng](#tính-năng) · [Cách hoạt động](#cách-hoạt-động) · [Bắt đầu nhanh](#bắt-đầu-nhanh) · [Tài liệu](docs/README.md) · [Câu hỏi thường gặp](#câu-hỏi-thường-gặp) · [English](README.md)

</div>

> Bản tiếng Việt. Bản chính bằng tiếng Anh: [README.md](README.md). Output của CLI dùng tiếng Anh; nghĩa các nhãn và thuật ngữ có trong [bảng thuật ngữ](docs/glossary.md).

---

**agengo** là công cụ dòng lệnh (CLI) mã nguồn mở viết bằng Rust, giúp bạn giao việc cho **agent lập trình AI** một cách có kiểm soát. Bạn viết kế hoạch gồm các đầu việc nhỏ. Với mỗi việc, agengo giao cho một **Builder** viết code, chạy lệnh kiểm tra của bạn, nhờ một **Reviewer** độc lập soát lại theo tiêu chí nghiệm thu, rồi gộp vào một nhánh Git riêng. Kết quả là nhánh `agengo/<run-id>` đã qua kiểm tra, sẵn sàng để bạn xem và merge. Nhánh `main` của bạn không bị động tới.

> Phù hợp khi bạn muốn dùng Claude Code hoặc một agent AI khác cho **nhiều việc cùng lúc**, nhưng vẫn cần **phạm vi rõ ràng, kiểm thử bắt buộc, review độc lập và con người quyết định ở các điểm quan trọng**.

## Vì sao cần agengo?

Chạy một agent AI trực tiếp trên repo thì nhanh, nhưng khó kiểm soát: agent có thể sửa lan sang file không liên quan, tự báo "xong" khi test còn đỏ, hoặc làm hỏng nhánh đang dùng. agengo thêm một lớp điều phối có kiểm chứng:

| Chạy agent trực tiếp | Chạy qua agengo |
|---|---|
| Agent sửa bất kỳ file nào | Mỗi việc chỉ được sửa các đường dẫn khai báo trong `owns`. Sửa ra ngoài là bị chặn |
| "Xong" theo lời agent | "Xong" khi lệnh `verify` của bạn đạt trên một worktree sạch |
| Agent tự review code của mình | Reviewer riêng phải xác nhận đúng commit SHA được giao |
| Làm thẳng trên nhánh hiện tại | Mỗi lượt có worktree riêng; kết quả gộp vào nhánh `agengo/<run-id>` |
| Gián đoạn là mất dấu | Trạng thái lưu trong SQLite; `resume` chạy tiếp đúng chỗ dừng, kể cả sau Ctrl‑C |
| Hỏi đáp rải rác trong chat | Hộp quyết định (`agengo inbox`) với mã `Y-xx`, kèm sẵn câu lệnh để trả lời |

## Nguyên tắc

agengo không viết code; nó quyết định khi nào kết quả của agent được chấp nhận. Tám quy tắc định nghĩa agengo, và không tuỳ chọn hay preset nào được nới chúng:

1. **Nhánh của bạn không bao giờ bị động tới.** Kết quả chỉ nằm trên `agengo/<run-id>`; agengo không merge vào `main` và không push.
2. **Xong nghĩa là đã kiểm tra.** Lệnh `verify` của bạn phải đạt trên worktree sạch, và `final_verify` phải đạt trên nhánh cuối.
3. **Không ai tự review việc của mình.** Một Reviewer riêng kiểm tra đúng commit. Review có thể nhẹ hơn, nhưng không thể tắt.
4. **Phạm vi được cưỡng chế.** Mỗi việc chỉ sửa các đường dẫn trong `owns`; các việc chồng phạm vi không bao giờ chạy cùng lúc.
5. **Con người quyết, agent đề xuất.** Câu hỏi spec, các lần duyệt và yêu cầu `Y-xx` do con người trả lời. Bạn có thể ủy quyền các quyết định review cho điều phối viên qua `.agengo/frame.yaml`; ý định, ngoại lệ (lựa chọn C), kiểm tay và merge không bao giờ được ủy quyền.
6. **Mỗi quyết định một nơi ghi.** Quyết định về sản phẩm nằm trong spec đã duyệt, khóa bằng digest.
7. **Run nào cũng tiếp tục và kiểm toán được.** Trạng thái lưu bền; mỗi lượt giữ request, kết quả, thời gian, token và chi phí.
8. **Agent nào cũng được, một giao thức.** agengo ghi lại model và chi phí agent báo; nó không chọn thay bạn.

agengo giữ file của nó trong một thư mục, để gốc repo vẫn là của bạn:

```
.agengo/
├── principles.md        # stack, lệnh và quy ước của dự án, agent viết spec và kế hoạch sẽ đọc
├── spec.yaml            # spec đã duyệt, từ `agengo spec --idea`
└── plans/
    └── p1-admin.yaml    # mỗi run một kế hoạch, đặt tên theo run ID → nhánh agengo/p1-admin
```

agengo **không phải** là sandbox, bộ sinh code, CI hay bộ định tuyến model, và không có chế độ nào giao việc chưa qua review. Các bất biến đầy đủ và cách đánh giá một đề xuất thay đổi nằm trong [CONTRIBUTING](CONTRIBUTING.md#the-invariants) (tiếng Anh); bố cục repo và quy ước đặt tên nằm trong [hướng dẫn](docs/vi/huong-dan.md#quy-ước).

## Tính năng

- 🤖 **Quy trình nhiều agent:** Builder → kiểm tra → Reviewer → tích hợp → kiểm tra cuối. Claude Code, Codex và Antigravity chạy theo tên bằng đăng nhập subscription riêng, còn agent khác qua [giao thức adapter JSON](docs/vi/tra-cuu.md#giao-thức-adapter).
- 🌳 **Cô lập bằng Git worktree:** mỗi lượt build, review, tích hợp có một worktree riêng. Worktree được dọn tự động khi xong.
- ⚡ **Chạy song song an toàn:** `--jobs N` chạy nhiều việc cùng lúc; các việc có phạm vi file chồng nhau tự được xếp lần lượt. Thứ tự phụ thuộc (`depends`) được tôn trọng.
- ✅ **Kiểm chứng bắt buộc:** lệnh `verify` của từng việc, `integration_verify` sau mỗi lần gộp, `final_verify` trước khi bàn giao.
- 🔍 **Review có hồ sơ:** các finding (`F-01`, …) gắn với tiêu chí nghiệm thu, có mức độ nghiêm trọng và được theo dõi qua các vòng sửa. Chỉ finding `critical` và `high` mới chặn; `medium` và `low` được giữ lại làm ghi chú tham khảo cho bạn. Có thể bật thêm review toàn nhánh, và `quality.verify_findings` để một agent khác thử bác bỏ finding chặn trước khi trả việc về Builder.
- 💬 **Từ ý tưởng sơ khởi đến spec:** `agengo spec` biến một ý tưởng một dòng thành spec nói rõ cần làm gì (user story, tiêu chí thành công đo được, phần không làm, giả định hiện rõ) bằng vài câu hỏi trắc nghiệm viết bằng lời thường, không bao giờ hỏi chuyện công nghệ. agengo giữ giới hạn số câu hỏi và khóa spec đã duyệt bằng digest. Trong Claude Code, câu hỏi hiện thành lựa chọn bấm được.
- 🧑‍⚖️ **Con người giữ quyết định:** duyệt kế hoạch trước khi chạy, chọn hướng A/B, sửa kế hoạch có phiên bản (`amend`), tạm dừng hoặc tiếp tục từng việc.
- 🧬 **Cổng chất lượng:** phát hiện hàm Python trùng lặp bằng tree-sitter (`off`/`warn`/`block`), cộng với các lệnh lint hoặc test bạn khai báo thêm.
- 💾 **Bền vững khi có sự cố:** trạng thái giao dịch trong SQLite, khoá chống hai tiến trình cùng chạy một run, timeout và giới hạn output cho agent.
- 📊 **Minh bạch chi phí:** `status --json` ghi lại từng lượt (request, kết quả, thời gian, token, chi phí); `agengo metrics` cộng dồn token và chi phí theo vai trò và theo đầu việc, với Claude Code hoặc bất kỳ adapter nào báo [`usage`](docs/vi/tra-cuu.md#số-liệu-token-và-chi-phí-tuỳ-chọn).
- 🎯 **Bằng chứng về độ tin cậy:** `agengo metrics` còn báo tỉ lệ đạt ngay lượt review đầu, số vòng review, số lần thất bại ở cổng tích hợp và ở review, finding theo trạng thái và mức độ, và kết quả theo từng model; `agengo metrics --all` cộng dồn các số liệu đó cho mọi run trong repo, để bạn so sánh agent và model. Xem [Số liệu](docs/vi/tra-cuu.md#số-liệu).

## Cách hoạt động

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/workflow.vi-dark.svg">
  <img src="assets/workflow.vi.svg" alt="Quy trình agengo: plan, build, verify, review, integrate, deliver, kèm hộp quyết định cho con người">
</picture>

Mỗi đầu việc đi qua các trạng thái `pending → building → ready_review → reviewing → passed → integrated`. Khi vướng (hết lượt review, agent gặp sự cố, thiếu điều kiện), việc chuyển sang `blocked` và agengo hỏi bạn qua một yêu cầu có mã `Y-xx`. Các việc độc lập vẫn tiếp tục chạy.

## Bắt đầu nhanh

**Yêu cầu:** Linux (gồm WSL2 và dev container) là môi trường tham chiếu, macOS được hỗ trợ, Windows gốc ở mức thử nghiệm (xem [Nền tảng](docs/vi/nen-tang.md)); Git 2.31+, và một agent lập trình đã đăng nhập: [Claude Code](https://claude.com/claude-code), Codex hoặc Antigravity (hoặc agent riêng qua `--agent`). Cài nhiều agent thì chạy `agengo agent use TÊN` một lần; `agengo config set think.model …` đặt model mạnh hơn cho lập kế hoạch và review, model rẻ hơn cho build. Có binary build sẵn cho Linux và macOS (x64, arm64) và Windows (x64); chọn một trong các cách cài:

```bash
npm install -g agengo          # hoặc dùng thử không cần cài: npx agengo --help
```

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/nguyentan510/agengo/releases/latest/download/agengo-installer.sh | sh
```

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/nguyentan510/agengo/releases/latest/download/agengo-installer.ps1 | iex"  # Windows
```

```bash
cargo install agengo --locked  # build từ mã nguồn, cần Rust 1.90+ và trình biên dịch C
```

Viết kế hoạch `.agengo/plans/demo.yaml`:

```yaml
schema_version: 1
goal: Thêm hàm chào
tasks:
  - id: greet
    goal: Add greet(name) to src/greet.py returning "Hello, <name>!".
    owns: [src/greet.py, tests/test_greet.py]
    acceptance: ["greet('An') returns 'Hello, An!'"]
    verify: [["python3", "-m", "pytest", "-q", "tests/test_greet.py"]]
final_verify: [["python3", "-m", "pytest", "-q"]]
```

Chạy và theo dõi:

Một tiêu chí cũng có thể là object gắn với một lệnh kiểm tra: `{id: A1, text: "…", check: ["python3", "-m", "pytest", "-q", "tests/test_greet.py"]}`. `check` là một lệnh trong `verify` của task, hoặc `manual`; `agengo report` sẽ hiện từng tiêu chí là `machine_proven` hoặc `manual_pending`.

```bash
agengo init                                          # một lần cho mỗi repo: skill, .agengo/principles.md, .agengo/plans/
agengo plan --file .agengo/plans/demo.yaml --brief   # kiểm tra kế hoạch, chưa gọi agent
agengo run .agengo/plans/demo.yaml --id demo         # build → review → tích hợp → bàn giao
agengo status demo                                   # tiến độ
agengo inbox demo                                    # các yêu cầu đang chờ bạn, kèm lệnh trả lời
git log --oneline main..agengo/demo                      # xem kết quả trước khi merge
```

<img src="assets/demo-terminal.png" alt="Output thật của agengo sau một lần chạy với Claude Code" width="100%">

Không chắc bước kế tiếp là gì? `agengo go` xem repo đang ở đâu rồi làm hoặc in đúng bước kế tiếp (`agengo go "app đặt lịch cho tiệm cắt tóc"` bắt đầu spec), dừng ở mỗi cổng duyệt; `agengo inbox demo --next` cho biết yêu cầu cần trả lời trước.

Chưa có kế hoạch? Nhờ agent soạn nháp: `agengo plan --goal "Thêm API đăng nhập" --format yaml > .agengo/plans/p1-login.yaml`. Mới chỉ có ý tưởng? Chốt nó trước bằng `agengo spec --idea "app đặt lịch cho tiệm cắt tóc"` (ghi ra `.agengo/spec.yaml`), rồi soạn kế hoạch buộc phải phủ spec đó bằng `agengo plan --spec .agengo/spec.yaml` (xem [Làm rõ ý tưởng](docs/vi/huong-dan.md#làm-rõ-ý-tưởng)).

Đặt tên mỗi run theo dạng `<giai-đoạn>-<phạm-vi>` (`p1-login`, `p2-voucher`) và đặt tên file kế hoạch theo run đó, để kế hoạch, nhánh `agengo/<run-id>` và các báo cáo dùng chung một tên.

👉 Xem đầy đủ trong **[Hướng dẫn sử dụng](docs/vi/huong-dan.md)**: định dạng kế hoạch, mọi lệnh, quy trình, giao thức adapter và bảo mật.

## Trường hợp sử dụng

- **Chia một tính năng lớn thành nhiều việc nhỏ** có phụ thuộc, để agent làm song song mà không giẫm chân nhau.
- **Tự động hoá việc lặp lại** trên nhiều module (thêm test, nâng phiên bản API, sửa cảnh báo lint), mỗi module một việc có `verify` riêng.
- **Thử nghiệm agent AI trong đội** với rào chắn rõ ràng: phạm vi file, test bắt buộc, review độc lập, người duyệt kế hoạch.
- **Tích hợp agent nội bộ** vào cùng quy trình qua adapter JSON đơn giản (stdin/stdout).

## Câu hỏi thường gặp

**agengo dùng gói subscription Claude/ChatGPT hay API key?**
Dùng subscription. Mặc định (`--auth subscription`), agengo xoá `ANTHROPIC_API_KEY`, `OPENAI_API_KEY` và các biến tương tự khỏi môi trường của agent, vì Claude Code và Codex sẽ ưu tiên tính tiền theo key nếu thấy nó. Chỉ cần đăng nhập một lần bằng CLI của agent (`claude` rồi `/login`, hoặc `codex login`). Muốn dùng API key thì thêm `--auth api`.

**Làm sao để Claude Code hay Codex biết mà gọi agengo?**
Chạy `agengo init` trong repo. Lệnh này cài skill agengo mà cả hai agent đều nạp, mô tả khi nào nên giao việc cho agengo và cách điều khiển một run.

**agengo có tự merge vào `main` hoặc push lên remote không?**
Không. agengo chỉ tạo và cập nhật nhánh cục bộ `agengo/<run-id>`, không bao giờ push. Bạn tự quyết định merge.

**Có dùng được agent khác ngoài Claude Code không?**
Có. `--agent codex` và `--agent agy` chạy Codex và Antigravity bằng đăng nhập riêng của chúng, `agengo agent use TÊN` giữ lựa chọn cho repo, và nền tảng nào bảo trì thì đổi bằng `--agent` hoặc `agengo resume ID --agent TÊN`. Agent khác: truyền `--agent <executable>`: agengo gửi yêu cầu JSON qua stdin và nhận kết quả JSON từ stdout. Xem [giao thức adapter](docs/vi/tra-cuu.md#giao-thức-adapter).

**Agent bị treo hoặc lỗi giữa chừng thì sao?**
Mỗi lượt có timeout (`--timeout`, mặc định 900 giây). Khi agent lỗi, quá thời gian hoặc trả lời sai định dạng, việc đó chuyển sang `blocked` kèm yêu cầu `Y-xx`. Bạn trả lời bằng `agengo respond`, rồi `agengo resume`.

**Dữ liệu được lưu ở đâu?**
Nguyên tắc dự án, spec và kế hoạch nằm trong `.agengo/`; hãy commit thư mục này. Trạng thái run nằm trong `.git/agengo/state.sqlite3` của repo, gồm cả bản sao mỗi kế hoạch đã duyệt, nên ghi đè file kế hoạch không làm thay đổi run. Worktree tạm nằm trong `~/.cache/agengo/worktrees` (trên Windows là `%LOCALAPPDATA%\agengo\worktrees`; đổi được qua `AGENGO_WORKTREES`) và được dọn sau khi bàn giao, hoặc bằng `agengo clean <run>`.

**Có an toàn để chạy trên mã không tin cậy không?**
agengo kiểm tra phạm vi file, commit SHA, index và nhánh sau mỗi lượt, bỏ qua Git hook trong các lệnh của chính nó và dừng run nếu agent sửa hook hoặc cấu hình Git của repo, nhưng **không phải sandbox**. Agent có quyền Bash. Với mã hoặc agent không tin cậy, hãy chạy trong container hoặc VM. Xem [giới hạn bảo mật](docs/vi/huong-dan.md#giới-hạn-bảo-mật).

**Có chạy trên Windows không?**
Chạy được ở mức thử nghiệm trên Windows 10/11 (x64), nhưng chúng tôi khuyên dùng WSL2: Claude Code không có sandbox trên Windows gốc, và `agengo doctor` sẽ cảnh báo (không chặn). Xem [Nền tảng](docs/vi/nen-tang.md). Trên Windows gốc, Claude Code cần [Git for Windows](https://git-scm.com/downloads/win). Adapter riêng (`--agent`) phải là file `.exe`, `.cmd` hoặc `.bat`.

**Chi phí bao nhiêu?**
Bản thân agengo miễn phí. Chi phí phát sinh từ agent bạn dùng, ví dụ lượt gọi Claude Code. Mỗi việc tốn ít nhất một lượt build và một lượt review; với việc nhỏ, lượt review có thể tốn gần bằng lượt build. `agengo metrics` cho biết số token và chi phí thực tế theo từng vai trò và từng đầu việc. Việc ghi số liệu này thêm khoảng 1 ms mỗi lượt và không phát sinh lệnh gọi API nào. Để biết review khiến bạn tốn bao nhiêu cho việc làm lại, `agengo metrics ID` còn cho biết bao nhiêu việc đạt ngay lượt review đầu và mỗi việc đã tích hợp tốn bao nhiêu lượt build; `agengo metrics --all` cộng chi phí và tỉ lệ đạt ngay lượt review đầu qua các run và theo từng model. Các báo cáo này chỉ đọc cơ sở dữ liệu trạng thái.

## Tài liệu

| Tài liệu | Khi nào đọc |
|---|---|
| [Hướng dẫn sử dụng](docs/vi/huong-dan.md) | Bạn muốn làm một việc: cài đặt, chạy, trả lời yêu cầu, nối agent |
| [Tra cứu](docs/vi/tra-cuu.md) | Bạn cần cú pháp chính xác: lệnh, định dạng kế hoạch, giao thức adapter, số liệu |
| [Bảng thuật ngữ](docs/glossary.md) | Một thuật ngữ hoặc nhãn output CLI chưa rõ |
| [CONTRIBUTING](CONTRIBUTING.md) · [Kiến trúc](docs/architecture.md) | Bạn muốn thay đổi agengo (tiếng Anh) |
| [CHANGELOG](CHANGELOG.md) · [Mục lục tài liệu](docs/README.md) | Bạn nâng cấp, hoặc muốn xem toàn bộ danh sách |

## Phát triển

Cách build, test và đề xuất thay đổi nằm trong [CONTRIBUTING](CONTRIBUTING.md) (tiếng Anh).

---

<sub>Từ khoá: điều phối agent AI · AI coding agent orchestrator · Claude Code · multi-agent · tự động hoá lập trình · code review tự động · git worktree · human-in-the-loop · Rust CLI</sub>
