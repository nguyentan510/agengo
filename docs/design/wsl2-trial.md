# Thử thật agengo và các agent trong WSL2 (2026-12-04)

Máy: Windows + WSL2 Ubuntu-24.04, kernel 6.18.40.1, repo thử trong `~/` của WSL. Không sửa `D:\agengo`, không push. Mọi mục dưới đây là [TT] trừ khi ghi khác.

## Kết quả theo mục

| # | Mục | Kết quả |
|---|---|---|
| 1 | `bwrap` | bubblewrap 0.9.0; `bwrap --ro-bind / / --unshare-all --die-with-parent true` thoát 0, không cần sửa gì. Khóa sysctl `kernel.apparmor_restrict_unprivileged_userns` **không tồn tại** trên kernel WSL; `max_user_namespaces=59737`. Không có sudo nên chưa thử được tình huống user namespace bị chặn |
| 2 | `claude -p` có sandbox | Bản Linux 2.1.333 đã đăng nhập. Với `sandbox.enabled` + `failIfUnavailable` + `autoAllowBashIfSandboxed`, trong git worktree: `cargo build`, `npm ci`, `pytest` (venv), `git add/commit` đều thoát 0. Sandbox có hiệu lực: ghi ngoài cwd bị `Read-only file system`, mạng ra ngoài bị proxy sandbox trả 403 (npm cần allowlist registry). Sandbox **vẫn đọc được** `~/.claude/.credentials.json`. Bản Windows của claude với `failIfUnavailable` báo "Windows sandbox not active (feature gate off)". Mẹo: `--allowedTools Bash "prompt"` nuốt prompt, phải thêm `--` trước prompt |
| 3 | Codex | Bản `codex` trên PATH trong WSL là bản **Windows** và lỗi thiếu `@openai/codex-linux-x64`; đã cài bản Linux 0.174.0. Chưa đăng nhập trong WSL nên **không chạy được `codex exec` thật**; thay bằng `codex sandbox`: mặc định read-only; `workspace-write` ghi cwd được, ghi ngoài và mạng bị chặn. **`git commit` trong git worktree thất bại** ("Unable to create .git/worktrees/<wt>/index.lock: Read-only file system"), thêm `writable_roots=[<repo>/.git]` vẫn thất bại. Chưa thử được khi thiếu bwrap (không có sudo); gói Linux của Codex kèm bwrap riêng nên có thể không phụ thuộc bwrap hệ thống [chưa kiểm chứng] |
| 4 | `agy` | Chỉ có bản Windows `agy.exe` v1.5.23; **không có bản Linux**, trong WSL chỉ gọi qua interop và đòi đăng nhập Google lại. `settings.json` thật ở `C:\Users\<tên>\.gemini\antigravity-cli\settings.json` (tức `/mnt/c/Users/<tên>/.gemini/antigravity-cli/settings.json` trong WSL), nội dung `{"permissions":{"allow":["command(*)"]}}`, tên rule dạng `command(<mẫu>)`. Có cờ `--sandbox`, `--dangerously-skip-permissions`, `--mode accept-edits\|auto\|plan`, `--settings`. Không chạy được prompt thật |
| 5 | Đăng nhập | claude: token ở `~/.claude/.credentials.json` (0600), đã đăng nhập sẵn nên không thử luồng mới. codex: chưa đăng nhập trong WSL; `codex login --device-auth` là lối thay, chưa thử. agy: URL OAuth Google rồi dán mã. Thư mục cấu hình trong WSL tách riêng với Windows nên mỗi agent đăng nhập riêng. Có cần trình duyệt Windows không: chưa kiểm chứng |
| 6 | Tốc độ (repo agengo 118 file) | `git status` 0,01 giây ở `~` so với 0,52 giây ở `/mnt/c`. `cargo test --locked` lần đầu 74,5 giây so với 169 giây; lần hai 23 giây so với 145 giây. 35 system test 10–14 giây so với 59 giây |
| 7 | Antigravity | Có extension `antigravity-remote-wsl`; `antigravity-ide.cmd --remote wsl+Ubuntu-24.04 <thư mục trong WSL>` tự cài server vào `~/.antigravity-ide-server` (v2.9.0) và chạy node trong WSL, tức mở thư mục WSL kiểu Remote-WSL được. **Chưa xác nhận** agent và terminal của IDE chạy ở đâu (không điều khiển được GUI) |
| 8 | Docker / dev container | Không làm được: Docker Desktop không chạy |

## Phát hiện mới ảnh hưởng đến kế hoạch

1. **PATH trong WSL chứa cả thư mục Windows, nên `claude`/`codex`/`agy` có thể chạy nhầm bản Windows qua interop** (xảy ra thật với codex và agy). Đây là nguồn lỗi lớn nhất khi "Linux làm nền" mà người dùng vẫn ở Windows. → thêm kiểm tra vào `doctor` và `agent check`: cảnh báo khi agent resolve ra `/mnt/<ổ>/...` hoặc `.exe`, kèm `Fix:` đặt `~/.local/bin` (hoặc nơi cài bản Linux) lên đầu PATH. Mục mới **PR 2.5**.
2. **AppArmor không phải rủi ro trên WSL2** (kernel WSL không có khóa đó, `bwrap` chạy ngay). Probe thật ở PR #65 vẫn đúng và cần cho Linux máy thật, nhưng gợi ý AppArmor chỉ nên hiện cho Linux, không hiện trong WSL2.
3. **Codex không commit được trong worktree** khớp với `handoff: worktree` đã có sẵn trong `specs/agents.yaml` (agengo tự commit). Không cần đổi gì; chỉ cần giữ test chặn việc đổi sang `commit` cho codex.
4. **`agy` không có bản Linux**, nên trong môi trường tham chiếu `agy` là agent chạy qua interop Windows: không có sandbox Linux, cấu hình quyền nằm ở `/mnt/c/Users/<tên>/.gemini/...`. Giữ `experimental`, ghi vào ma trận hỗ trợ, và `doctor` phải đọc đúng đường dẫn này trong WSL (0.5.2 hiện đọc đường dẫn nào cần kiểm).
5. **Cầu nối GĐ4, phương án A khả thi:** Remote-WSL của Antigravity có thật. Còn thiếu một câu trả lời: agent của IDE có chạy trong WSL không. Cần bạn xác nhận bằng tay (mở IDE ở thư mục WSL, hỏi agent chạy `uname -a`).
6. Sandbox của Claude **đọc được thư mục đăng nhập** của chính nó (đã biết từ tài liệu, nay đã xác nhận); npm trong sandbox cần allowlist mạng.
7. Tốc độ: `/mnt/c` chậm 2–7 lần tuỳ thao tác; cảnh báo của PR #65 có căn cứ số liệu.

## Còn chưa kiểm
`codex exec` thật (cần đăng nhập trong WSL), `agy` thật, bwrap bị chặn, mục 8, và việc đăng nhập có cần trình duyệt Windows.
