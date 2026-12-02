# Thiết kế: chạy agengo native trên Windows

Loại: ADR lưu trữ (đã hoàn tất) · Trạng thái: **đã triển khai cả 3 giai đoạn** (chạy native, CI trên `windows-latest`, bản phát hành Windows x64 kèm installer PowerShell). Chưa build `aarch64-pc-windows-msvc`; máy Windows ARM chạy được bản x64 nhờ giả lập · 2026-12-01

Những điểm triển khai khác với bản nghiên cứu ban đầu:
- Không dùng `process-wrap`, vì crate này kéo theo crate `windows` khá nặng và trên Unix còn kéo `nix`. Thay vào đó gọi `windows-sys` trực tiếp, khoảng 90 dòng trong `mod group` của `src/process.rs`. Unix giữ nguyên `process_group(0)` cùng `libc::kill`.
- Job Object **không** bật `KILL_ON_JOB_CLOSE`. Như vậy hành vi giống Unix: tiến trình nền đã nhả pipe thì vẫn được sống, và chỉ bị diệt khi timeout, khi hủy, hoặc khi còn giữ pipe quá `EXIT_GRACE`.
- Phát hiện thêm lúc chạy system test: `store::lock` mở file khóa ở chế độ `append`, nên `LockFileEx` báo "Access is denied". Đã sửa thành mở bằng `read` + `write`.

## 1. Hiện trạng

README và guide ghi "Windows is not supported natively; use WSL". `dist-workspace.toml` chỉ build Linux/macOS, CI chỉ chạy `ubuntu-latest` và `macos-latest`.

Đã thử `cargo build` trên Windows 11 (toolchain `x86_64-pc-windows-msvc`, Rust 1.96). Mọi dependency đều build được, kể cả `rusqlite` bundled và `tree-sitter`. Lỗi chỉ nằm trong code của agengo, ở 4 file:

| File | Code chỉ có trên Unix | Vai trò |
|---|---|---|
| `src/process.rs` | `CommandExt::process_group(0)`, `libc::poll`, `fcntl(O_NONBLOCK)`, `kill(-pgid, SIGKILL)`, `os::fd` | Chạy git/agent/lệnh verify: timeout, giới hạn output, hủy khi Ctrl+C, diệt cả cây tiến trình |
| `src/adapter.rs` | `PermissionsExt::mode() & 0o111` | Tìm `claude` hoặc `--agent` trên `PATH` |
| `src/integrity.rs` | `PermissionsExt::mode()` | Chụp mode và nội dung của `.git/config`, `hooks`… để phát hiện agent sửa |
| `src/spec.rs` | `Permissions::from_mode(0o644)` | Ghi `spec.yaml` |

Những phần còn lại đã chạy được trên Windows mà không cần sửa:

- `ctrlc` và `fs2` (khóa file bằng `LockFileEx`) đều hỗ trợ Windows.
- `core.hooksPath=/dev/null`: đã kiểm chứng trên Git for Windows 2.51. Git đổi đường dẫn này thành `nul` và hook không chạy. `GIT_CONFIG_GLOBAL=/dev/null` trong test cũng chạy được.
- Git trả đường dẫn dạng `C:/Users/...`. Trên Windows, `Path::starts_with` coi `/` và `\` là như nhau, nên `remove_worktrees_under` vẫn so khớp đúng.
- System test dùng chính binary test làm adapter giả (`env::current_exe()`), không dùng shell script, nên chạy được trên mọi nền tảng.

## 2. Các phương án

| Phương án | Ưu | Nhược | Kết luận |
|---|---|---|---|
| A. Giữ WSL | Không tốn công | Người dùng Windows phải cài WSL, cài Claude Code và đăng nhập lại trong WSL. Repo trên `C:\` chạy rất chậm qua `/mnt/c` | Giữ làm phương án dự phòng trong tài liệu |
| B. Chạy dưới Git Bash/MSYS2 | — | Binary MSVC vẫn không biên dịch được vì `std::os::unix` không tồn tại. Target Cygwin không đáng để hỗ trợ | Loại |
| **C. Port native, dùng `cfg` theo nền tảng** | Một binary `.exe`, cài bằng npm hoặc PowerShell. Claude Code trên Windows vốn đã chạy native | Phải viết lại vòng I/O trong `process.rs` và thêm CI Windows | **Khuyến nghị** |

## 3. Thiết kế cho phương án C

### 3.1 `process.rs`: vòng I/O dùng luồng thay cho `poll`

Trên Windows, anonymous pipe không hỗ trợ `poll` hay non-blocking. Bỏ `libc::poll`/`fcntl` và dùng **một code path chung cho mọi OS**:

- Ba luồng: một luồng ghi stdin, hai luồng đọc stdout và stderr. Mỗi luồng gửi từng chunk về qua `mpsc::channel`. Luồng đọc tự dừng khi chạm `OUTPUT_LIMIT` và báo lỗi.
- Luồng chính lặp `recv_timeout(10ms)`. Mỗi vòng kiểm tra `INTERRUPTED`, `CANCEL_ASSIGNMENTS`, timeout và `child.try_wait()`. Đây chính là các kiểm tra mà vòng `poll` hiện làm, nên ngữ nghĩa giữ nguyên.
- "Pipe còn bị giữ" (`EXIT_GRACE`): khi tiến trình con đã thoát mà pipe chưa đóng, diệt cả nhóm tiến trình. Đến `2 × EXIT_GRACE` thì trả kết quả và bỏ luồng đọc (detach), giống việc code hiện tại bỏ pipe.

Cách này còn bỏ được toàn bộ `unsafe` và phụ thuộc `libc` cho phần I/O.

### 3.2 Diệt cả cây tiến trình: Job Object

| Unix (hiện tại) | Windows |
|---|---|
| `process_group(0)`: con thành trưởng nhóm, terminal không gửi SIGINT tới nó | `CREATE_NEW_PROCESS_GROUP`: Ctrl+C của console không lan tới con |
| `kill(-pgid, SIGKILL)` | Gán con vào **Job Object**, rồi `TerminateJobObject`. Đặt thêm `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` để nếu agengo chết thì cả cây cũng chết |

Khuyến nghị dùng crate [`process-wrap`](https://crates.io/crates/process-wrap) (bản kế nhiệm `command-group`), feature `std`. Crate này gói cả `ProcessGroup` trên Unix lẫn `JobObject` trên Windows sau một API `start_kill()`. Nó cũng xử lý race giữa spawn và assign-to-job bằng `CREATE_SUSPENDED`. Nếu không muốn thêm dependency thì gọi trực tiếp `windows-sys`, khoảng 60 dòng.

Job Object còn chặt hơn process group: tiến trình cháu không thoát ra được, trừ khi job cho phép breakaway. Trên Unix, cháu có thể tự thoát nhóm bằng `setsid`.

### 3.3 Tìm file thực thi (`adapter.rs` và lệnh verify)

Đã kiểm chứng trên máy này (Claude Code 2.1.332 cài qua npm):

- `Command::new("claude")` trả **NotFound**. Rust trên Windows chỉ tự thêm `.exe`, mà npm cài `claude.cmd`.
- `Command::new("...\\claude.cmd")` chạy được. Rust tự escape tham số cho file batch.
- Truyền JSON schema **nhiều dòng** qua `.cmd` bị Rust từ chối (`batch file arguments are invalid`). JSON **một dòng** (1,6 KB) đi qua nguyên vẹn, và `claude.cmd --json-schema <json>` chạy được.

Vì vậy cần:

1. `executable()` dò `PATH` theo `PATHEXT` (`.exe`, `.cmd`, `.bat`…) trên Windows, và luôn trả về đường dẫn tuyệt đối, kể cả khi dùng `claude` mặc định. Ưu tiên `claude.exe` (bản cài native ở `%USERPROFILE%\.local\bin`) hơn `claude.cmd`. Có thể dùng crate `which` hoặc tự viết vòng lặp.
2. Thu gọn schema thành một dòng (`serde_json::to_string`) trước khi truyền `--json-schema`. Làm như vậy trên mọi OS. Schema lớn nhất khi thu gọn còn khoảng 3 KB, dưới giới hạn 8191 ký tự của `cmd.exe`.
3. `process::argv` (lệnh `verify`/`setup` trong plan) dùng cùng hàm dò `PATHEXT`. Nhờ đó `["npm", "test"]` chạy được (`npm.cmd`).
4. Với `--agent` tự viết, trên Windows adapter phải là `.exe`, `.cmd` hoặc `.bat`. Không gọi trực tiếp được `.ps1` hay script có shebang. Ghi điều này vào guide.

### 3.4 Các điểm nhỏ

- **`integrity.rs`**: trên Unix giữ `mode()`. Trên Windows chỉ ghi cờ `readonly()`, vì Git for Windows chạy hook bằng `sh` bất kể bit thực thi. Phần nội dung và symlink giữ nguyên.
- **`spec.rs`**: bọc `set_permissions(0o644)` trong `#[cfg(unix)]`.
- **Thư mục worktree** (`worktree_base`): PowerShell và cmd thường không đặt `HOME`. Trên Windows nên dùng `%LOCALAPPDATA%\agengo\worktrees`. Thứ tự ưu tiên: `AGENGO_WORKTREES`, rồi `XDG_CACHE_HOME`, rồi `LOCALAPPDATA`, rồi `HOME`.
- **Đường dẫn dài**: worktree nằm sâu cộng với `node_modules` dễ vượt 260 ký tự. Thêm `-c core.longpaths=true` vào `git_command()`. Guide nên khuyên chạy `git config --global core.longpaths true`, vì lệnh git của agent không đi qua `git_command()`.
- **`fs::canonicalize`** trả về dạng `\\?\C:\...`. Hiện chỉ dùng để so sánh, có nhánh dự phòng nên chưa sai. Nếu sau này đưa giá trị đó cho git thì nên dùng crate `dunce`.

### 3.5 Test và CI

- Unit test trong `process.rs` (dùng `sh`, `ps`, `sleep`) và `adapter.rs` (dùng adapter `#!/bin/sh`): chuyển sang chạy chính binary test như system test đang làm, hoặc gắn `#[cfg(unix)]` và viết thêm bản Windows. Ít nhất cần một test Windows chứng minh timeout diệt được cả tiến trình cháu.
- Hook `#!/bin/sh` trong `integrity.rs` và `tests/support` chạy được, vì Git for Windows dùng `sh` riêng của nó.
- Thêm `windows-latest` vào matrix của `.github/workflows/ci.yml`.

### 3.6 Phát hành

`dist-workspace.toml`:

```toml
targets = [..., "x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]
installers = ["shell", "powershell", "npm"]
```

Xóa dòng chú thích "there is no Windows build". Sửa badge Platform, mục Requirements trong `README.md`/`README.vi.md` và `docs/guide.md`/`docs/vi/huong-dan.md`. Thêm ghi chú CHANGELOG.

Yêu cầu với người dùng: Claude Code trên Windows cần Git for Windows, vì công cụ Bash của nó chạy qua Git Bash. agengo cũng cần `git`, nên không phát sinh thêm yêu cầu mới.

## 4. Rủi ro cần kiểm khi chạy thật

- **Khóa file**: trên Windows không xóa được file đang mở. Nếu agent hoặc dev server còn sống, `git worktree remove` và `remove_dir_all` có thể lỗi. Job Object giảm rủi ro này, nhưng antivirus hoặc Windows Search indexer vẫn có thể giữ file. Cần thử lệnh `clean` trong lúc repo có `node_modules`.
- **CRLF**: Git for Windows mặc định `core.autocrlf=true`. Cần kiểm tra cổng `snapshot`/`clean_head` không báo nhầm "modified tracked files" khi agent ghi file bằng CRLF.
- **Hiệu năng**: mỗi lệnh git trên Windows tốn khoảng 30–80 ms, và agengo gọi git rất nhiều. Nên đo thời gian một run nhỏ.
- **Ctrl+C**: kiểm tra `CREATE_NEW_PROCESS_GROUP` cùng `ctrlc` thật sự dừng run sạch, không để lại `claude`/`node` mồ côi.

## 5. Lộ trình

1. **Biên dịch và chạy được**: làm 3.1 đến 3.4, sau đó `cargo build` sạch trên Windows và chạy được một run thật với `claude.cmd`.
2. **Test và CI**: làm 3.5, đưa `cargo test` lên xanh trên `windows-latest`.
3. **Phát hành**: làm 3.6 và cập nhật tài liệu.

Ước lượng: phần lớn công sức nằm ở `process.rs` (khoảng 150 dòng viết lại) và test của nó. Các phần khác chỉ cần sửa vài dòng mỗi file.
