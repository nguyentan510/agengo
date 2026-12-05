//! `agengo doctor`: check that this machine and repository are ready for a run.
//!
//! Each check prints one line, `ok`, `warn` or `fail`, with what to do about
//! it. The command exits with 1 only when something would stop a run.

use crate::process::{git_command, resolve, run};
use anyhow::Result;
use std::{ffi::OsStr, fs, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = run(git_command().current_dir(cwd).args(args), None, None).ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The (major, minor) of `git version 2.43.0.windows.1`.
fn version(text: &str) -> Option<(u32, u32)> {
    let number = text
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    let mut parts = number.split('.').map(|part| part.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??))
}

/// One line per file `agengo init` writes: present, or how to get it back.
fn init_files(cwd: &Path, top: &Path) -> Vec<(Level, String)> {
    let mut out = Vec::new();
    let missing = |path: &str, what: &str| {
        let tracked = git(cwd, &["ls-files", "--", path]).is_some_and(|names| !names.is_empty());
        let fix = if tracked {
            format!("it is committed, so `git restore {path}` brings it back (or `agengo init` rewrites it)")
        } else {
            "run `agengo init` to create it".to_owned()
        };
        (Level::Warn, format!("{path}: missing ({what}); {fix}"))
    };
    for path in [
        ".claude/skills/agengo/SKILL.md",
        ".agents/skills/agengo/SKILL.md",
    ] {
        match fs::read_to_string(top.join(path)) {
            Err(_) => out.push(missing(path, "agents will not know to call agengo")),
            Ok(text) => {
                let current = env!("CARGO_PKG_VERSION");
                out.push(match crate::init::skill_version(&text) {
                    Some(found) if found == current => (Level::Ok, format!("{path}: matches agengo {current}")),
                    Some(found) => (Level::Warn, format!("{path}: written by agengo {found}, this is {current}; run `agengo init` to refresh it")),
                    None => (Level::Warn, format!("{path}: has no version stamp (older than agengo {current} or edited); run `agengo init` to refresh it")),
                });
            }
        }
    }
    match fs::read_to_string(top.join("AGENTS.md")) {
        Ok(text) if text.contains("<!-- agengo:begin -->") => {
            out.push((Level::Ok, "AGENTS.md: has the agengo section".into()))
        }
        Ok(_) => out.push((
            Level::Warn,
            "AGENTS.md: has no agengo section; run `agengo init` to add it".into(),
        )),
        Err(_) => out.push(missing(
            "AGENTS.md",
            "agents that read only this file will not know about agengo",
        )),
    }
    match crate::spec::principles(top) {
        Ok(Some(_)) => out.push((Level::Ok, ".agengo/principles.md: filled in".into())),
        Ok(None) if top.join(crate::spec::PRINCIPLES_PATH).is_file() => out.push((Level::Warn, ".agengo/principles.md: still empty; fill in your stack and commands so spec and plan agents do not guess".into())),
        Ok(None) => out.push(missing(".agengo/principles.md", "spec and plan agents will guess your stack")),
        Err(error) => out.push((Level::Fail, format!(".agengo/principles.md: {error}"))),
    }
    if top.join(".agengo/plans").is_dir() {
        out.push((Level::Ok, ".agengo/plans: exists".into()));
    } else {
        out.push(missing(
            ".agengo/plans/",
            "plans are kept here, one per run",
        ));
    }
    out
}

fn checks(cwd: &Path) -> Vec<(Level, String)> {
    let mut out = Vec::new();
    let top = git(cwd, &["rev-parse", "--show-toplevel"]).map(std::path::PathBuf::from);
    out.extend(crate::platform::doctor_lines(
        &crate::platform::detect(),
        Some(top.as_deref().unwrap_or(cwd)),
    ));
    match git(cwd, &["--version"]).as_deref().and_then(version) {
        None => out.push((
            Level::Fail,
            "git: not found; install Git 2.31 or newer".into(),
        )),
        Some(found) if found < (2, 31) => out.push((
            Level::Fail,
            format!(
                "git: {}.{} is too old; agengo needs 2.31 or newer",
                found.0, found.1
            ),
        )),
        Some(_) => out.push((Level::Ok, "git: 2.31 or newer".into())),
    }
    let (name, email) = (
        git(cwd, &["config", "user.name"]),
        git(cwd, &["config", "user.email"]),
    );
    if name.as_deref().is_some_and(|v| !v.is_empty())
        && email.as_deref().is_some_and(|v| !v.is_empty())
    {
        out.push((
            Level::Ok,
            "git identity: user.name and user.email are set".into(),
        ));
    } else {
        out.push((
            Level::Fail,
            "git identity: set it with `git config --global user.name \"Your Name\"` and `git config --global user.email you@example.com`".into(),
        ));
    }
    if git(cwd, &["rev-parse", "--show-toplevel"]).is_none() {
        out.push((Level::Fail, "repository: this folder is not a Git repository; run `git init`, then make a first commit".into()));
    } else if git(cwd, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_none() {
        out.push((Level::Fail, "repository: no commits yet; run `git add -A && git commit -m \"Initial commit\"` so agengo has a base".into()));
    } else {
        out.push((Level::Ok, "repository: has commits".into()));
        match git(cwd, &["status", "--porcelain"]) {
            Some(status) if !status.is_empty() => out.push((
                Level::Warn,
                format!("working tree: {} file(s) not committed; agents see only the last commit, so commit what the run needs", status.lines().count()),
            )),
            _ => out.push((Level::Ok, "working tree: clean".into())),
        }
        if let Some(top) = git(cwd, &["rev-parse", "--show-toplevel"]) {
            for (_, warning) in crate::preflight::worktree_gaps(Path::new(&top)) {
                out.push((Level::Warn, format!("worktrees: {warning}")));
            }
            if let Some(warning) = crate::preflight::low_disk(Path::new(&top), 2) {
                out.push((Level::Warn, format!("disk: {warning}")));
            }
            out.extend(init_files(cwd, Path::new(&top)));
        }
    }
    let root = git(cwd, &["rev-parse", "--show-toplevel"])
        .map_or_else(|| cwd.to_path_buf(), std::path::PathBuf::from);
    out.extend(agent_checks(cwd, &root));
    if let Some(found) = crate::preflight::python(cwd, &crate::platform::detect()) {
        out.push((Level::Warn, found.text));
    }
    if std::env::var_os("ANTHROPIC_API_KEY").is_some() {
        out.push((
            Level::Warn,
            "ANTHROPIC_API_KEY is set; agengo removes it for agents unless you pass `--auth api`"
                .into(),
        ));
    }
    out
}

/// The first line of `<program> --version`, if it can be run.
fn program_version(program: &str, cwd: &Path) -> Option<String> {
    let path = resolve(OsStr::new(program), cwd)?;
    let output = run(
        std::process::Command::new(path)
            .current_dir(cwd)
            .arg("--version"),
        None,
        Some(10),
    )
    .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text.lines().next().unwrap_or_default().trim();
    (output.status.success() && !line.is_empty()).then(|| line.to_owned())
}

/// Which coding agents are installed, which one commands will use, and
/// whether Claude Code is logged in when it is the one in use.
fn agent_checks(cwd: &Path, root: &Path) -> Vec<(Level, String)> {
    use crate::driver::{self, Selection};
    let installed = driver::installed(cwd);
    let selection = driver::selection(None, root);
    let uses_claude = matches!(&selection,
        Ok(Selection::Chosen { name, .. }) if name == driver::CLAUDE);
    let environment = crate::platform::detect();
    let mut out: Vec<_> = installed
        .iter()
        .map(|name| found_check(name, &environment, cwd))
        .collect();
    for name in installed.iter().filter(|name| *name != driver::CLAUDE) {
        out.push(sandbox_check(
            name,
            driver::for_agent(Some(name)).sandbox_support(),
        ));
    }
    if installed.iter().any(|name| name == "agy") {
        out.push(agy_permission_check(settings_path().as_deref()));
    }
    out.push(selection_check(selection, &installed));
    if installed.iter().any(|name| name == driver::CLAUDE) {
        out.extend(claude_checks(cwd, uses_claude));
    }
    out
}

/// Whether one installed agent resolves to a program that can run here.
fn found_check(
    name: &str,
    environment: &crate::platform::Environment,
    cwd: &Path,
) -> (Level, String) {
    use crate::driver;
    let program = driver::program(name).unwrap_or_else(|| name.to_owned());
    if let Some(path) = resolve(OsStr::new(&program), cwd) {
        if crate::platform::is_windows_program_in_wsl(environment, &path) {
            return (
                Level::Warn,
                crate::platform::windows_program_warning(name, &path),
            );
        }
    }
    match program_version(&program, cwd) {
        Some(version) if name != driver::CLAUDE => {
            (Level::Ok, format!("{name}: found on PATH ({version})"))
        }
        _ => (Level::Ok, format!("{name}: found on PATH")),
    }
}

/// Whether `--sandbox strict` can use a sandbox for an agent other than Claude Code.
fn sandbox_check(name: &str, support: crate::sandbox::Support) -> (Level, String) {
    use crate::sandbox::Support;
    match support {
        Support::Enforced => (
            Level::Ok,
            format!("{name}: sandbox available (`--sandbox strict` can use it)"),
        ),
        Support::Boundary(reason) => (
            Level::Ok,
            format!(
                "{name}: no sandbox of its own is needed; {reason} (`--sandbox strict` accepts it)"
            ),
        ),
        Support::Unchecked(reason) | Support::Unavailable(reason) => (
            Level::Warn,
            format!("{name}: sandbox not checkable ({reason}); `--sandbox strict` would refuse it"),
        ),
    }
}

/// Whether a command without `--agent` would find exactly one agent to use.
fn selection_check(
    selection: Result<crate::driver::Selection>,
    installed: &[String],
) -> (Level, String) {
    use crate::driver::{self, Selection};
    match selection {
        Err(error) => (Level::Fail, format!("agent: {error:#}")),
        Ok(Selection::Nothing) => (Level::Warn, "agent: none found on PATH; install Claude Code, Codex or Antigravity, or pass `--agent <executable>` to use a custom adapter".into()),
        Ok(Selection::Several(names)) => (Level::Fail, format!("agent: {} are installed and none is chosen, so a run would stop; run `agengo agent use NAME`", names.join(", "))),
        Ok(Selection::Chosen { name, source }) => {
            let known = driver::program(&name).is_some();
            if known && !installed.contains(&name) {
                (Level::Fail, format!("agent: {name} ({}) is not on PATH; install it or choose another with `agengo agent use NAME`", source.describe()))
            } else {
                (Level::Ok, format!("agent: {name} ({})", source.describe()))
            }
        }
    }
}

/// The output of `claude auth status`, when it can be run.
fn claude_auth_status(cwd: &Path) -> Option<std::process::Output> {
    let mut auth_status = std::process::Command::new("claude");
    auth_status.current_dir(cwd).args(["auth", "status"]);
    if let Some(token) = crate::credentials::token_for_claude() {
        auth_status.env(crate::credentials::AGENT_VARIABLE, token);
    }
    run(&mut auth_status, None, None).ok()
}

fn claude_logged_in(status: &Option<std::process::Output>) -> Option<bool> {
    let o = status.as_ref().filter(|o| o.status.success())?;
    Some(!String::from_utf8_lossy(&o.stdout).contains("\"loggedIn\": false"))
}

/// Whether Claude Code says it is logged in; `None` when that cannot be told.
pub fn claude_login(cwd: &Path) -> Option<bool> {
    claude_logged_in(&claude_auth_status(cwd))
}

/// Claude Code's sandbox and login, when it is installed.
fn claude_checks(cwd: &Path, uses_claude: bool) -> Vec<(Level, String)> {
    use crate::sandbox::Support;
    let status = claude_auth_status(cwd);
    let sandbox = match crate::sandbox::claude_support(cwd) {
        Support::Enforced => (
            Level::Ok,
            "claude: sandbox available (`--sandbox auto` or `strict` can use it)".into(),
        ),
        Support::Boundary(reason) => (
            Level::Ok,
            format!(
                "claude: no sandbox of its own is needed; {reason} (`--sandbox strict` accepts it)"
            ),
        ),
        Support::Unchecked(reason) | Support::Unavailable(reason) => (
            Level::Warn,
            format!("claude: no sandbox ({reason}); `--sandbox strict` would refuse it"),
        ),
    };
    // Not being logged in only stops a run that uses Claude Code.
    let unusable = if uses_claude {
        Level::Fail
    } else {
        Level::Warn
    };
    let login = match claude_logged_in(&status) {
        Some(false) => (
            unusable,
            "claude: not logged in; run `claude`, then `/login`".into(),
        ),
        Some(true) => (Level::Ok, "claude: logged in".into()),
        None => (
            Level::Warn,
            "claude: could not confirm login; if a run fails at once, run `claude` and `/login`"
                .into(),
        ),
    };
    vec![sandbox, token_check(), login]
}

/// Where the Claude token comes from (never its value).
fn token_check() -> (Level, String) {
    use crate::credentials::{self as c, Host, Source};
    match c::current_source() {
        Some(Source::AgentVariable) => (
            Level::Ok,
            format!("claude token: {} is set", c::AGENT_VARIABLE),
        ),
        Some(Source::Variable) => (
            Level::Ok,
            format!(
                "claude token: {} is set; agengo passes it to Claude Code as {}",
                c::TOKEN_VARIABLE,
                c::AGENT_VARIABLE
            ),
        ),
        Some(Source::File) => (
            Level::Ok,
            "claude token: found in the file `agengo auth claude` wrote; agengo passes it to Claude Code".into(),
        ),
        None if c::host() == Host::CloudVm => (Level::Warn, c::guidance(Host::CloudVm)),
        None => (
            Level::Ok,
            "claude token: none set (fine when you use `/login`)".into(),
        ),
    }
}

/// agy's own settings file, where its permission rules live.
fn settings_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())?;
    Some(Path::new(&home).join(".gemini/antigravity-cli/settings.json"))
}

/// What to add to agy's settings so a run without a terminal is not stopped
/// by a permission it cannot ask for.
const AGY_RULES: &str = r#"{"permissions":{"allow":["command(*)","write_file(*)"]}}"#;

/// agy cannot ask for approval when agengo starts it, so a tool it needs and
/// has no `allow` rule for is denied and the run ends without a result.
fn agy_permission_check(settings: Option<&Path>) -> (Level, String) {
    let allowed = settings
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value["permissions"]["allow"].as_array().cloned())
        .unwrap_or_default();
    let has = |action: &str| {
        allowed
            .iter()
            .filter_map(|rule| rule.as_str())
            .any(|rule| rule.starts_with(&format!("{action}(")))
    };
    let missing: Vec<&str> = ["command", "write_file"]
        .into_iter()
        .filter(|action| !has(action))
        .collect();
    if missing.is_empty() {
        return (
            Level::Ok,
            "agy: permission rules for `command` and `write_file` are set".into(),
        );
    }
    (
        Level::Warn,
        format!(
            "agy: no `allow` rule for {} in ~/.gemini/antigravity-cli/settings.json; agy cannot ask for approval when agengo starts it, so a run stops at the first tool it needs. Add under permissions.allow (or use {AGY_RULES} for the whole file; `*` allows everything, so scope it to the project folder if you prefer)",
            missing.join(" and ")
        ),
    )
}

/// The name a passed check goes under in the short form.
fn group_name(code: &str) -> &'static str {
    match code {
        "environment" => "Machine",
        "git" | "git-identity" | "repository" | "working-tree" | "worktree-content" => "Git",
        "init-file" => "agengo files",
        "agent-found"
        | "agent-selection"
        | "agent-login"
        | "agent-token"
        | "api-key-in-environment" => "Agent",
        "sandbox" => "Sandbox",
        _ => "Other",
    }
}

/// What the short form leaves out because it does not block this agent or
/// repeats another line: warnings about agents that are not the chosen one,
/// an unconfirmed Claude login, Python (only some plans need it), and a
/// missing Claude sandbox that the environment line already explains.
fn short_list(
    found: Vec<(Level, String)>,
    chosen: Option<&str>,
    installed: &[String],
) -> Vec<(Level, String)> {
    let explained = found
        .iter()
        .any(|(level, text)| *level == Level::Warn && text.starts_with("environment:"));
    found
        .into_iter()
        .filter(|(level, text)| {
            if *level != Level::Warn {
                return true;
            }
            let other_agent = installed
                .iter()
                .any(|name| text.starts_with(&format!("{name}:")) && chosen != Some(name.as_str()));
            !(other_agent
                || text.starts_with("claude: could not confirm login")
                || text.starts_with("python")
                || (explained && text.starts_with("claude: no sandbox")))
        })
        .collect()
}

/// Print every check; returns whether none failed.
/// A stable name for what a check is about, so a coding agent can act on it
/// without matching prose.
fn code_for(text: &str) -> &'static str {
    let has = |part: &str| text.contains(part);
    if text.starts_with("environment:") {
        "environment"
    } else if text.starts_with("git identity") {
        "git-identity"
    } else if text.starts_with("git:") {
        "git"
    } else if text.starts_with("repository:") {
        "repository"
    } else if text.starts_with("working tree:") {
        "working-tree"
    } else if text.starts_with("worktrees:") {
        "worktree-content"
    } else if text.starts_with("ANTHROPIC_API_KEY") {
        "api-key-in-environment"
    } else if has("Windows program started through WSL interop") {
        "agent-is-windows-program"
    } else if text.starts_with("claude token") || has("Claude token:") {
        "agent-token"
    } else if has("logged in") || has("login") {
        "agent-login"
    } else if has("sandbox") {
        "sandbox"
    } else if text.starts_with("agent:") {
        "agent-selection"
    } else if has("found on PATH") {
        "agent-found"
    } else if has("SKILL.md") || has("AGENTS.md") || has(".agengo/") || has("agengo init") {
        "init-file"
    } else {
        "other"
    }
}

/// Print every check; returns whether none failed. With `json` the checks go
/// out as one JSON object, which `agengo doctor --json` documents.
pub fn report(cwd: &Path, json: bool, verbose: bool) -> Result<bool> {
    let mut ready = true;
    let found = checks(cwd);
    let level_name = |level: &Level| match level {
        Level::Ok => "ok",
        Level::Warn => "warn",
        Level::Fail => "fail",
    };
    if found.iter().any(|(level, _)| *level == Level::Fail) {
        ready = false;
    }
    if json {
        let environment = crate::platform::detect();
        let checks: Vec<serde_json::Value> = found
            .iter()
            .map(|(level, text)| {
                serde_json::json!({"level": level_name(level), "code": code_for(text), "text": text})
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "ready": ready,
                "environment": {"name": environment.describe(), "tier": environment.tier()},
                "checks": checks
            })
        );
        return Ok(ready);
    }
    let closing = if ready {
        "Ready. Describe what you want built to your coding agent, or write a plan and run `agengo run`."
    } else {
        "Fix the failed checks above, then run `agengo doctor` again."
    };
    if verbose {
        println!("[DOCTOR] agengo readiness");
        for (level, text) in &found {
            println!("- [{}] {text}", level_name(level));
        }
        println!("- {closing}");
        return Ok(ready);
    }
    let found = {
        use crate::driver::{self, Selection};
        let root = git(cwd, &["rev-parse", "--show-toplevel"])
            .map_or_else(|| cwd.to_path_buf(), std::path::PathBuf::from);
        let chosen = match driver::selection(None, &root) {
            Ok(Selection::Chosen { name, .. }) => Some(name),
            _ => None,
        };
        short_list(found, chosen.as_deref(), &driver::installed(cwd))
    };
    // Short form: the checks that passed become one line of group names; only
    // what needs a look is spelled out.
    let mut passed: Vec<&str> = Vec::new();
    for (level, text) in &found {
        if *level == Level::Ok {
            let group = group_name(code_for(text));
            if !passed.contains(&group) {
                passed.push(group);
            }
        }
    }
    println!("agengo doctor");
    if !passed.is_empty() {
        println!("  ✓ OK  {}", passed.join(", "));
    }
    for (level, text) in found.iter().filter(|(level, _)| *level != Level::Ok) {
        println!("  {} {text}", if *level == Level::Fail { "✗" } else { "!" });
    }
    println!("{closing} (`--verbose` lists every check)");
    Ok(ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_short_form_keeps_what_matters_for_the_chosen_agent() {
        let found = vec![
            (Level::Warn, "agy: sandbox not checkable (x)".to_owned()),
            (
                Level::Warn,
                "agy: no `allow` rule for write_file".to_owned(),
            ),
            (Level::Warn, "claude: could not confirm login".to_owned()),
            (Level::Warn, "python3 is not installed".to_owned()),
            (Level::Warn, "claude: no sandbox (none)".to_owned()),
            (
                Level::Warn,
                "environment: native Windows is experimental".to_owned(),
            ),
            (Level::Warn, ".agengo/principles.md: still empty".to_owned()),
            (Level::Fail, "agy: something failed".to_owned()),
        ];
        let installed = ["claude".to_owned(), "agy".to_owned()];
        let kept = |chosen| -> Vec<String> {
            short_list(found.clone(), chosen, &installed)
                .into_iter()
                .map(|(_, text)| text)
                .collect()
        };
        // Using claude: nothing about agy, the unconfirmed login, Python or
        // the sandbox the environment line already explains; failures stay.
        assert_eq!(
            kept(Some("claude")),
            [
                "environment: native Windows is experimental",
                ".agengo/principles.md: still empty",
                "agy: something failed"
            ]
        );
        // Using agy: its own warnings come back.
        assert!(kept(Some("agy")).iter().any(|t| t.contains("write_file")));
        // Nothing chosen yet: no agent-specific warnings.
        assert!(!kept(None).iter().any(|t| t.contains("write_file")));
    }

    #[test]
    fn checks_get_stable_codes() {
        assert_eq!(
            code_for("environment: Linux (reference environment)"),
            "environment"
        );
        assert_eq!(
            code_for("git identity: user.name and user.email are set"),
            "git-identity"
        );
        assert_eq!(code_for("git: not found; install Git 2.31 or newer"), "git");
        assert_eq!(
            code_for("claude: not logged in; run `claude`, then `/login`"),
            "agent-login"
        );
        assert_eq!(
            code_for("claude: no sandbox (Claude Code has none)"),
            "sandbox"
        );
        assert_eq!(code_for("codex: found on PATH (0.174.0)"), "agent-found");
        assert_eq!(
            code_for("codex: /mnt/c/x/codex is a Windows program started through WSL interop, with its own login"),
            "agent-is-windows-program"
        );
        assert_eq!(
            code_for("AGENTS.md: has no agengo section; run `agengo init` to add it"),
            "init-file"
        );
        assert_eq!(
            code_for("worktrees: this repository has submodules"),
            "worktree-content"
        );
        assert_eq!(code_for("something new"), "other");
    }

    #[test]
    fn parses_git_versions() {
        assert_eq!(version("git version 2.43.0.windows.1"), Some((2, 43)));
        assert_eq!(version("git version 2.31.0"), Some((2, 31)));
        assert_eq!(version("nonsense"), None);
    }

    #[test]
    fn a_deleted_file_says_how_to_get_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let found = init_files(dir.path(), dir.path());
        assert!(found
            .iter()
            .any(|(level, text)| matches!(level, Level::Warn)
                && text.starts_with("AGENTS.md: missing")
                && text.contains("agengo init")));
        crate::init::install(dir.path(), true).unwrap();
        let found = init_files(dir.path(), dir.path());
        assert!(found.iter().all(|(level, _)| !matches!(level, Level::Fail)));
        assert!(found
            .iter()
            .any(|(_, text)| text.starts_with(".agengo/principles.md: still empty")));
    }

    #[test]
    fn a_folder_outside_git_fails_with_a_hint() {
        let dir = tempfile::tempdir().unwrap();
        let found = checks(dir.path());
        assert!(found
            .iter()
            .any(|(level, text)| matches!(level, Level::Fail) && text.contains("git init")));
    }
    #[test]
    fn agy_permissions_are_read_from_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        assert!(matches!(
            agy_permission_check(Some(&file)),
            (Level::Warn, _)
        ));
        std::fs::write(&file, r#"{"permissions":{"allow":["command(git)"]}}"#).unwrap();
        let (level, text) = agy_permission_check(Some(&file));
        assert!(matches!(level, Level::Warn));
        assert!(
            text.contains("write_file") && !text.contains("command and"),
            "{text}"
        );
        std::fs::write(
            &file,
            r#"{"permissions":{"allow":["command(*)","write_file(*)"]}}"#,
        )
        .unwrap();
        assert!(matches!(agy_permission_check(Some(&file)), (Level::Ok, _)));
    }
}
