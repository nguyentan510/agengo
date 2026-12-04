# Sample dev container for agengo

A starting point for running agengo and its coding agents inside a container, with outbound traffic limited to a short list of hosts. Copy this folder to `.devcontainer/` in your repository, add your project's toolchain to the `Dockerfile`, and open the folder in VS Code (Dev Containers), GitHub Codespaces or another tool that supports the Dev Containers spec. How it fits with the other safeguards is in the [user guide](../guide.md#running-in-a-container).

**Tested once, on Docker Desktop for Windows:** the image builds (about four minutes), the firewall starts, `example.com` is refused, and GitHub, npm, `api.anthropic.com` and `api.openai.com` are reachable. Not tested: logging in to the agents inside it, a full `agengo run`, Linux or macOS hosts, or Codespaces. Before you rely on it, check that `curl https://example.com` is refused. The npm package of agengo is installed in the image, which may be older than the repository's `main`.

| File | What it does |
|---|---|
| `Dockerfile` | Node 22, git, Python 3 (with `venv` and `pip`) and a C toolchain, the firewall tools, and `claude`, `codex` and `agengo` from npm. Rust is added with the build argument `INSTALL_RUST` (`true`) in `devcontainer.json`. `agy` is not installed: it has no Linux version we could verify. |
| `devcontainer.json` | Mounts the repository at `/workspace`, keeps the agents' logins in named volumes, gives the container the `NET_ADMIN` and `NET_RAW` capabilities the firewall needs, and runs the firewall when the container starts. |
| `init-firewall.sh` | Allows DNS, localhost, GitHub's published address ranges and the hosts in `allowed-domains.txt`, drops everything else, and checks both ways. |
| `allowed-domains.txt` | The hosts agents and package managers may reach. Each one is a place data could be sent, so keep it short. |

The sample sets `AGENGO_BOUNDARY=container`: the container is the boundary, so `--sandbox strict` accepts it and agengo does not ask Claude Code to start its own sandbox, which needs privileges the container does not have. A container without that variable is treated like any other Linux machine.

**Status:** built on Docker Desktop for Windows with Python, Rust (`INSTALL_RUST`) and `AGENGO_BOUNDARY=container`; the firewall starts (GitHub reachable, other hosts blocked) and `agengo doctor` reports a Linux container accepted by `--sandbox strict` for Claude Code and Codex. Logging in to the agents inside it and a full `agengo run` there are not tried yet. On Windows, keep `.gitattributes` in place: it checks shell scripts out with LF, without which the firewall script cannot start.

Log in to each agent inside the container (`claude`, then `/login`; `codex login`). The login lives in the volumes, not in your home directory, and nothing from the host (`~/.ssh`, cloud credentials) is mounted. Pass what a run needs as short-lived or repository-scoped tokens through `containerEnv`.
