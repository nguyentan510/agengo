# Audit CI: tối ưu cho việc push PR liên tục

Loại: ADR lưu trữ (đã hoàn tất) · Trạng thái: **đã làm cả 3 đợt** · 2026-12-02

Đợt 3:
- Branch protection: ruleset "Protect main" bắt buộc `ci-ok` và bắt buộc đi qua PR, cấm force-push và cấm xóa `main`. Admin được phép bỏ qua. Repo cũng đã bật "Allow auto-merge".
- Job `msrv` đọc `rust-version` từ `Cargo.toml` rồi chạy `cargo check --locked --all-targets` với đúng phiên bản đó (hiện là 1.90).
- Job `dependencies` chạy `cargo-deny` theo `deny.toml`, kiểm tra lỗ hổng (RustSec), license và nguồn crate cho mọi nền tảng phát hành. PR chạy job này khi `Cargo.toml`, `Cargo.lock`, `deny.toml` hoặc `ci.yml` thay đổi; trên `main` và lần chạy hàng tuần thì luôn chạy.
- Lần chạy `cargo-deny` đầu tiên tìm ra **RUSTSEC-2026-0459** trong SQLite đóng gói kèm `rusqlite` 0.37. Đã nâng lên `rusqlite` 0.43 (SQLite 3.54). Bản này không còn hỗ trợ ghi `u64` vào SQLite, nên các tham số `--jobs`, `--timeout`, `--review-limit` và `--gate-limit` được đổi sang `i64` có kiểm tra tràn.
- Dependabot cập nhật crate và action mỗi tuần, gom thành nhóm. Dependabot bỏ qua các action mà `release.yml` dùng, vì file đó do cargo-dist sinh ra và kiểm tra lại; các action này được cập nhật khi nâng cargo-dist.

Những điểm triển khai khác với kế hoạch:
- Giữ `homepage` trong `Cargo.toml` (C13): crates.io và SEO kit vẫn dùng trường này, còn cảnh báo kia chỉ là gợi ý.
- Không đặt `save-if` cho cache: PR được lưu cache của chính nó, nên các lần push sau trên cùng PR đọc lại được cache.
- System test in kết quả theo thứ tự ca chạy xong, kèm thời gian từng ca. Ca lỗi được in đầy đủ ở cuối, theo thứ tự trong danh sách.
- **macOS không chạy trên PR nữa.** Sau đợt 1, job macOS vẫn bị hủy vì GitHub thiếu runner (6/30 lần, lần nào cũng chờ 15 phút). Giờ macOS chỉ chạy khi push lên `main`, mỗi thứ Hai lúc 03:00 UTC và khi chạy tay. Lý do: trên macOS, agengo dùng chung code Unix với Linux, mà Linux thì PR vẫn test.
- **`ci-ok` hỏi thẳng API.** Một job trong ma trận bị hủy vì thiếu runner không hiện trong `needs`, nên `ci-ok` từng xanh dù macOS bị hủy. Giờ `ci-ok` đọc kết quả của từng job trong lần chạy qua API Actions (cần quyền `actions: read`), và đỏ nếu có job nào không phải `success` hoặc `skipped`.
- Đo trên máy dev Windows (8 luồng): 29 system test mất 369 giây khi chạy 1 luồng, 182 giây với 2 luồng, khoảng 100 giây với 8 luồng. Trên Linux (WSL) chỉ còn khoảng 6 giây.

## 1. Hiện trạng (đo trên PR #17, commit `f7351b4`)

Workflow `CI` (`.github/workflows/ci.yml`) chạy với `on: push` (mọi nhánh) và `on: pull_request`. Nó có một job `test` chạy ma trận 3 OS, và một job `build-windows-arm64`. Workflow `Release` (cargo-dist) chỉ chạy job `plan`, mất 12 giây, trên mỗi PR.

| Job | Tổng | Cài toolchain | clippy | Biên dịch test | Unit test | System test |
|---|---|---|---|---|---|---|
| ubuntu | 51 giây | 8 giây | 12 giây | ~15 giây | ~1 giây | ~10 giây |
| macOS | 1 phút 48 giây | 10 giây | 27 giây | — | — | ~60 giây |
| **windows** | **4 phút 48 giây** | 25 giây | 31 giây | 28 giây | 9 giây | **3 phút 1 giây** |
| windows-arm64 (build) | 2 phút 17 giây | 24 giây | — | 1 phút 41 giây (release) | — | — |

Nhận xét:
- Thời gian chờ một PR do job Windows quyết định, và **63% thời gian của job đó là system test**. Trình chạy system test tự viết (`harness = false`) chạy 29 ca **tuần tự**, mỗi ca 2–20 giây vì gọi git và agengo nhiều lần.
- Không job nào dùng cache, nên mỗi lần chạy đều biên dịch lại toàn bộ dependency, kể cả SQLite và tree-sitter viết bằng C.
- Trong 12 lần chạy gần nhất, **job macOS bị hủy 2 lần** vì không xin được runner ("not acquired… capacity constraints"). Cả hai lần đều rơi vào lúc hai lần chạy cho cùng một commit (một do `push`, một do `pull_request`) xếp hàng cùng giây.

## 2. CI đã đúng chuẩn chưa?

Phần kiểm tra thì đúng: `fmt --check`, `clippy -D warnings`, `--locked`, chạy test trên cả 3 OS, `fail-fast: false`. Phần vận hành và an toàn thì chưa:

| # | Vấn đề | Mức | Hậu quả |
|---|---|---|---|
| C1 | `push` chạy trên mọi nhánh **và** `pull_request` | Cao | Mỗi commit lên nhánh có PR chạy CI 2 lần. Tốn gấp đôi runner, và macOS bị hủy vì phải tranh máy |
| C2 | Không có `concurrency` | Cao | Push liên tục thì các lần chạy cũ vẫn chạy hết và chiếm runner của commit mới |
| C3 | Không có cache build | Trung bình | Mỗi job mất thêm 30–60 giây biên dịch lại dependency |
| C4 | System test chạy tuần tự | Trung bình | Job Windows mất khoảng 3 phút cho phần có thể chạy song song |
| C5 | Không có `timeout-minutes` | Trung bình | Job treo giữ runner tới 6 tiếng (mặc định) |
| C6 | Không khai báo `permissions` trong `ci.yml` | Trung bình | `GITHUB_TOKEN` nhận quyền mặc định của repo, rộng hơn mức cần là `contents: read` |
| C7 | `main` **không có branch protection** | Cao | PR merge được dù CI đỏ hoặc chưa chạy xong; không có check nào là bắt buộc |
| C8 | Không kiểm tra MSRV | Trung bình | `Cargo.toml` khai `rust-version = "1.90"`, nhưng CI chỉ dùng stable (1.96). Code có thể vô tình dùng tính năng mới hơn 1.90 mà không ai phát hiện |
| C9 | Không quét dependency (lỗ hổng, license) | Trung bình | Bản phát hành đi lên npm/crates.io mà không ai kiểm tra lỗ hổng trong dependency |
| C10 | Không có Dependabot cho action và cargo | Thấp | Action bị lệch phiên bản (`checkout@v5` trong CI, `@v6` trong Release), dependency cũ dần |
| C11 | Job ARM64 chạy trên mọi commit | Thấp | Tốn 2 phút 17 giây mỗi lần, trong khi chỉ cần chạy lại khi dependency hoặc code nền tảng thay đổi |
| C12 | PR chỉ sửa tài liệu vẫn chạy toàn bộ CI | Thấp | Tốn runner vô ích |
| C13 | Cảnh báo `package.homepage is redundant` | Thấp | Gây nhiễu trong log |

## 3. Kế hoạch

### Đợt 1: sửa cấu hình, ít rủi ro (khoảng nửa giờ)

1. **Trigger** (C1): `push` chỉ chạy trên `main`. Mọi nhánh khác chạy qua `pull_request`. Giữ thêm `workflow_dispatch` để chạy tay khi cần.
2. **Concurrency** (C2): `group: ci-${{ github.ref }}`, `cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}`. Khi push commit mới lên PR, lần chạy cũ bị hủy ngay. Trên `main` thì mỗi commit vẫn được kiểm tra đầy đủ.
3. **Cache** (C3): thêm `Swatinem/rust-cache@v2` sau bước cài toolchain. Cache được lưu khi chạy trên `main`, và các PR đọc lại cache đó.
4. **Timeout và quyền** (C5, C6): `timeout-minutes: 20` cho job test, `permissions: contents: read` ở cấp workflow.
5. **Check tổng hợp `ci-ok`**: một job nhỏ `needs` tất cả các job khác và chỉ thành công khi chúng thành công (cho phép job bị bỏ qua có chủ đích). Đây là check duy nhất cần đặt làm bắt buộc. Sau này thêm, bớt hoặc đổi tên job trong ma trận thì không phải sửa branch protection.
6. **ARM64** (C11): chỉ chạy khi push lên `main`, hoặc khi PR sửa `Cargo.toml`, `Cargo.lock` hay `src/process.rs`.
7. Gom phiên bản action về một mức và bỏ `homepage` thừa (C10 một phần, C13).

### Đợt 2: rút ngắn job Windows (khoảng nửa ngày)

8. **Chạy system test song song** (C4). Mỗi ca đã tự cô lập: có repo tạm riêng, và biến môi trường được truyền qua từng lệnh con chứ không đặt cho cả tiến trình. Trình chạy trong `tests/system.rs` có thể dùng `std::thread::scope` với số luồng bằng số CPU, và cho phép giới hạn qua biến `AGENGO_TEST_THREADS`. Kết quả vẫn in theo thứ tự cố định để log dễ đọc. Cần chạy lặp nhiều lần trên cả 3 OS để chắc chắn không sinh test chập chờn.
9. **Bỏ qua CI khi PR chỉ sửa tài liệu** (C12): một job `changes` lọc theo đường dẫn. Nếu chỉ có `docs/**`, `*.md` hay `assets/**` thay đổi thì các job build bị bỏ qua, còn `ci-ok` vẫn xanh.

### Đợt 3: an toàn và quản trị (khoảng 1–2 giờ, cần quyền admin repo)

10. **Branch protection hoặc ruleset cho `main`** (C7): bắt buộc check `ci-ok`, bắt buộc PR, cấm force-push. Bạn phải tự đặt trong Settings (hoặc tôi chạy lệnh `gh api` nếu bạn đồng ý), vì đây là thay đổi quyền của repo.
11. **Job MSRV** (C8): `dtolnay/rust-toolchain@1.90` chạy `cargo check --locked --all-targets` trên Linux. Job này nhanh và không cần chạy test.
12. **Quét dependency** (C9): `cargo-deny` (lỗ hổng, license, nguồn crate) chạy khi `Cargo.lock` thay đổi, và theo lịch mỗi tuần.
13. **Dependabot** (C10): cập nhật `github-actions` và `cargo` mỗi tuần, gom thành nhóm để không bị ngập PR.

### Không đề xuất

- **Bỏ macOS khỏi PR:** sau khi sửa C1 và C2, macOS không còn phải tranh máy. Giữ macOS để phát hiện lỗi riêng của nền tảng này.
- **Chạy E2E với Claude Code thật trong CI:** tốn tiền mỗi lần push và cần lưu token bí mật. Nếu muốn thì chỉ nên chạy thủ công (`workflow_dispatch`) trước khi phát hành.

## 4. Kỳ vọng sau khi làm

| | Hiện tại | Sau đợt 1 | Sau đợt 2 |
|---|---|---|---|
| Số lần chạy CI cho mỗi commit trên PR | 2 | 1 | 1 |
| Job Windows | khoảng 4 phút 48 giây | khoảng 4 phút (nhờ cache) | **khoảng 1 phút 30 giây đến 2 phút** |
| Thời gian chờ một PR | khoảng 5 phút, có lúc 15 phút rồi bị hủy | khoảng 4 phút | khoảng 2 phút |
| Push 3 commit liên tiếp | 6 lần chạy, cùng chiếm runner | 1 lần chạy (2 lần cũ bị hủy) | 1 lần chạy |

Đây là ước lượng từ số liệu ở mục 1. Mức lợi từ chạy song song phụ thuộc số CPU của runner (Windows có 4 vCPU).

## 5. Cách kiểm chứng

- Sau đợt 1: push 2 commit liên tiếp lên một PR thử. Kỳ vọng chỉ có 1 lần chạy cho mỗi commit, lần chạy cũ hiện "cancelled", và lần chạy thứ hai đọc được cache ("Cache restored").
- Sau đợt 2: so thời gian bước `cargo test` của job Windows với mốc 3 phút 39 giây. Chạy system test 10 lần liên tiếp trên mỗi OS, không được có lần fail nào.
- Sau đợt 3: mở một PR cố ý làm `clippy` fail; nút merge phải bị khóa.
