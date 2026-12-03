use crate::{driver, process::run};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{env, ffi::OsStr, path::Path};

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

fn call(
    agent: Option<&str>,
    auth: Auth,
    request: &Value,
    cwd: &Path,
    timeout: u64,
    profile: &Value,
    usage: &mut Option<Value>,
) -> Result<Value> {
    drive(
        &*driver::for_agent(agent),
        agent,
        auth,
        request,
        cwd,
        timeout,
        profile,
        usage,
    )
}

#[allow(clippy::too_many_arguments)]
fn drive(
    driver: &dyn driver::Driver,
    agent: Option<&str>,
    auth: Auth,
    request: &Value,
    cwd: &Path,
    timeout: u64,
    profile: &Value,
    usage: &mut Option<Value>,
) -> Result<Value> {
    let mut prepared = driver.prepare(request, profile)?;
    prepared.command.current_dir(cwd);
    if auth == Auth::Subscription {
        for variable in API_KEY_VARIABLES {
            prepared.command.env_remove(variable);
        }
    }
    let output = run(
        &mut prepared.command,
        Some(prepared.stdin.as_bytes()),
        Some(timeout),
    )?;
    let mut result: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    // Read usage before any error check: failed attempts are billed too.
    *usage = driver.usage(&mut result);
    if let Some(message) = driver.reported_error(&result) {
        if authentication_failure(&message) {
            return Err(authentication_action(agent, auth, &message).into());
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
            driver.name(),
            output.status.code().unwrap_or(-1),
            tail.into_iter().collect::<String>()
        );
        if authentication_failure(&message) {
            return Err(authentication_action(agent, auth, &message).into());
        }
        bail!("{message}");
    }
    let result = driver.reply(result);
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

    /// Claude Code is started with exactly these arguments and this prompt for
    /// each role. A fake `claude` script records what it is given, so a change
    /// to how agents are started shows up here before it reaches a real run.
    #[cfg(unix)]
    #[test]
    fn claude_is_started_with_the_documented_arguments_for_each_role() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let record = directory.path().join("record");
        std::fs::create_dir(&record)?;
        let script = directory.path().join("claude");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{0}/args'\ncat > '{0}/stdin'\n\
                 printf '%s' '{{\"structured_output\":{{\"status\":\"pass\",\"summary\":\"ok\"}},\"usage\":{{\"input_tokens\":3,\"output_tokens\":4}},\"total_cost_usd\":0.5,\"modelUsage\":{{\"m\":{{}}}}}}'\n",
                record.display()
            ),
        )?;
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        let claude = driver::Claude {
            program: Some(script.clone().into_os_string()),
        };
        let run = |request: &Value, profile: &Value| {
            let mut usage = None;
            let reply = drive(
                &claude,
                None,
                Auth::Subscription,
                request,
                directory.path(),
                30,
                profile,
                &mut usage,
            );
            Invocation { reply, usage }
        };

        let profile = crate::contract::profile(None)?;
        let cases = [
            ("plan", json!({}), "Read,Grep,Glob", "default", false),
            ("specify", json!({}), "Read,Grep,Glob", "default", false),
            (
                "build",
                json!({"builder_handoff": "commit"}),
                "Read,Grep,Glob,Edit,Write,Bash",
                "acceptEdits",
                true,
            ),
            (
                "build",
                json!({"builder_handoff": "worktree"}),
                "Read,Grep,Glob,Edit,Write,Bash",
                "acceptEdits",
                true,
            ),
            ("review", json!({}), "Read,Grep,Glob,Bash", "default", true),
            (
                "review",
                json!({"review_scope": "integrated"}),
                "Read,Grep,Glob,Bash",
                "default",
                true,
            ),
            ("verify", json!({}), "Read,Grep,Glob,Bash", "default", true),
        ];
        let mut failures = Vec::new();
        for (role, extra, tools, mode, bash) in cases {
            let mut request = json!({"role": role});
            for (key, value) in extra.as_object().unwrap() {
                request[key] = value.clone();
            }
            let config = &profile["roles"][role];
            let schema: Value = serde_json::from_str(config["schema"].as_str().unwrap())?;
            let mut expected = vec![
                "-p".to_owned(),
                "--output-format".into(),
                "json".into(),
                "--json-schema".into(),
                schema.to_string(),
                "--tools".into(),
                tools.into(),
                "--permission-mode".into(),
                mode.into(),
                "--strict-mcp-config".into(),
            ];
            if bash {
                expected.extend([
                    "--allowedTools".to_owned(),
                    "Bash".into(),
                    "--settings".into(),
                    driver::guard_settings(),
                ]);
            }
            let mut prompt = config["instructions"].as_str().unwrap().to_owned();
            if role == "build" {
                prompt.push('\n');
                prompt.push_str(
                    config["handoff_prompts"][request["builder_handoff"].as_str().unwrap()]
                        .as_str()
                        .unwrap(),
                );
            }
            if request["review_scope"] == "integrated" {
                prompt.push('\n');
                prompt.push_str(config["integrated_prompt"].as_str().unwrap());
            }
            let invocation = run(&request, &profile);
            let reply = invocation.reply?;
            let args = std::fs::read_to_string(record.join("args"))?;
            let stdin = std::fs::read_to_string(record.join("stdin"))?;
            let label = format!("{role} {extra}");
            if args.lines().collect::<Vec<_>>() != expected {
                failures.push(format!("{label}: arguments differ: {args}"));
            }
            if stdin != format!("{prompt}\n\n{request}") {
                failures.push(format!("{label}: prompt differs"));
            }
            assert_eq!(reply, json!({"status": "pass", "summary": "ok"}), "{label}");
            assert_eq!(
                invocation.usage,
                Some(json!({"input_tokens": 3, "output_tokens": 4, "cost_usd": 0.5, "model": "m"})),
                "{label}"
            );
        }
        assert!(failures.is_empty(), "{failures:#?}");

        // Errors Claude Code reports in its own output: usage is still read,
        // a login problem asks for an action, anything else is a plain error.
        let report = |body: &str| -> Result<()> {
            std::fs::write(
                &script,
                format!("#!/bin/sh\ncat >/dev/null\nprintf '%s' '{body}'\n"),
            )?;
            Ok(())
        };
        let request = json!({"role": "review"});
        report(
            r#"{"is_error":true,"result":"Not logged in - Please run /login","usage":{"input_tokens":1}}"#,
        )?;
        let invocation = run(&request, &profile);
        assert_eq!(invocation.usage, Some(json!({"input_tokens": 1})));
        let error = invocation.reply.unwrap_err();
        let action = error.downcast_ref::<Action>().expect("an action request");
        assert!(action.recommendation.contains("run claude, then /login"));
        report(r#"{"is_error":true,"result":"model overloaded"}"#)?;
        let error = run(&request, &profile).reply.unwrap_err();
        assert!(error.downcast_ref::<Action>().is_none());
        assert_eq!(error.to_string(), "model overloaded");
        report(r#"{"result":"no structured output"}"#)?;
        let error = run(&request, &profile).reply.unwrap_err();
        assert_eq!(
            error.to_string(),
            "agent did not return a structured result"
        );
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
