# Tài liệu agengo

| Tài liệu | Dành cho | Nội dung |
|---|---|---|
| [README](../README.md) · [English](../README.en.md) | Người mới | Giới thiệu, tính năng, cách hoạt động, bắt đầu nhanh, câu hỏi thường gặp |
| [Hướng dẫn sử dụng](huong-dan.md) | Người dùng | Yêu cầu hệ thống, định dạng kế hoạch, mọi lệnh CLI, quy trình và trạng thái, trả lời yêu cầu `Y-xx`, cổng chất lượng, lưu trữ và dọn dẹp, giao thức adapter, quyền của Claude Code, giới hạn bảo mật, kiểm thử |
| [CHANGELOG](../CHANGELOG.md) | Người nâng cấp | Thay đổi theo phiên bản và lưu ý khi nâng cấp |
| [Bộ SEO và giới thiệu](seo.md) | Người duy trì dự án | Thông điệp, GitHub About và Topics, metadata crates.io, thẻ meta cho website, từ khoá, checklist công bố |

## Đặc tả máy đọc được

| File | Mô tả |
|---|---|
| [specs/plan.schema.json](../specs/plan.schema.json) | JSON Schema của kế hoạch |
| [specs/request.schema.json](../specs/request.schema.json) | Yêu cầu agengo gửi cho adapter (stdin) |
| [specs/outcome.schema.json](../specs/outcome.schema.json) | Kết quả Builder và Reviewer trả về (stdout) |
| [specs/usage.schema.json](../specs/usage.schema.json) | Số liệu token và chi phí (tuỳ chọn) adapter báo kèm kết quả |
| [specs/planner-output.schema.json](../specs/planner-output.schema.json) | Kế hoạch nháp do vai trò `plan` trả về |
| [specs/roles.yaml](../specs/roles.yaml), [specs/prompts/](../specs/prompts) | Vai trò và prompt mặc định; thay bằng `--roles` |
| [specs/state.sql](../specs/state.sql) | Lược đồ SQLite lưu trạng thái run |
