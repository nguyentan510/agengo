# Sample dev container for agengo

A starting point for running agengo and its coding agents inside a container, with outbound traffic limited to a short list of hosts. Copy this folder to `.devcontainer/` in your repository, add your project's toolchain to the `Dockerfile`, and open the folder in VS Code (Dev Containers), GitHub Codespaces or another tool that supports the Dev Containers spec. How it fits with the other safeguards is in the [user guide](../guide.md#running-in-a-container).

**Tested once, on Docker Desktop for Windows:** the image builds (about four minutes), the firewall starts, `example.com` is refused, and GitHub, npm, `api.anthropic.com` and `api.openai.com` are reachable. Not tested: logging in to the agents inside it, a full `agengo run`, Linux or macOS hosts, or Codespaces. Before you rely on it, check that `curl https://example.com` is refused. The npm package of agengo is installed in the image, which may be older than the repository's `main`.

| File | What it does |
|---|---|
| `Dockerfile` | Node 22, git, the firewall tools, and `claude`, `codex` and `agengo` from npm. `agy` is not installed. |
| `devcontainer.json` | Mounts the repository at `/workspace`, keeps the agents' logins in named volumes, gives the container the `NET_ADMIN` and `NET_RAW` capabilities the firewall needs, and runs the firewall when the container starts. |
| `init-firewall.sh` | Allows DNS, localhost, GitHub's published address ranges and the hosts in `allowed-domains.txt`, drops everything else, and checks both ways. |
| `allowed-domains.txt` | The hosts agents and package managers may reach. Each one is a place data could be sent, so keep it short. |

Log in to each agent inside the container (`claude`, then `/login`; `codex login`). The login lives in the volumes, not in your home directory, and nothing from the host (`~/.ssh`, cloud credentials) is mounted. Pass what a run needs as short-lived or repository-scoped tokens through `containerEnv`.
