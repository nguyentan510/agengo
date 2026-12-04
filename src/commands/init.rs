//! `agengo init`: check the machine and repository, write the files, and say what is still missing.

use crate::*;

/// Whether a person can answer a question on this terminal.
fn interactive() -> bool {
    use std::io::IsTerminal;
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn top_level(cwd: &std::path::Path) -> Result<Option<PathBuf>> {
    let output = process::run(
        process::git_command()
            .current_dir(cwd)
            .args(["rev-parse", "--show-toplevel"]),
        None,
        None,
    )?;
    Ok(output
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&output.stdout).trim_end_matches('\n'))))
}

/// On Linux and WSL2, offer to install the sandbox tools that are missing.
fn offer_sandbox_tools(root: &std::path::Path, environment: &platform::Environment) -> Result<()> {
    use platform::Environment;
    if !matches!(
        environment,
        Environment::Linux | Environment::Wsl2(_) | Environment::Container
    ) {
        return Ok(());
    }
    let missing = ["bwrap", "socat"]
        .into_iter()
        .any(|program| process::resolve(std::ffi::OsStr::new(program), root).is_none());
    if missing
        && offer::confirm(
            "The sandbox tools (bubblewrap, socat) are missing. Install them now with `agengo setup --apply` (uses apt-get, may ask for your password)?",
        )?
    {
        setup::run_setup(root, true)?;
    }
    Ok(())
}

/// `agengo init`: check what init needs, then write the files and say what
/// is still missing before a run. With `json` it prints one JSON object and
/// never asks a question.
pub(crate) fn init_command(
    cwd: &std::path::Path,
    agents_md: bool,
    git_init: bool,
    skip_checks: bool,
    json: bool,
    verbose: bool,
) -> Result<i32> {
    use preflight::Severity;
    // The short form collects `✓` and `!` lines and prints them together.
    let mut status: Vec<(&str, String)> = Vec::new();
    let environment = platform::detect();
    let emit = |ok: bool,
                findings: &[preflight::Finding],
                changes: &[(String, init::Change)],
                steps: &[String]| {
        let severity = |f: &preflight::Finding| match f.severity {
            Severity::Warn => "warn",
            _ => "stop",
        };
        println!(
            "{}",
            json!({
                "ok": ok,
                "findings": findings.iter().map(|f| json!({"level": severity(f), "code": f.code, "text": f.text})).collect::<Vec<_>>(),
                "changes": changes.iter().map(|(path, change)| json!({"path": path, "change": change.label()})).collect::<Vec<_>>(),
                "next_steps": steps,
            })
        );
    };
    let stop = |findings: &[preflight::Finding]| {
        if json {
            emit(false, findings, &[], &[]);
        } else {
            for found in findings.iter().filter(|f| f.severity != Severity::Warn) {
                eprintln!("agengo: {}", found.text);
            }
        }
    };
    let mut findings = preflight::machine(cwd, &environment);
    if findings.iter().any(|f| f.severity == Severity::Hard) {
        stop(&findings);
        return Ok(1);
    }
    let root = match top_level(cwd)? {
        Some(root) => root,
        None => {
            let at_home = offer::is_home_or_root(
                cwd,
                std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .map(PathBuf::from)
                    .as_deref(),
            );
            let create = git_init
                || (!json
                    && interactive()
                    && !at_home
                    && offer::confirm(&format!(
                        "{} is not a Git repository. Create one here with `git init`?",
                        cwd.display()
                    ))?);
            if !create {
                findings.push(preflight::Finding {
                    severity: Severity::Block,
                    code: "not-a-repository",
                    text: if at_home {
                        "this is your home folder (or the filesystem root), not a project, so agengo does not offer to create a repository here. `cd` into your project, or run `agengo init --git-init` if you really mean it.".into()
                    } else {
                        "this folder is not a Git repository. Run `git init` (or `agengo init --git-init`), or `cd` into an existing repository, then run `agengo init` again.".into()
                    },
                });
                stop(&findings);
                return Ok(1);
            }
            let output = process::run(
                process::git_command().current_dir(cwd).args(["init", "-q"]),
                None,
                None,
            )?;
            if !output.status.success() {
                bail!(
                    "git init failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                );
            }
            if !json {
                if verbose {
                    println!("[INIT] created a Git repository in {}", cwd.display());
                } else {
                    status.push(("✓", "Git        created a repository here".to_owned()));
                }
            }
            top_level(cwd)?.context("git init did not create a repository")?
        }
    };
    findings.extend(preflight::repository(&root, &environment));
    if skip_checks {
        findings.clear();
    } else if findings.iter().any(|f| f.severity == Severity::Block) {
        stop(&findings);
        if !json {
            eprintln!(
                "agengo: fix this and run `agengo init` again (`--skip-checks` goes ahead anyway)."
            );
        }
        return Ok(1);
    } else if !json && !findings.is_empty() {
        if verbose {
            println!("[PREFLIGHT] things that will matter later (init goes ahead):");
            for found in &findings {
                println!("- {}", found.text);
            }
        } else {
            for found in &findings {
                status.push(("!", found.text.clone()));
            }
        }
    }
    let changes = init::install(&root, agents_md)?;
    // Nothing is written for the agent: `.agengo/config.yaml` is committed and
    // shared, so one person's host must not choose for the whole team. The
    // agent running the command is picked again each time (driver::selection).
    let agent = match driver::selection(None, &root) {
        Ok(driver::Selection::Chosen { name, source }) => Some((name, source)),
        _ => None,
    };
    if !json {
        if let Some((name, source)) = &agent {
            if verbose {
                println!("[AGENT] commands here will use {name} ({}); `agengo agent use NAME` changes it", source.describe());
            } else {
                status.push(("✓", format!("Agent      {name} ({})", source.describe())));
            }
        }
    }
    let steps = preflight::next_steps(&root, &environment);
    if json {
        emit(true, &findings, &changes, &steps);
        return Ok(0);
    }
    let mut next = Vec::new();
    if verbose {
        init::report(&root, &changes);
    } else {
        let (lines, todo) = init::summary(&root, &changes);
        status.extend(lines);
        next = todo;
        status.sort_by_key(|(mark, _)| *mark != "✓");
        println!("agengo init · {}", root.display());
        for (mark, text) in &status {
            println!("  {mark} {text}");
        }
    }
    if interactive() {
        offer::first_commit(&root)?;
        offer_sandbox_tools(&root, &environment)?;
    }
    let steps = preflight::next_steps(&root, &environment);
    if verbose {
        if !steps.is_empty() {
            println!("[READY?] init is done; before the first run:");
            for (number, step) in steps.iter().enumerate() {
                println!("{}. {step}", number + 1);
            }
        }
    } else {
        next.extend(steps);
        println!("Next:");
        for (number, step) in next.iter().enumerate() {
            println!("  {}. {step}", number + 1);
        }
    }
    Ok(0)
}
