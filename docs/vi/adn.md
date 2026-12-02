# ADN của agengo

Trang này là nền tảng chung cho mọi người dùng, mở rộng hoặc suy luận về agengo: cả con người lẫn các coding agent làm việc trong repository đã cài agengo. Trang nói rõ agengo cam kết điều gì, quy tắc nào không bao giờ được nới, repository được bố trí ra sao, đặt tên thế nào, và cách đánh giá một đề xuất thay đổi. Bản gốc tiếng Anh: [The agengo DNA](../dna.md).

## Trong một câu

**agengo biến chữ "xong" của coding agent thành bằng chứng:** mỗi task được build trong worktree riêng, chạy qua lệnh kiểm tra của bạn, được một agent thứ hai review, rồi merge vào một nhánh để bạn xem, trước khi bất cứ thứ gì chạm tới `main`.

agengo không viết code. Nó là bộ điều khiển bao quanh các agent viết code.

## Bạn nhận được gì

| Bạn muốn | agengo mang lại |
|---|---|
| Tin được chữ "xong" | Task chỉ xong khi lệnh kiểm tra của bạn pass và một reviewer độc lập duyệt đúng commit đó |
| Giữ quyền kiểm soát code | Agent chỉ sửa các file mà task sở hữu, trên nhánh do agengo tạo; `main` không bao giờ bị động tới |
| Tự quyết những gì quan trọng | Mọi câu hỏi về sản phẩm và mọi task bị chặn đều đến tay bạn dưới dạng yêu cầu, kèm gợi ý và lệnh để trả lời |
| Không mất gì | Trạng thái run được lưu bền; run nào cũng tiếp tục được sau sự cố hay Ctrl+C |
| Biết đã tốn bao nhiêu | Mỗi lượt ghi lại thời gian, token, chi phí và model |
| Tự chọn agent | Claude Code dùng được ngay; agent bất kỳ cắm vào qua giao thức JSON |

## Các bất biến

Những quy tắc này định nghĩa agengo. Một thay đổi làm yếu bất kỳ quy tắc nào không phải là cải tiến agengo, mà là một công cụ khác. Đề xuất nhắc tới chúng theo số hiệu.

| # | Bất biến | Ý nghĩa thực tế |
|---|---|---|
| **D1** | **Nhánh của bạn không bao giờ bị động tới.** | Kết quả chỉ nằm trên `af/<run-id>`. agengo không merge vào `main` và không push. Merge là quyết định của bạn. |
| **D2** | **Xong nghĩa là đã kiểm tra.** | Task chỉ pass khi các lệnh `verify` pass trong worktree sạch; run chỉ được bàn giao khi `final_verify` pass trên nhánh cuối. |
| **D3** | **Không ai tự review việc của mình.** | Một Reviewer riêng kiểm tra đúng SHA commit theo tiêu chí nghiệm thu. Có thể làm review nhẹ hơn (ít vòng hơn, bỏ review toàn nhánh), nhưng không thể tắt. |
| **D4** | **Phạm vi được cưỡng chế, không phải nhờ vả.** | Task chỉ được sửa các đường dẫn trong `owns`. Thay đổi ngoài phạm vi bị từ chối. Các task có phạm vi chồng nhau không bao giờ chạy cùng lúc. |
| **D5** | **Con người quyết, agent đề xuất.** | Câu trả lời cho câu hỏi spec, việc duyệt spec, duyệt kế hoạch và các yêu cầu `Y-xx` đến từ con người. Agent, kể cả agent đang điều khiển agengo, không bao giờ trả lời thay người dùng. |
| **D6** | **Mỗi quyết định một nơi ghi.** | Người dùng nhận được gì thì quyết trong spec, được `--approve` khóa bằng digest; mọi chỉnh sửa đều xóa trạng thái đã duyệt. Lựa chọn kỹ thuật nằm trong kế hoạch hoặc `--context`. Lịch sử run nằm trong cơ sở dữ liệu trạng thái. |
| **D7** | **Run nào cũng tiếp tục và kiểm toán được.** | Trạng thái được ghi theo giao dịch; `resume` chạy tiếp từ chỗ dừng; mỗi lượt giữ request, kết quả, thời gian và mức sử dụng. |
| **D8** | **Agent nào cũng được, một giao thức.** | agengo không chọn, định tuyến hay định giá model. Nó đọc những gì agent báo (`usage.model`, `cost_usd`) và ghi lại. |

## agengo không phải là

- **Không phải sandbox.** Nó kiểm tra phạm vi, SHA và trạng thái Git sau mỗi lượt, nhưng agent vẫn chạy được lệnh. Với code không tin cậy, hãy dùng container hoặc VM. Xem [giới hạn bảo mật](huong-dan.md#giới-hạn-bảo-mật).
- **Không phải công cụ sinh code.** Agent viết code; agengo quyết định khi nào kết quả được chấp nhận.
- **Không phải CI.** Nó chạy lệnh kiểm tra trước khi con người xem kết quả; CI của bạn vẫn chạy sau khi bạn merge.
- **Không phải bộ định tuyến model.** Chọn model trong agent hoặc adapter của bạn; agengo báo lại model đã dùng.
- **Không có lối tắt bỏ qua review.** Không có chế độ nào bàn giao việc chưa review (D3).

## Quy trình

```
ý tưởng ──spec──▶ .agengo/spec.yaml ──plan──▶ .agengo/plans/<run-id>.yaml ──run──▶ af/<run-id> ──bạn──▶ main
           ▲ câu hỏi                  ▲ câu hỏi                    ▲ yêu cầu Y-xx
           └──────────────── con người trả lời (D5) ───────────────┘
```

1. **Spec** (tuỳ chọn, cho ý tưởng còn thô): `agengo spec --idea "..."` chỉ hỏi những câu làm thay đổi kết quả, rồi bạn duyệt.
2. **Kế hoạch**: các task nhỏ, mỗi task có `owns`, `acceptance` và `verify`, cùng `final_verify`. Kiểm tra bằng `agengo plan --file … --brief`.
3. **Chạy**: Builder → kiểm tra → Reviewer → tích hợp, từng task, song song khi phạm vi cho phép.
4. **Bàn giao**: bạn xem `af/<run-id>` và tự merge.

## Bố cục repository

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

- `.git/agent-flow/state.sqlite3`: trạng thái run, gồm bản sao mọi phiên bản kế hoạch đã duyệt và spec. Không commit.
- `~/.cache/agengo/worktrees` (`%LOCALAPPDATA%\agengo\worktrees` trên Windows, hoặc `AGENGO_WORKTREES`): worktree tạm, bị xóa sau khi bàn giao hoặc bằng `agengo clean`.

File kế hoạch chỉ là đầu vào của run. Khi run đã bắt đầu, cơ sở dữ liệu trạng thái giữ bản sao riêng, nên sửa hay ghi đè file không làm thay đổi run đang chạy; muốn đổi thì dùng `agengo amend`.

Mặc định mỗi repository một spec. Với một dòng sản phẩm thứ hai độc lập, truyền `-o .agengo/specs/<tên>.yaml`.

## Đặt tên

| Đối tượng | Quy ước | Ví dụ |
|---|---|---|
| Run ID | `<giai-đoạn>-<phạm-vi>`, chữ thường, ngắn | `p1-admin`, `p2-voucher`, `fix-login` |
| File kế hoạch | `.agengo/plans/<run-id>.yaml` | `.agengo/plans/p1-admin.yaml` |
| Nhánh | `af/<run-id>`, do agengo tạo | `af/p1-admin` |
| Task ID | cụm danh từ hoặc động từ ngắn dạng kebab-case, không trùng trong kế hoạch | `admin-login`, `voucher-api` |

Không có `--id`, `agengo run` đặt tên run theo file kế hoạch nằm trong `.agengo/plans/`, để kế hoạch, nhánh và `status`/`inbox`/`metrics` dùng chung một tên. Kế hoạch ở chỗ khác (như `plan.yaml` dùng lại) hoặc tên file không phải run ID hợp lệ thì agengo tự sinh. Nếu đã có run trùng tên, agengo dừng và gợi ý `resume` hoặc `--id`.

Các ID do agengo cấp không bao giờ bị đổi tên hay dùng lại: `US-n` (story), `FR-n` (yêu cầu), `SC-n` (tiêu chí thành công), `Q-n` (câu hỏi), `AC-n` (tiêu chí nghiệm thu), `F-nn` (finding review), `Y-xx` (yêu cầu gửi con người).

## Chia task

- **Một task, một thay đổi review được.** Nếu reviewer không thể đánh giá trong một lần ngồi, hãy tách ra.
- **`owns` rời nhau thì mới song song.** Các task dùng chung file sẽ chạy lần lượt, dù `--jobs` cho phép bao nhiêu. Code chia theo tính năng (`routers/admin.py`, `schemas/admin.py`, `tests/test_admin.py`) chạy song song được; một file `main.py` lớn mà task nào cũng sửa thì không.
- **Phần đăng ký dùng chung để cuối.** Khi các tính năng phải được nối vào một file chung (index router, `main.py`), hãy cho phần nối đó một task nhỏ riêng, `depends` vào các task tính năng.
- **Lệnh kiểm tra là lệnh thật.** `verify` dùng lệnh test của chính dự án, ghi trong `.agengo/principles.md`, và chạy trong vài phút.

## Quyết định ghi ở đâu

| Câu hỏi là về… | Ghi bằng | Vì sao |
|---|---|---|
| Người dùng nhận được gì (phạm vi, hành vi, ưu tiên) | `agengo spec .agengo/spec.yaml --decision "…"`, xem các thay đổi nó liệt kê, rồi `agengo plan --spec .agengo/spec.yaml --approve-spec <mã>` | Spec là nơi duy nhất ghi quyết định về sản phẩm (D6) |
| Cách build hoặc kiểm tra, không đổi gì với người dùng | `agengo plan … --context "…"` | Không phải câu hỏi của người dùng; hãy nói rõ đã quyết gì |
| Một task bị chặn trong lúc chạy | `agengo respond`, `agengo resolve` hoặc `agengo amend` | Được ghi gắn với run (D7) |

## Những từ dễ nhầm

| Thuật ngữ | Nghĩa | Đừng nhầm với |
|---|---|---|
| **lệnh kiểm tra** / lệnh `verify` | Các lệnh argv của chính task (`tasks[].verify`), chạy trước review và lại chạy khi tích hợp | **bộ phản biện finding** |
| **bộ phản biện finding** (vai trò `verify`, `quality.verify_findings`) | Một agent tuỳ chọn, cố bác bỏ các finding review đang chặn | Chạy test |
| **spec** | Làm gì và vì sao, bằng lời của người dùng; được duyệt và khóa | **kế hoạch**: công việc được chia thành task ra sao |
| `.agengo/principles.md` | Quy tắc của dự án bạn, gửi cho agent viết spec và kế hoạch | Trang này: quy tắc của chính agengo |

Danh sách thuật ngữ đầy đủ ở [glossary](../glossary.md).

## Đánh giá một đề xuất thay đổi

Mọi đề xuất thay đổi agengo phải trả lời bốn câu:

1. **Nó chạm tới bất biến nào?** Nếu làm yếu một trong D1–D8, đề xuất bị từ chối, trừ khi trang này được sửa trước, có chủ đích và trong pull request riêng.
2. **Nó bớt được bước mà không giấu quyết định?** Ít lệnh hơn thì tốt; một quyết định bị đưa ra âm thầm thì không (D5).
3. **Nó hiện sự thật hay phỏng đoán?** Đầu ra báo những gì agengo biết, như model mà agent đã báo, không phải điều nó giả định.
4. **Đã có tài liệu chưa?** Tiếng Anh trước (README, [guide](../guide.md), [glossary](../glossary.md), skill trong `specs/skill/SKILL.md`), rồi đến bản dịch tiếng Việt.

### Các quyết định đến nay

| Đề xuất | Quyết định | Lý do |
|---|---|---|
| Gom file của agengo vào `.agengo/` (`principles.md`, `spec.yaml`, `plans/`) | Chấp nhận | Gốc repository gọn, mỗi run một file kế hoạch |
| Đặt tên run `<giai-đoạn>-<phạm-vi>` và đặt tên file kế hoạch theo run ID | Chấp nhận như quy ước | Kế hoạch, nhánh và báo cáo dùng chung một tên; agengo không ép mẫu |
| Chia code theo tính năng để `owns` không chồng nhau | Chấp nhận như hướng dẫn | Phạm vi chồng nhau đã bị xếp chạy lần lượt (D4); phạm vi rời nhau mới có song song |
| Cho `agengo plan --resolve` ghi thẳng câu trả lời vào spec | Từ chối như đề xuất; giải bằng cách khác | Nó sẽ sửa một spec đã khóa mà không có lần duyệt mới (D5, D6). Thay vào đó `spec --decision` liệt kê những gì đã đổi kèm mã duyệt, `plan --spec --approve-spec MÃ` duyệt đúng phiên bản đó rồi soạn lại, và planner sửa bản nháp trước (`previous_draft`): còn hai lệnh thay vì ba, và lần duyệt gắn với đúng thứ người dùng đã thấy |
| In agent và model khi bắt đầu lệnh | Chấp nhận | `spec`, `plan` và `run` in agent, cách đăng nhập và các giới hạn trước khi agent nào chạy; model được in khi agent báo, vì agengo không chọn model (D8) |
| Preset `--fast` bỏ qua agent review | Từ chối | Nó bàn giao việc chưa review (D3). Được phép làm review nhẹ hơn (`--review-limit`, bỏ review toàn nhánh, `spec --depth quick`) |
| Chế độ `--watch` xem tiến độ và chi phí trực tiếp | Chấp nhận | `status ID --watch` đọc dữ liệu agengo đã ghi; không chạm bất biến nào |
