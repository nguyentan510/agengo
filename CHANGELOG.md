# Changelog

## 0.3.0

### Sửa lỗi
- **Claude Code không ghi được file.** Worktree trước đây nằm dưới `.git/agent-flow/worktrees`, và Claude Code từ chối ghi vào mọi đường dẫn chứa `.git/`. Worktree nay nằm ở `~/.cache/agengo/worktrees/…`; có thể đổi bằng `AGENGO_WORKTREES` hoặc `XDG_CACHE_HOME`.
- **Builder Claude bị từ chối quyền ở chế độ `-p`.** Builder nay chạy với `--permission-mode acceptEdits --allowedTools Bash`; Reviewer chạy với `--allowedTools Bash`.
- **Worktree và nhánh tạm không bao giờ được xoá.** Worktree của từng bước được xoá khi bước đó xong. Khi bàn giao, agengo xoá mọi worktree và ref tạm (`af-work/*`, `refs/agent-flow/builds/*`) của run.
- **Chế độ `commit` gửi bản build chưa kiểm tra cho Reviewer.** `setup` và `verify` của việc nay chạy trên commit của Builder trước khi review, giống chế độ `worktree`.

### Thay đổi
- `quality.python_duplicates` nhận `off` | `warn` | `block`, **mặc định `warn`**: báo cảnh báo trong thông báo bàn giao thay vì chặn. `true`/`false` cũ tương đương `block`/`off`. Ở chế độ `block`, cổng chạy ở mỗi lần tích hợp, nên Builder của việc gây trùng lặp phải sửa.
- Dấu vân tay hàm chuẩn hoá tên tham số và biến cục bộ, nên phát hiện được bản sao đã đổi tên biến. Các hàm chỉ gán thuộc tính (`self.x = x`) được bỏ qua.
- Sự cố của agent (crash, quá thời gian, trả lời sai hợp đồng), lỗi phụ thuộc và kiểm tra cuối thất bại nay sinh yêu cầu `decision` có mã `Y-xx` thay vì thông báo `incident` không trả lời được.
- `status`, `inbox` và thông báo in sẵn câu lệnh `agengo respond …`. `inbox --json` và `status --json` có trường `command` / `respond_command`.
- Khi nhánh `af/<run>` bị sửa từ bên ngoài, thông báo lỗi kèm lệnh `git update-ref` để khôi phục.

### Thêm mới
- **Ghi token và chi phí cho từng lượt agent.** Với Claude Code, agengo tự đọc `usage`, `total_cost_usd` và `modelUsage`. Adapter riêng có thể báo object `usage` trung lập theo [specs/usage.schema.json](specs/usage.schema.json). `status --json` hiển thị số liệu của từng lượt; `metrics` cộng dồn theo vai trò, theo đầu việc và cho cả run. Bảng mới `attempt_usage` được thêm vào cơ sở dữ liệu cũ, không cần migrate. Chi phí ghi khoảng 1 ms mỗi lượt.
- Lệnh `agengo clean <run>`.
- System test cho chế độ commit, vòng finding của review, lựa chọn B (sửa kế hoạch), yêu cầu từ sự cố, `clean`, `metrics`, hai chế độ của cổng trùng lặp, và một test chạy Claude Code thật khi bật `AGENGO_CLAUDE_E2E=1`.
- Kiểu dữ liệu `Settings` cho cấu hình run, và kiểu lỗi `DependencyMissing`, `VerifyFailed`, `DuplicatesFound` thay cho việc so khớp chuỗi lỗi.
- README mô tả định dạng kế hoạch, giao thức adapter, vị trí lưu trữ và giới hạn bảo mật. Thêm CI GitHub Actions.

### Nâng cấp từ 0.2.x
- Run cũ vẫn `resume` được. Worktree của run cũ dưới `.git/agent-flow/worktrees` sẽ được dọn khi run đó bàn giao, hoặc khi chạy `agengo clean <run>`.
- Kế hoạch dựa vào việc cổng trùng lặp chặn theo mặc định cần ghi rõ `quality.python_duplicates: block`.

## 0.2.0
- Bản đầu tiên được đánh giá.
