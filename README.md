# agengo · Rust core

CLI điều phối Builder và Reviewer trong Git worktree. Sau khi kiểm tra đạt, agengo bàn giao nhánh cục bộ `af/<run-id>`.

Cần Rust/Cargo 1.90+, trình biên dịch C và Git 2.31+ đã cấu hình tên/email.

```bash
cargo build --locked --release
cargo test --locked
./target/release/agengo --help
```

Cài CLI bằng `cargo install --path . --locked`. Dùng Claude Code trên `PATH` hoặc truyền `--agent <executable>` cho adapter JSON.

`src/` chứa mã Rust. `specs/` chứa [schema kế hoạch](specs/plan.schema.json), giao thức adapter, vai trò, prompt và schema SQLite dùng khi build.

## Kiểm thử hệ thống

`cargo test --locked --test system` chạy các ca trong `tests/system.rs`. Fixture Rust trong `tests/support/mod.rs` mô phỏng adapter và tạo repo Git tạm. `cargo test --locked` chạy cả unit test và test hệ thống.
