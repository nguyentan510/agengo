//! Where the Claude subscription token comes from, per host.
//!
//! Claude Code Cloud drops `CLAUDE_CODE_OAUTH_TOKEN` from the environment it
//! hands to a session (it manages the provider itself), so a token declared
//! there never reaches the shell. agengo therefore reads the token under its
//! own name, `AGENGO_CLAUDE_TOKEN`, and passes it to Claude Code as
//! `CLAUDE_CODE_OAUTH_TOKEN`. On a local machine (WSL2, Linux, macOS)
//! `agengo auth claude` stores the token in a private file that the shell
//! loads. The token value is never printed, logged or put in a repository.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// The name a person declares the token under.
pub const TOKEN_VARIABLE: &str = "AGENGO_CLAUDE_TOKEN";
/// The name Claude Code reads.
pub const AGENT_VARIABLE: &str = "CLAUDE_CODE_OAUTH_TOKEN";

const RC_MARKER: &str = "# agengo: load the Claude token";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// Claude Code Cloud: a managed VM that filters `CLAUDE_CODE_*` variables.
    CloudVm,
    /// A machine of the user's own: WSL2, Linux, macOS.
    Local,
}

/// Which host this is, from the names of the environment variables.
pub fn host_from(names: &[String]) -> Host {
    let managed = names
        .iter()
        .any(|name| name == "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST" || name.starts_with("CCR_"));
    if managed {
        Host::CloudVm
    } else {
        Host::Local
    }
}

pub fn host() -> Host {
    host_from(&std::env::vars().map(|(name, _)| name).collect::<Vec<_>>())
}

/// The private file `agengo auth claude` writes.
pub fn env_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })?;
    Some(base.join("agengo").join("env"))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.trim().is_empty())
}

/// The token in the stored file, if there is one.
fn from_file(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("export ")?;
        let value = rest.strip_prefix(TOKEN_VARIABLE)?.strip_prefix('=')?;
        non_empty(Some(value.trim().trim_matches('\'').to_owned()))
    })
}

/// Where a token was found; never the token itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `CLAUDE_CODE_OAUTH_TOKEN` is already set: Claude Code reads it as is.
    AgentVariable,
    /// `AGENGO_CLAUDE_TOKEN` in the environment.
    Variable,
    /// The file written by `agengo auth claude`.
    File,
}

/// The token Claude Code should get, and where it came from. A
/// `CLAUDE_CODE_OAUTH_TOKEN` the user set is never replaced; then `None`.
pub fn resolve(
    get: impl Fn(&str) -> Option<String>,
    file: Option<&str>,
) -> Option<(Source, Option<String>)> {
    if non_empty(get(AGENT_VARIABLE)).is_some() {
        return Some((Source::AgentVariable, None));
    }
    if let Some(token) = non_empty(get(TOKEN_VARIABLE)) {
        return Some((Source::Variable, Some(token)));
    }
    file.and_then(from_file)
        .map(|token| (Source::File, Some(token)))
}

/// The value to set as `CLAUDE_CODE_OAUTH_TOKEN` for a Claude Code process.
pub fn token_for_claude() -> Option<String> {
    let file = env_file().and_then(|path| std::fs::read_to_string(path).ok());
    resolve(|name| std::env::var(name).ok(), file.as_deref()).and_then(|(_, token)| token)
}

/// Where a token is available from now, for `doctor`.
pub fn current_source() -> Option<Source> {
    let file = env_file().and_then(|path| std::fs::read_to_string(path).ok());
    resolve(|name| std::env::var(name).ok(), file.as_deref()).map(|(source, _)| source)
}

/// How to provide the token on this host.
pub fn guidance(host: Host) -> String {
    match host {
        Host::CloudVm => format!(
            "Claude token: run `claude setup-token` on a machine where you are logged in to Claude, then add the result to this environment's variables as {TOKEN_VARIABLE} (Claude Code Cloud removes {AGENT_VARIABLE}, so agengo reads this name and passes it to Claude Code itself)."
        ),
        Host::Local => format!(
            "Claude token (optional, instead of `/login`): run `claude setup-token`, then `agengo auth claude` and paste it; it is kept in a private file (mode 600) that your shell loads, as {TOKEN_VARIABLE}."
        ),
    }
}

/// The next step for `init`, when one is needed.
pub fn next_step(host: Host, claude_installed: bool) -> Option<String> {
    (claude_installed && host == Host::CloudVm && current_source().is_none())
        .then(|| guidance(host))
}

/// Allow only characters tokens are made of, so the stored line cannot carry
/// shell syntax.
fn valid(token: &str) -> bool {
    !token.is_empty()
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '='))
}

/// The line that makes a shell load `file`.
fn rc_block(file: &Path) -> String {
    format!("{RC_MARKER}\n[ -f \"{0}\" ] && . \"{0}\"\n", file.display())
}

/// The shell startup file for `shell` (the value of `$SHELL`).
fn rc_file(home: &Path, shell: &str) -> PathBuf {
    if shell.ends_with("zsh") {
        home.join(".zshrc")
    } else {
        home.join(".bashrc")
    }
}

fn write_private(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        // An older file may have had other permissions.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        file.write_all(text.as_bytes())?;
    }
    #[cfg(not(unix))]
    std::fs::write(path, text)?;
    Ok(())
}

/// Store `token` in `file` and make `rc` load it; returns whether `rc` changed.
pub fn store(token: &str, file: &Path, rc: &Path) -> Result<bool> {
    let token = token.trim();
    if !valid(token) {
        bail!("that does not look like a token (letters, digits, `-`, `_` and `.` only); create one with `claude setup-token`");
    }
    write_private(file, &format!("export {TOKEN_VARIABLE}='{token}'\n"))?;
    let current = std::fs::read_to_string(rc).unwrap_or_default();
    if current.contains(RC_MARKER) {
        return Ok(false);
    }
    let mut text = current;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&rc_block(file));
    std::fs::write(rc, text).with_context(|| format!("could not update {}", rc.display()))?;
    Ok(true)
}

/// Read one token from stdin, without echo when it is a terminal.
fn read_token() -> Result<String> {
    use std::io::{BufRead, IsTerminal, Write};
    let terminal = std::io::stdin().is_terminal();
    if terminal {
        eprint!("Paste the token from `claude setup-token` (it is not shown): ");
        std::io::stderr().flush().ok();
        #[cfg(unix)]
        let _ = std::process::Command::new("stty").arg("-echo").status();
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if terminal {
        #[cfg(unix)]
        let _ = std::process::Command::new("stty").arg("echo").status();
        eprintln!();
    }
    read?;
    Ok(line)
}

/// `agengo auth claude`.
pub fn auth_command() -> Result<()> {
    if host() == Host::CloudVm {
        println!("{}", guidance(Host::CloudVm));
        return Ok(());
    }
    let file = env_file().context("HOME is not set")?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is not set")?;
    let rc = rc_file(&home, &std::env::var("SHELL").unwrap_or_default());
    let changed = store(&read_token()?, &file, &rc)?;
    println!("agengo: token stored in {} (mode 600)", file.display());
    if changed {
        println!(
            "agengo: {} now loads it; open a new shell or run `. {}`. agengo reads the file itself, so it works at once.",
            rc.display(),
            file.display()
        );
    }
    println!("agengo: check it with `agengo doctor`. Never commit this file; rotate the token with `claude setup-token` if it leaks.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn cloud_is_told_by_the_managed_variables() {
        let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            host_from(&names(&["PATH", "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST"])),
            Host::CloudVm
        );
        assert_eq!(host_from(&names(&["CCR_SESSION"])), Host::CloudVm);
        assert_eq!(host_from(&names(&["PATH", "HOME"])), Host::Local);
    }

    #[test]
    fn agengo_token_is_mapped_but_a_set_agent_variable_wins() {
        let (source, token) = resolve(vars(&[(TOKEN_VARIABLE, "abc")]), None).unwrap();
        assert_eq!((source, token.as_deref()), (Source::Variable, Some("abc")));
        let (source, token) = resolve(
            vars(&[(TOKEN_VARIABLE, "abc"), (AGENT_VARIABLE, "own")]),
            None,
        )
        .unwrap();
        assert_eq!((source, token), (Source::AgentVariable, None));
        assert!(resolve(vars(&[(TOKEN_VARIABLE, "  ")]), None).is_none());
    }

    #[test]
    fn the_stored_file_is_the_fallback() {
        let (source, token) = resolve(
            vars(&[]),
            Some("export AGENGO_CLAUDE_TOKEN='sk-ant-oat01-x'\n"),
        )
        .unwrap();
        assert_eq!(
            (source, token.as_deref()),
            (Source::File, Some("sk-ant-oat01-x"))
        );
        assert!(resolve(vars(&[]), Some("export OTHER='x'\n")).is_none());
    }

    #[test]
    fn storing_writes_a_private_file_and_one_rc_block() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("cfg/agengo/env");
        let rc = dir.path().join(".bashrc");
        std::fs::write(&rc, "alias x=y")?;
        assert!(store("sk-ant-oat01-abc\n", &file, &rc)?);
        assert!(!store("sk-ant-oat01-def", &file, &rc)?);
        let text = std::fs::read_to_string(&file)?;
        assert_eq!(text, "export AGENGO_CLAUDE_TOKEN='sk-ant-oat01-def'\n");
        let rc_text = std::fs::read_to_string(&rc)?;
        assert!(rc_text.starts_with("alias x=y\n"));
        assert_eq!(rc_text.matches(RC_MARKER).count(), 1);
        assert!(rc_text.contains(&file.display().to_string()));
        assert!(!rc_text.contains("sk-ant"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file)?.permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        Ok(())
    }

    #[test]
    fn a_token_with_shell_syntax_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["", "a b", "a'; rm -rf ~; '", "$(x)"] {
            let error = store(bad, &dir.path().join("env"), &dir.path().join("rc"))
                .unwrap_err()
                .to_string();
            assert!(!error.contains(bad) || bad.is_empty(), "{error}");
        }
        assert!(!dir.path().join("env").exists());
    }

    #[test]
    fn zsh_gets_its_own_startup_file() {
        let home = Path::new("/home/u");
        assert!(rc_file(home, "/usr/bin/zsh").ends_with(".zshrc"));
        assert!(rc_file(home, "/bin/bash").ends_with(".bashrc"));
    }

    #[test]
    fn guidance_names_the_variable_and_never_a_value() {
        assert!(guidance(Host::CloudVm).contains("AGENGO_CLAUDE_TOKEN"));
        assert!(guidance(Host::Local).contains("agengo auth claude"));
    }
}
