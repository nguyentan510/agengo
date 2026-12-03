//! What agengo does to confine the agents it starts (`sandbox` in
//! `.agengo/config.yaml`, or `--sandbox`): which agents have an OS sandbox
//! agengo can switch on and check, and which environment variables an agent
//! is given. This narrows the damage a mistaken or manipulated agent can do;
//! it is not complete isolation (see docs/guide.md, "Security limits").

use crate::adapter::API_KEY_VARIABLES;
use crate::config::{Config, Sandbox};
use anyhow::{bail, Result};
use std::{ffi::OsStr, path::Path, process::Command};

/// What agengo can say about an agent's sandbox before starting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Support {
    /// agengo switches the sandbox on and has checked it can start.
    Enforced,
    /// The agent has a sandbox of its own that agengo asks for but cannot
    /// check.
    Unchecked(String),
    /// agengo cannot sandbox this agent here.
    Unavailable(String),
}

impl Support {
    pub fn is_enforced(&self) -> bool {
        matches!(self, Self::Enforced)
    }

    fn reason(&self) -> &str {
        match self {
            Self::Enforced => "",
            Self::Unchecked(reason) | Self::Unavailable(reason) => reason,
        }
    }
}

/// Whether Claude Code's sandbox can run here. It needs bubblewrap and socat
/// on Linux and WSL2, uses Seatbelt on macOS, and does not exist on native
/// Windows.
pub fn claude_support(cwd: &Path) -> Support {
    let has = |program: &str| crate::process::resolve(OsStr::new(program), cwd).is_some();
    claude_support_for(std::env::consts::OS, has("bwrap"), has("socat"))
}

/// Whether Codex's sandbox can run here. It is built in on macOS and Windows;
/// on Linux and WSL2 it uses bubblewrap, and without `bwrap` on PATH it falls
/// back to a bundled helper that needs unprivileged user namespaces, which
/// agengo cannot check.
pub fn codex_support(cwd: &Path) -> Support {
    let bubblewrap = crate::process::resolve(OsStr::new("bwrap"), cwd).is_some();
    codex_support_for(std::env::consts::OS, bubblewrap)
}

fn codex_support_for(os: &str, bubblewrap: bool) -> Support {
    match os {
        "macos" | "windows" => Support::Enforced,
        "linux" if bubblewrap => Support::Enforced,
        "linux" => Support::Unchecked(
            "Codex's sandbox on Linux uses bubblewrap (`sudo apt-get install bubblewrap`); without it Codex falls back to a helper that needs user namespaces, which agengo cannot check".into(),
        ),
        other => Support::Unchecked(format!("agengo does not know whether Codex's sandbox works on {other}")),
    }
}

fn claude_support_for(os: &str, bubblewrap: bool, socat: bool) -> Support {
    match os {
        "macos" => Support::Enforced,
        "linux" if bubblewrap && socat => Support::Enforced,
        "linux" => {
            let missing: Vec<&str> = [(bubblewrap, "bubblewrap (bwrap)"), (socat, "socat")]
                .iter()
                .filter(|(found, _)| !found)
                .map(|(_, name)| *name)
                .collect();
            Support::Unavailable(format!(
                "Claude Code's sandbox needs {} on PATH (for example `sudo apt-get install bubblewrap socat`)",
                missing.join(" and ")
            ))
        }
        "windows" => Support::Unavailable(
            "Claude Code has no sandbox on native Windows; use WSL2, or run agengo in a container or VM".into(),
        ),
        other => Support::Unavailable(format!("Claude Code's sandbox is not supported on {other}")),
    }
}

/// Apply the sandbox mode to an agent: refuse in `strict` mode when the
/// sandbox cannot be enforced, say so once in `auto` mode.
pub fn check(mode: Sandbox, agent: &str, support: &Support) -> Result<()> {
    if mode == Sandbox::Off || support.is_enforced() {
        return Ok(());
    }
    if mode == Sandbox::Strict {
        bail!(
            "--sandbox strict needs an agent whose sandbox agengo can enforce, and {agent} is not one here: {}. Fix that, run agengo in a container or VM and use --sandbox auto, or use --sandbox off.",
            support.reason()
        );
    }
    note_once(agent, support.reason());
    Ok(())
}

fn note_once(agent: &str, reason: &str) {
    use std::sync::Mutex;
    static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
    if let Ok(mut said) = SAID.lock() {
        if !said.iter().any(|name| name == agent) {
            said.push(agent.to_owned());
            eprintln!("agengo: note: {agent} runs without an OS sandbox from agengo ({reason})");
        }
    }
}

/// Variables every agent and the tools it runs usually need. Anything else
/// (`GITHUB_TOKEN`, `AWS_*`, `NPM_TOKEN`, ...) stays out unless the user lists
/// it under `sandbox_env`.
const KEPT: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "TERM",
    "COLORTERM",
    "NO_COLOR",
    "TMPDIR",
    "TMP",
    "TEMP",
    "TZ",
    "PWD",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "GOPATH",
    "GOROOT",
    "JAVA_HOME",
    "VIRTUAL_ENV",
    "NVM_DIR",
    "SYSTEMROOT",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "WINDIR",
    "DISPLAY",
    "WAYLAND_DISPLAY",
];

/// Prefixes of variables that belong to the agents themselves or to the
/// system: their settings, login tokens and locale.
const KEPT_PREFIXES: &[&str] = &[
    "LC_",
    "XDG_",
    "CLAUDE",
    "CODEX",
    "ANTIGRAVITY",
    "AGY_",
    "ANTHROPIC_",
    "OPENAI_",
    "GEMINI_",
    "AGENGO_",
];

/// The variables to pass on, from `vars`. Names compare without regard to
/// case, because Windows does not tell them apart.
fn kept(
    vars: impl Iterator<Item = (String, String)>,
    extra: &[String],
    api_keys: bool,
) -> Vec<(String, String)> {
    vars.filter(|(name, _)| {
        let upper = name.to_ascii_uppercase();
        if extra.iter().any(|wanted| wanted.eq_ignore_ascii_case(name)) {
            return true;
        }
        if API_KEY_VARIABLES.contains(&upper.as_str()) {
            return api_keys;
        }
        KEPT.contains(&upper.as_str())
            || KEPT_PREFIXES.iter().any(|prefix| upper.starts_with(prefix))
    })
    .collect()
}

/// Give an agent's `command` only the variables in `kept`. With `--auth
/// subscription` the caller removes the API key variables afterwards, as
/// before.
pub fn filter_env(command: &mut Command, extra: &[String]) {
    command
        .env_clear()
        .envs(kept(std::env::vars(), extra, true));
}

/// A `setup`, `verify` or other command from the plan. With `sandbox` not
/// `off` it gets the same short environment as an agent, minus the API keys:
/// a build or test command has no use for the key that pays for the agent.
/// The command is not otherwise confined yet.
pub fn plan_command(command: &[String], cwd: &Path, config: &Config) -> Result<Command> {
    let mut result = crate::process::argv(command, cwd)?;
    if config.sandbox != Sandbox::Off {
        result
            .env_clear()
            .envs(kept(std::env::vars(), &config.sandbox_env, false));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|n| ((*n).to_owned(), "x".to_owned()))
            .collect()
    }

    #[test]
    fn secrets_stay_out_unless_listed() {
        let all = vars(&[
            "PATH",
            "HOME",
            "GITHUB_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "NPM_TOKEN",
            "LC_ALL",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CODEX_HOME",
            "OPENAI_API_KEY",
            "Path",
        ]);
        let names = |extra: &[String]| -> Vec<String> {
            kept(all.clone().into_iter(), extra, true)
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        let plain = names(&[]);
        for wanted in [
            "PATH",
            "HOME",
            "LC_ALL",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CODEX_HOME",
            "Path",
        ] {
            assert!(plain.contains(&wanted.to_owned()), "{wanted} is dropped");
        }
        for secret in ["GITHUB_TOKEN", "AWS_SECRET_ACCESS_KEY", "NPM_TOKEN"] {
            assert!(!plain.contains(&secret.to_owned()), "{secret} is passed");
        }
        // API keys pass here so `--auth api` still works; `--auth
        // subscription` removes them afterwards.
        assert!(plain.contains(&"OPENAI_API_KEY".to_owned()));
        assert!(names(&["github_token".to_owned()]).contains(&"GITHUB_TOKEN".to_owned()));
        // Plan commands never get the API keys.
        let no_keys: Vec<String> = kept(all.clone().into_iter(), &[], false)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert!(!no_keys.contains(&"OPENAI_API_KEY".to_owned()));
        assert!(no_keys.contains(&"PATH".to_owned()));
    }

    #[test]
    fn claude_sandbox_support_by_platform() {
        assert!(claude_support_for("macos", false, false).is_enforced());
        assert!(claude_support_for("linux", true, true).is_enforced());
        let missing = claude_support_for("linux", true, false);
        assert!(missing.reason().contains("socat"), "{missing:?}");
        assert!(missing.reason().contains("needs socat on PATH"));
        assert!(claude_support_for("windows", true, true)
            .reason()
            .contains("WSL2"));
    }

    #[test]
    fn codex_sandbox_support_by_platform() {
        assert!(codex_support_for("windows", false).is_enforced());
        assert!(codex_support_for("macos", false).is_enforced());
        assert!(codex_support_for("linux", true).is_enforced());
        assert!(!codex_support_for("linux", false).is_enforced());
        assert!(codex_support_for("linux", false)
            .reason()
            .contains("bubblewrap"));
    }

    #[test]
    fn strict_refuses_what_cannot_be_enforced_and_auto_does_not() {
        let cannot = Support::Unavailable("no sandbox here".into());
        assert!(check(Sandbox::Off, "agy", &cannot).is_ok());
        assert!(check(Sandbox::Auto, "agy", &cannot).is_ok());
        assert!(check(Sandbox::Strict, "claude", &Support::Enforced).is_ok());
        let error = check(Sandbox::Strict, "agy", &cannot)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("agy") && error.contains("no sandbox here"),
            "{error}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn plan_commands_get_the_short_environment_only_when_asked() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let run = |sandbox| -> Result<String> {
            let config = Config {
                sandbox,
                ..Config::default()
            };
            let mut command = plan_command(&["env".to_owned()], dir.path(), &config)?;
            Ok(String::from_utf8(command.output()?.stdout)?)
        };
        // Cargo fills the test's environment with its own variables.
        assert!(run(Sandbox::Off)?.contains("CARGO_MANIFEST_DIR="));
        for mode in [Sandbox::Auto, Sandbox::Strict] {
            let env = run(mode)?;
            assert!(env.contains("PATH="));
            assert!(!env.contains("CARGO_MANIFEST_DIR="), "{env}");
        }
        Ok(())
    }
}
