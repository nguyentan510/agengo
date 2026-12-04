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

**Keep repositories in `~/`, not `/mnt/c/...`.** Git and builds on a Windows drive mounted in WSL are many times slower, and `agengo doctor` warns when the repository is there. Also avoid `/tmp`: WSL shuts down when idle and may clear it, taking the run state in `.git/agent-flow/` with it.

Steps 2 to 6 have not yet been checked end to end on a clean Windows machine; this page will say when they have.

## Dev containers

[docs/devcontainer](devcontainer/README.md) is a sample Linux container with the agents, agengo and an outbound firewall. In it the container is the boundary, so the agents' own sandboxes (which need extra privileges) are not used: the sample sets `AGENGO_BOUNDARY=container`, and with that variable `--sandbox strict` accepts agents and plan commands that agengo cannot sandbox itself. agengo never decides this on its own; a container without that variable is treated like any other Linux.

## What the sandbox check really does

agengo does not trust that `bwrap` exists on `PATH`. It runs a command inside bubblewrap, and when that fails (it can on Ubuntu 24.04 if an AppArmor rule blocks unprivileged user namespaces) it reports the sandbox as unavailable, with bubblewrap's own message.

Measurements behind this page (sandbox, speed, agent behaviour in WSL2) are in [the WSL2 trial](design/wsl2-trial.md).
