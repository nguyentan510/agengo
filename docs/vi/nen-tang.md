# Nền tảng

agengo chạy trên Linux, macOS và Windows, nhưng không đều nhau. Linux là môi trường tham chiếu: mọi tính năng, sandbox và kiểm thử được kiểm chứng ở đó trước. Trang này nói mỗi môi trường được gì, và cách cài môi trường chúng tôi khuyên dùng. Bản tiếng Anh: [Platforms](../platforms.md).

| Bậc | Môi trường | Bạn được gì |
|---|---|---|
| **1. Tham chiếu** | Linux, **WSL2** (Ubuntu 24.04), dev container Linux | Mọi tính năng, gồm sandbox của hệ điều hành cho agent và cho lệnh trong plan (`--sandbox auto` và `strict`). Pull request phải qua kiểm thử ở đây. |
| **2. Được hỗ trợ** | macOS | Mọi thứ trừ việc nhốt lệnh trong plan: chỉ có sandbox riêng của agent, và `--sandbox strict` từ chối lệnh plan ở đó. Được kiểm thử trên `main` và khi một thay đổi chạm mã phụ thuộc nền tảng. |
| **3. Thử nghiệm** | Windows gốc (x64) | Build và chạy được. Claude Code không có sandbox trên Windows gốc nên `--sandbox strict` từ chối. Không có tính năng riêng cho Windows; lỗi chỉ được sửa khi cách sửa nhỏ. `agengo doctor` cảnh báo và chỉ về trang này. Không có gì bị chặn. |

`agengo doctor` in môi trường và bậc của bạn ở dòng đầu tiên.

## Windows: dùng WSL2

Cài agengo, các agent lập trình và repo của bạn **bên trong WSL2**, không cài ở phía Windows.

1. Trong PowerShell: `wsl --install -d Ubuntu-24.04`, khởi động lại nếu Windows yêu cầu, rồi mở terminal Ubuntu.
2. Trong Ubuntu: `sudo apt-get update && sudo apt-get install -y git bubblewrap socat python3 python3-venv curl` (sandbox cần bubblewrap và socat), và cài Node.js nếu dùng npm.
3. Cài các agent bạn dùng (`claude`, `codex`, `agy`) và agengo trong Ubuntu, theo mục [Yêu cầu](huong-dan.md#yêu-cầu) của hướng dẫn.
4. Đăng nhập từng agent một lần trong Ubuntu. Đăng nhập trên Windows nằm ở `C:\Users\<tên>\` và WSL không thấy. Cùng tài khoản và gói đăng ký dùng được; đó là đăng nhập riêng chứ không phải chi phí riêng.
5. Cấu hình Git (`git config --global user.name`, `user.email`) và clone repo vào thư mục home Linux, ví dụ `~/code/my-repo`.
6. Chạy `agengo setup` (in ra những gì còn thiếu cùng lệnh; `agengo setup --apply` cài các gói), rồi `agengo doctor` và `agengo agent check` trong repo và sửa những gì chúng báo.

**Giữ repo trong `~/`, không để ở `/mnt/c/...`.** Git và build trên ổ Windows gắn vào WSL chậm hơn nhiều lần, và `agengo doctor` cảnh báo khi repo nằm ở đó. Cũng tránh `/tmp`: WSL tự tắt khi rảnh và có thể xóa nó, kéo theo trạng thái run trong `.git/agengo/`.

Các bước 2 đến 6 chưa được kiểm từ đầu đến cuối trên một máy Windows sạch; trang này sẽ ghi khi đã kiểm.

## Lỗi đã biết trên WSL2: agy không kết nối được Google (DNS)

`agy` là chương trình Go. Trên một số máy WSL2, máy chủ DNS ảo (`10.255.255.254`, "DNS tunneling") lỗi với truy vấn của nó trong khi `curl` và `getent` vẫn chạy. Dấu hiệu: đăng nhập báo `token exchange failed ... server misbehaving`, `agy models` timeout, `agy -p` báo `plan model not specified`, và `agengo agent check agy` lỗi hoặc treo. Log trong `~/.gemini/antigravity-cli/log` có dòng `lookup ...googleapis.com on 10.255.255.254:53: server misbehaving`.

agengo tự khởi chạy `agy` trên WSL2 với `GODEBUG=netdns=cgo` (và nói một lần), trừ khi bạn đã đặt `GODEBUG`: khi đó dùng giá trị của bạn, kể cả với `--sandbox auto`. Khi tự chạy `agy`, cho Go dùng bộ phân giải của hệ thống bằng cách thêm `export GODEBUG=netdns=cgo` vào `~/.profile` (mở terminal mới sau đó). Biến này chỉ ảnh hưởng chương trình Go. Cách khác là đặt `dnsTunneling=false` dưới `[wsl2]` trong `C:\Users\<tên>\.wslconfig` rồi chạy `wsl --shutdown`, cách này đổi DNS của toàn bộ WSL. Với biến này, `agengo agent check agy` đã qua trên máy thử.

Trong cửa sổ Remote-WSL của Antigravity, agent là `agy` bản Linux do IDE tải về `~/.gemini/bin`; thư mục này mặc định không nằm trên `PATH`, và `PATH` của terminal có thể vẫn liệt kê `agengo` bản Windows trước.

## WSL2: PATH và chạy lâu

**PATH.** WSL nối các thư mục Windows vào cuối `PATH`, nên `agengo`, `claude`, `codex` hay `agy` bản Windows có thể đứng trước bản Linux. `agengo doctor` cảnh báo khi gặp. Hãy cài bản Linux trong Ubuntu và đặt thư mục của nó lên đầu trong `~/.profile`, ví dụ `export PATH="$HOME/.npm-global/bin:$HOME/.gemini/bin:$PATH"` (`~/.npm-global/bin` cho gói npm cài toàn cục, `~/.gemini/bin` cho `agy` do Antigravity tải về). Mở terminal mới và kiểm tra bằng `command -v agengo` rằng đường dẫn nằm dưới `/home/`, không phải `/mnt/c/`.

**Chạy lâu.** Một run mất vài phút; đóng terminal sẽ gửi SIGHUP cho mọi tiến trình nó đã chạy, kể cả `nohup` trong một số cấu hình,. agengo dừng các agent và thoát khi nhận SIGHUP hoặc SIGTERM nên run bị ngắt chứ không mất; `agengo resume` tiếp tục. Muốn run chạy tiếp khi không có terminal, hãy chạy trong `tmux` (`tmux new -s run`, rồi `agengo run ...`, thoát ra bằng Ctrl-b d) hoặc dùng `setsid agengo run ... > run.log 2>&1 < /dev/null &`. Nếu run vẫn bị ngắt, `agengo status` báo là bị ngắt và `agengo resume` tiếp tục từ bước đã xong gần nhất.

## Dev container

[docs/devcontainer](../devcontainer/README.md) là container Linux mẫu có agent, agengo và tường lửa chặn kết nối ra ngoài. Trong đó container là ranh giới, nên sandbox riêng của agent (cần thêm đặc quyền) không được dùng: bản mẫu đặt `AGENGO_BOUNDARY=container`, và với biến này `--sandbox strict` chấp nhận agent và lệnh plan mà agengo không tự nhốt được. agengo không bao giờ tự quyết điều này; container không có biến đó được coi như mọi máy Linux khác.

## Kiểm tra sandbox thật sự làm gì

agengo không tin rằng `bwrap` có trên `PATH` là đủ. Nó chạy một lệnh bên trong bubblewrap, và khi lệnh đó thất bại (có thể xảy ra trên Ubuntu 24.04 nếu một luật AppArmor chặn user namespace không đặc quyền) thì báo sandbox không khả dụng, kèm thông báo gốc của bubblewrap.

Số đo đằng sau trang này (sandbox, tốc độ, hành vi agent trong WSL2) nằm ở [bản thử WSL2](../design/wsl2-trial.md).
