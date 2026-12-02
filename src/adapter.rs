use crate::{contract::string_or_empty, process::run};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{env, ffi::OsStr, path::Path, process::Command};

pub fn executable(agent: Option<&str>) -> Result<Option<String>> {
    let found =
        crate::process::resolve(OsStr::new(agent.unwrap_or("claude")), &env::current_dir()?);
    match (found, agent) {
        (Some(path), Some(_)) => Ok(Some(path.to_string_lossy().into())),
        (Some(_), None) => Ok(None),
        (None, Some(agent)) => bail!("agent executable not found: {agent}"),
        (None, None) => bail!("Claude Code is not on PATH; install it or pass --agent EXECUTABLE"),
    }
}

/// How a command names the agent it starts, for the line it prints before
/// calling it. `agent` is what `executable` returned: `None` for Claude Code.
pub fn label(agent: Option<&str>, auth: Auth) -> String {
    let name = agent.map_or_else(
        || "Claude Code".to_owned(),
        |path| {
            Path::new(path)
                .file_name()
                .map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into())
        },
    );
    let login = match auth {
        Auth::Subscription => "subscription login",
        Auth::Api => "API keys",
    };
    format!("agent {name} ({login})")
}

/// The program that runs Claude Code. On Windows `claude` is usually
/// `claude.cmd` (npm) or `claude.exe`, which `Command` does not find by name.
fn claude() -> std::ffi::OsString {
    env::current_dir()
        .ok()
        .and_then(|cwd| crate::process::resolve(OsStr::new("claude"), &cwd))
        .map_or_else(|| "claude".into(), |path| path.into_os_string())
}

#[derive(Debug)]
pub struct Action {
    pub message: String,
    pub recommendation: String,
    pub reason: String,
}
impl std::fmt::Display for Action {
    fn fmt(&self, display: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        display.write_str(&self.message)
    }
}
impl std::error::Error for Action {}

/// An agent reply together with the token and cost usage it reported.
pub struct Invocation {
    pub reply: Result<Value>,
    /// Normalized usage (see `crate::usage`); `None` when not reported or
    /// when the process never produced output, for example on a timeout.
    pub usage: Option<Value>,
}

/// How agent processes authenticate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// Use the agent CLI's own login (a Claude or ChatGPT subscription):
    /// API key variables are removed from the agent's environment, because
    /// Claude Code and Codex prefer a key over the login when both exist.
    Subscription,
    /// Pass the environment through unchanged, API keys included.
    Api,
}

/// Variables that make agent CLIs bill an API key instead of the logged-in
/// subscription. `CLAUDE_CODE_OAUTH_TOKEN` is a subscription token and stays.
pub const API_KEY_VARIABLES: [&str; 6] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

impl Auth {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subscription => "subscription",
            Self::Api => "api",
        }
    }

    /// Runs recorded before this setting existed passed the environment
    /// through, so a missing value keeps that behavior on resume.
    pub fn from_stored(value: Option<&str>) -> Result<Self> {
        match value {
            Some("subscription") => Ok(Self::Subscription),
            Some("api") | None => Ok(Self::Api),
            Some(other) => bail!("unknown auth mode: {other}"),
        }
    }
}

pub fn invoke_measured(
    agent: Option<&str>,
    auth: Auth,
    request: &Value,
    cwd: &Path,
    timeout: u64,
    profile: &Value,
) -> Invocation {
    let mut usage = None;
    let reply = call(agent, auth, request, cwd, timeout, profile, &mut usage);
    Invocation { reply, usage }
}

/// Whether an agent's error text is an authentication failure, from Claude
/// Code, Codex or an API behind a custom adapter.
fn authentication_failure(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "not logged in",
        "please run /login",
        "invalid api key",
        "invalid_api_key",
        "incorrect api key",
        "authentication_error",
        "authentication failed",
        "401 unauthorized",
        "missing bearer",
        "oauth token has expired",
        "credit balance is too low",
        "codex login",
    ]
    .iter()
    .any(|pattern| text.contains(pattern))
}

fn authentication_action(agent: Option<&str>, auth: Auth, message: &str) -> Action {
    let name = agent
        .and_then(|path| Path::new(path).file_name())
        .map_or("claude".into(), |name| name.to_string_lossy().into_owned());
    let (recommendation, reason) = match auth {
        Auth::Subscription => (
            "Log in to the agent CLI on this machine with your subscription (for Claude Code: run claude, then /login; for Codex: codex login), then run agengo resume. To pay with an API key instead, start a new run with --auth api.".to_owned(),
            format!(
                "agengo removed API key variables ({}) from the {name} environment so the subscription login is used, and that login is missing or was refused.",
                API_KEY_VARIABLES.join(", ")
            ),
        ),
        Auth::Api => (
            "Check the API key the agent reads from the environment, or log in with a subscription and start a new run with --auth subscription.".to_owned(),
            format!("This run passes API keys through to {name}, and the key was refused."),
        ),
    };
    Action {
        message: message.into(),
        recommendation,
        reason,
    }
}

/// Commands and files the Builder and Reviewer may not touch. Passed with
/// `--settings`, so it applies to this run only and leaves the user's own
/// Claude Code settings alone. This narrows what a mistaken or manipulated
/// agent can do by accident; it is not a sandbox, because prefix rules can be
/// bypassed (for example through `bash -c` or a script the agent writes).
const DENIED_TOOLS: [&str; 22] = [
    "Bash(curl:*)",
    "Bash(wget:*)",
    "Bash(ssh:*)",
    "Bash(scp:*)",
    "Bash(nc:*)",
    "Bash(sudo:*)",
    "Bash(su:*)",
    "Bash(git push:*)",
    "Bash(git config:*)",
    "Bash(git remote:*)",
    "Bash(git worktree:*)",
    "Bash(git update-ref:*)",
    "Bash(git branch -D:*)",
    "Bash(rm -rf /:*)",
    "Bash(rm -rf ~:*)",
    "Read(~/.ssh/**)",
    "Read(~/.aws/**)",
    "Read(~/.config/gh/**)",
    "Read(~/.gnupg/**)",
    "Read(~/.netrc)",
    "Read(**/.env)",
    "Read(**/.env.*)",
];

fn guard_settings() -> String {
    serde_json::json!({"permissions": {"deny": DENIED_TOOLS}}).to_string()
}

fn call(
    agent: Option<&str>,
    auth: Auth,
    request: &Value,
    cwd: &Path,
    timeout: u64,
    profile: &Value,
    usage: &mut Option<Value>,
) -> Result<Value> {
    let mut command = match agent {
        Some(agent) => Command::new(agent),
        None => Command::new(claude()),
    };
    command.current_dir(cwd);
    if auth == Auth::Subscription {
        for variable in API_KEY_VARIABLES {
            command.env_remove(variable);
        }
    }
    let mut payload = request.to_string();
    if agent.is_none() {
        let role = string_or_empty(&request["role"]);
        let config = &profile["roles"][role];
        // Print mode has nobody to approve prompts, so any tool that would ask
        // is refused. Pre-approve what each role's instructions require:
        // the builder edits files and runs tests, the reviewer runs checks.
        let (tools, mode, allowed) = match role {
            "plan" | "specify" => ("Read,Grep,Glob", "default", None),
            "build" => (
                "Read,Grep,Glob,Edit,Write,Bash",
                "acceptEdits",
                Some("Bash"),
            ),
            "review" | "verify" => ("Read,Grep,Glob,Bash", "default", Some("Bash")),
            _ => bail!("unknown role: {role}"),
        };
        // One line: Windows refuses line breaks in arguments to a batch file
        // such as claude.cmd.
        let schema = serde_json::from_str::<Value>(string_or_empty(&config["schema"]))
            .context("role schema is not valid JSON")?
            .to_string();
        command.args([
            "-p",
            "--output-format",
            "json",
            "--json-schema",
            &schema,
            "--tools",
            tools,
            "--permission-mode",
            mode,
            "--strict-mcp-config",
        ]);
        if let Some(allowed) = allowed {
            command.args(["--allowedTools", allowed]);
            // Deny rules win over the allow rule above, so Bash stays usable
            // for building and checking while the riskiest commands are refused.
            command.args(["--settings", &guard_settings()]);
        }
        let mut prompt = string_or_empty(&config["instructions"]).to_owned();
        if role == "build" {
            prompt.push('\n');
            prompt.push_str(string_or_empty(
                &config["handoff_prompts"][request["builder_handoff"].as_str().unwrap_or("commit")],
            ));
        }
        if request["review_scope"] == "integrated" {
            prompt.push('\n');
            prompt.push_str(string_or_empty(&config["integrated_prompt"]));
        }
        payload = format!("{prompt}\n\n{payload}");
    }
    let output = run(&mut command, Some(payload.as_bytes()), Some(timeout))?;
    let mut result: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    // Read usage before any error check: failed attempts are billed too.
    *usage = if agent.is_none() {
        crate::usage::from_claude(&result)
    } else {
        result
            .as_object_mut()
            .and_then(|object| object.remove("usage"))
            .and_then(|raw| crate::usage::from_adapter(&raw))
    };
    if agent.is_none() && result["is_error"] == true {
        let message = result["result"]
            .as_str()
            .unwrap_or("Claude Code reported an error");
        if authentication_failure(message) {
            return Err(authentication_action(agent, auth, message).into());
        }
        bail!("{message}");
    }
    if !output.status.success() {
        let error = String::from_utf8_lossy(if output.stderr.is_empty() && result.is_null() {
            &output.stdout
        } else {
            &output.stderr
        });
        let mut tail: Vec<_> = error.trim().chars().rev().take(2400).collect();
        tail.reverse();
        let message = format!(
            "{} exited with code {}\n{}",
            agent.unwrap_or("claude"),
            output.status.code().unwrap_or(-1),
            tail.into_iter().collect::<String>()
        );
        if authentication_failure(&message) {
            return Err(authentication_action(agent, auth, &message).into());
        }
        bail!("{message}");
    }
    if agent.is_none() {
        result = result["structured_output"].take();
    }
    if !result.is_object() {
        bail!("agent did not return a structured result");
    }
    Ok(result)
}

pub fn existing_source(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guard_settings_deny_network_push_and_secret_reads() -> Result<()> {
        let settings: Value = serde_json::from_str(&guard_settings())?;
        let deny: Vec<&str> = settings["permissions"]["deny"]
            .as_array()
            .map(|rules| rules.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        assert_eq!(deny.len(), DENIED_TOOLS.len());
        for rule in ["Bash(curl:*)", "Bash(git push:*)", "Read(~/.ssh/**)"] {
            assert!(deny.contains(&rule), "{rule} is not denied");
        }
        // Building and checking still need Bash itself.
        assert!(!deny.contains(&"Bash"));
        Ok(())
    }

    #[test]
    fn label_names_the_agent_and_how_it_logs_in() {
        assert_eq!(
            label(None, Auth::Subscription),
            "agent Claude Code (subscription login)"
        );
        let path = Path::new("tools").join("codex-adapter.cmd");
        assert_eq!(
            label(path.to_str(), Auth::Api),
            "agent codex-adapter.cmd (API keys)"
        );
    }

    /// An adapter that reports which API key variables it can see, or fails
    /// the way Codex does without a login.
    fn adapter(directory: &Path, unix: &str, windows: &str) -> Result<String> {
        if cfg!(windows) {
            let path = directory.join("adapter.cmd");
            std::fs::write(&path, format!("@echo off\r\n{windows}\r\n"))?;
            return Ok(path.to_string_lossy().into_owned());
        }
        let path = directory.join("adapter");
        std::fs::write(&path, format!("#!/bin/sh\ncat >/dev/null\n{unix}\n"))?;
        #[cfg(unix)]
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// Calls a test adapter. On Linux, a script just written can fail to
    /// start with "Text file busy" (os error 26) while a process another
    /// test forks at that moment still holds the write handle until its own
    /// exec, so that error alone is retried.
    fn call(agent: &str, auth: Auth, directory: &Path) -> Result<Value> {
        for _ in 0..20 {
            let reply =
                invoke_measured(Some(agent), auth, &json!({}), directory, 30, &Value::Null).reply;
            match &reply {
                Err(error) if format!("{error:#}").contains("os error 26") => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => return reply,
            }
        }
        invoke_measured(Some(agent), auth, &json!({}), directory, 30, &Value::Null).reply
    }

    #[test]
    fn subscription_mode_hides_api_keys_from_the_agent() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let agent = adapter(
            directory.path(),
            r#"printf '{"anthropic":"%s","openai":"%s","oauth":"%s"}' "${ANTHROPIC_API_KEY:-}" "${OPENAI_API_KEY:-}" "${CLAUDE_CODE_OAUTH_TOKEN:-}""#,
            r#"echo {"anthropic":"%ANTHROPIC_API_KEY%","openai":"%OPENAI_API_KEY%","oauth":"%CLAUDE_CODE_OAUTH_TOKEN%"}"#,
        )?;
        // Only this test sets these variables.
        env::set_var("ANTHROPIC_API_KEY", "sk-ant-test");
        env::set_var("OPENAI_API_KEY", "sk-openai-test");
        env::set_var("CLAUDE_CODE_OAUTH_TOKEN", "oauth-test");
        let seen = |auth| call(&agent, auth, directory.path());
        let subscription = seen(Auth::Subscription)?;
        let api = seen(Auth::Api)?;
        env::remove_var("ANTHROPIC_API_KEY");
        env::remove_var("OPENAI_API_KEY");
        env::remove_var("CLAUDE_CODE_OAUTH_TOKEN");
        assert_eq!(
            subscription,
            json!({"anthropic":"","openai":"","oauth":"oauth-test"})
        );
        assert_eq!(
            api,
            json!({"anthropic":"sk-ant-test","openai":"sk-openai-test","oauth":"oauth-test"})
        );
        Ok(())
    }

    #[test]
    fn authentication_failures_ask_for_a_login() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let agent = adapter(
            directory.path(),
            "echo 'Error: 401 Unauthorized: Missing bearer authentication in header' >&2\nexit 1",
            "echo Error: 401 Unauthorized: Missing bearer authentication in header 1>&2\r\nexit /b 1",
        )?;
        let error = call(&agent, Auth::Subscription, directory.path()).unwrap_err();
        let action = error.downcast_ref::<Action>().expect("an action request");
        assert!(action.recommendation.contains("codex login"));
        assert!(action.reason.contains("OPENAI_API_KEY"));

        let crash = adapter(
            directory.path(),
            "echo 'segfault' >&2\nexit 1",
            "echo segfault 1>&2\r\nexit /b 1",
        )?;
        let error = call(&crash, Auth::Subscription, directory.path()).unwrap_err();
        assert!(error.downcast_ref::<Action>().is_none());
        Ok(())
    }

    #[test]
    fn runs_without_a_stored_mode_keep_passing_keys_through() -> Result<()> {
        assert_eq!(Auth::from_stored(None)?, Auth::Api);
        assert_eq!(Auth::from_stored(Some("subscription"))?, Auth::Subscription);
        assert!(Auth::from_stored(Some("other")).is_err());
        Ok(())
    }
}
