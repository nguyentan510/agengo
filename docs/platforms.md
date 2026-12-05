# Platforms

[Tiếng Việt](vi/nen-tang.md)

agengo runs on Linux, macOS and Windows, but not equally well. Linux is the reference environment: it is where every feature, the sandbox and the tests are checked first. This page says what each environment gets, and how to set up the one we recommend.

| Level | Environment | What you get |
|---|---|---|
| **1. Reference** | Linux, **WSL2** (Ubuntu 24.04), a Linux dev container | Every feature, including the OS sandbox for agents and for plan commands (`--sandbox auto` and `strict`). Pull requests must pass the tests here. |
| **2. Supported** | macOS | Everything except confining plan commands: only the agents' own sandboxes apply, and `--sandbox strict` refuses plan commands there. Tested on `main` and when a change touches platform code. |
| **3. Experimental** | Native Windows (x64) | It builds and runs. Claude Code has no sandbox on native Windows, so `--sandbox strict` refuses it. No Windows-only features are planned; bugs are fixed when the fix is small. `agengo doctor` warns and points here. Nothing is blocked. |

`agengo doctor` prints your environment and level on its first line.

## Windows: use WSL2

Install agengo, your coding agents and your repositories **inside WSL2**, not on the Windows side.

1. In PowerShell: `wsl --install -d Ubuntu-24.04`, then restart if Windows asks, and open the Ubuntu terminal.
2. In Ubuntu: `sudo apt-get update && sudo apt-get install -y git bubblewrap socat python3 python3-venv curl` (bubblewrap and socat are what the sandbox needs), and install Node.js if you use npm.
3. Install the agents you use (`claude`, `codex`, `agy`) and agengo inside Ubuntu, following [Requirements](guide.md#requirements).
4. Log in to each agent once inside Ubuntu. Your Windows logins live under `C:\Users\<you>\` and are not visible to WSL. The same account and plan work; it is a separate login, not a separate cost.
5. Set up Git (`git config --global user.name`, `user.email`) and clone repositories into your Linux home folder, for example `~/code/my-repo`.
6. Run `agengo setup` (it prints what is still missing, with the commands; `agengo setup --apply` installs the packages), then `agengo doctor` and `agengo agent check` in the repository and fix what they report.

**Keep repositories in `~/`, not `/mnt/c/...`.** Git and builds on a Windows drive mounted in WSL are many times slower, and `agengo doctor` warns when the repository is there. Also avoid `/tmp`: WSL shuts down when idle and may clear it, taking the run state in `.git/agengo/` with it.

Steps 2 to 6 have not yet been checked end to end on a clean Windows machine; this page will say when they have.

## WSL2 known problem: agy cannot reach Google (DNS)

`agy` is a Go program. On some WSL2 machines the virtual DNS server (`10.255.255.254`, "DNS tunneling") fails for its lookups while `curl` and `getent` still work. The signs: login fails with `token exchange failed ... server misbehaving`, `agy models` times out, `agy -p` says `plan model not specified`, and `agengo agent check agy` fails or hangs. The log in `~/.gemini/antigravity-cli/log` shows `lookup ...googleapis.com on 10.255.255.254:53: server misbehaving`.

agengo starts `agy` on WSL2 with `GODEBUG=netdns=cgo` itself (and says so once), unless you have set `GODEBUG`, in which case yours is used, also under `--sandbox auto`. To run `agy` by hand, make Go use the system resolver by adding `export GODEBUG=netdns=cgo` to `~/.profile` (open a new terminal afterwards). It affects only Go programs. The alternative is `dnsTunneling=false` under `[wsl2]` in `C:\Users\<you>\.wslconfig` followed by `wsl --shutdown`, which changes DNS for all of WSL. With the variable set, `agengo agent check agy` passed on the test machine.

In Antigravity's Remote-WSL window the agent is a Linux `agy` that the IDE downloads to `~/.gemini/bin`; that folder is not on `PATH` by default, and the terminal's `PATH` may still list the Windows `agengo` first (see above).

## WSL2: PATH and long runs

**PATH.** WSL appends the Windows folders to `PATH`, so a Windows `agengo`, `claude`, `codex` or `agy` can come before the Linux one. `agengo doctor` warns when that happens. Install the Linux version inside Ubuntu and put its folder first in `~/.profile`, for example `export PATH="$HOME/.npm-global/bin:$HOME/.gemini/bin:$PATH"` (`~/.npm-global/bin` for npm global installs, `~/.gemini/bin` for the `agy` that Antigravity downloads). Open a new terminal and check with `command -v agengo` that the path is under `/home/`, not `/mnt/c/`.

**Long runs.** A run takes minutes, and closing the terminal sends SIGHUP to everything it started, `nohup` included in some setups. agengo stops its agents and exits when it gets SIGHUP or SIGTERM, so the run is interrupted but not lost; `agengo resume` continues it. To keep it going without the terminal, start it in `tmux` (`tmux new -s run`, then `agengo run ...`, detach with Ctrl-b d) or with `setsid agengo run ... > run.log 2>&1 < /dev/null &`. If a run was interrupted anyway, `agengo status` shows it as interrupted and `agengo resume` continues from the last finished step.

## Dev containers

[docs/devcontainer](devcontainer/README.md) is a sample Linux container with the agents, agengo and an outbound firewall. In it the container is the boundary, so the agents' own sandboxes (which need extra privileges) are not used: the sample sets `AGENGO_BOUNDARY=container`, and with that variable `--sandbox strict` accepts agents and plan commands that agengo cannot sandbox itself. agengo never decides this on its own; a container without that variable is treated like any other Linux.

## What the sandbox check really does

agengo does not trust that `bwrap` exists on `PATH`. It runs a command inside bubblewrap, and when that fails (it can on Ubuntu 24.04 if an AppArmor rule blocks unprivileged user namespaces) it reports the sandbox as unavailable, with bubblewrap's own message.

Measurements behind this page (sandbox, speed, agent behaviour in WSL2) are in [the WSL2 trial](design/wsl2-trial.md).

## Claude token

Claude Code can use a subscription token from `claude setup-token` instead of `/login`. Where to put it depends on the host; agengo never prints the value, so rotate the token if it leaks.

- **Claude Code Cloud.** The platform removes `CLAUDE_CODE_OAUTH_TOKEN` from a session's shell, so declaring that name does nothing. Add the token to the environment's variables as `AGENGO_CLAUDE_TOKEN`. agengo gives it to Claude Code as `CLAUDE_CODE_OAUTH_TOKEN` (also inside the sandbox) and `--auth subscription` keeps it, because it only removes API keys. Install the sandbox tools with `agengo setup --apply` as on any Linux machine.
- **WSL2, Linux, macOS.** Run `agengo auth claude` and paste the token. It is written to `~/.config/agengo/env` with mode 600, and a line in `~/.bashrc` (`~/.zshrc` for zsh) loads it. agengo reads the file itself, so it works before you open a new shell. Keep the repository in the Linux home folder, not under `/mnt/c`, which is slow.

`agengo doctor` reports which of these is in use (`agent-token`).
