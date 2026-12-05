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

/// What `init` has to say, in the long (`--verbose`) or the short form, or
/// as one JSON object.
struct Output {
    json: bool,
    verbose: bool,
    /// The short form collects `✓` and `!` lines and prints them together.
    status: Vec<(&'static str, String)>,
}

impl Output {
    /// The JSON result: never asks a question, one object.
    fn print_json(
        ok: bool,
        findings: &[preflight::Finding],
        changes: &[(String, init::Change)],
        steps: &[String],
    ) {
        let level = |f: &preflight::Finding| match f.severity {
            preflight::Severity::Warn => "warn",
            _ => "stop",
        };
        println!(
            "{}",
            json!({
                "ok": ok,
                "findings": findings.iter().map(|f| json!({"level": level(f), "code": f.code, "text": f.text})).collect::<Vec<_>>(),
                "changes": changes.iter().map(|(path, change)| json!({"path": path, "change": change.label()})).collect::<Vec<_>>(),
                "next_steps": steps,
            })
        );
    }

    /// Report findings that stop `init`.
    fn stop(&self, findings: &[preflight::Finding]) {
        if self.json {
            Self::print_json(false, findings, &[], &[]);
            return;
        }
        for found in findings
            .iter()
            .filter(|f| f.severity != preflight::Severity::Warn)
        {
            eprintln!("agengo: {}", found.text);
        }
    }

    /// Report findings that do not stop `init` but will matter later.
    fn warn(&mut self, findings: &[preflight::Finding]) {
        if self.json || findings.is_empty() {
            return;
        }
        if self.verbose {
            println!("[PREFLIGHT] things that will matter later (init goes ahead):");
            for found in findings {
                println!("- {}", found.text);
            }
        } else {
            for found in findings {
                self.status.push(("!", found.text.clone()));
            }
        }
    }

    fn created_repository(&mut self, cwd: &std::path::Path) {
        if self.json {
            return;
        }
        if self.verbose {
            println!("[INIT] created a Git repository in {}", cwd.display());
        } else {
            self.status
                .push(("✓", "Git        created a repository here".to_owned()));
        }
    }

    fn chosen_agent(&mut self, root: &std::path::Path) {
        // Nothing is written for the agent: `.agengo/config.yaml` is committed and
        // shared, so one person's host must not choose for the whole team. The
        // agent running the command is picked again each time (driver::selection).
        let Ok(driver::Selection::Chosen { name, source }) = driver::selection(None, root) else {
            return;
        };
        if self.json {
            return;
        }
        if self.verbose {
            println!(
                "[AGENT] commands here will use {name} ({}); `agengo agent use NAME` changes it",
                source.describe()
            );
        } else {
            self.status
                .push(("✓", format!("Agent      {name} ({})", source.describe())));
        }
    }

    /// Print what was done; returns the short form's to-do items.
    fn print_done(
        &mut self,
        root: &std::path::Path,
        changes: &[(String, init::Change)],
    ) -> Vec<String> {
        if self.verbose {
            init::report(root, changes);
            return Vec::new();
        }
        let (lines, todo) = init::summary(root, changes);
        self.status.extend(lines);
        self.status.sort_by_key(|(mark, _)| *mark != "✓");
        println!("agengo init · {}", root.display());
        for (mark, text) in &self.status {
            println!("  {mark} {text}");
        }
        todo
    }

    /// Print what is left to do before the first run.
    fn print_next(&self, mut next: Vec<String>, steps: Vec<String>) {
        if self.verbose {
            if !steps.is_empty() {
                println!("[READY?] init is done; before the first run:");
                for (number, step) in steps.iter().enumerate() {
                    println!("{}. {step}", number + 1);
                }
            }
            return;
        }
        next.extend(steps);
        println!("Next:");
        for (number, step) in next.iter().enumerate() {
            println!("  {}. {step}", number + 1);
        }
    }
}

/// The repository containing `cwd`, created with `git init` when allowed.
/// `None` means `init` has already said why it cannot go on.
fn repository_root(
    cwd: &std::path::Path,
    git_init: bool,
    output: &mut Output,
    findings: &mut Vec<preflight::Finding>,
) -> Result<Option<PathBuf>> {
    if let Some(root) = top_level(cwd)? {
        return Ok(Some(root));
    }
    let at_home = offer::is_home_or_root(
        cwd,
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .as_deref(),
    );
    let create = git_init
        || (!output.json
            && interactive()
            && !at_home
            && offer::confirm(&format!(
                "{} is not a Git repository. Create one here with `git init`?",
                cwd.display()
            ))?);
    if !create {
        findings.push(preflight::Finding {
            severity: preflight::Severity::Block,
            code: "not-a-repository",
            text: if at_home {
                "this is your home folder (or the filesystem root), not a project, so agengo does not offer to create a repository here. `cd` into your project, or run `agengo init --git-init` if you really mean it.".into()
            } else {
                "this folder is not a Git repository. Run `git init` (or `agengo init --git-init`), or `cd` into an existing repository, then run `agengo init` again.".into()
            },
        });
        output.stop(findings);
        return Ok(None);
    }
    let created = process::run(
        process::git_command().current_dir(cwd).args(["init", "-q"]),
        None,
        None,
    )?;
    if !created.status.success() {
        bail!(
            "git init failed: {}",
            String::from_utf8_lossy(&created.stderr).trim()
        );
    }
    output.created_repository(cwd);
    Ok(Some(
        top_level(cwd)?.context("git init did not create a repository")?,
    ))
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
    let mut output = Output {
        json,
        verbose,
        status: Vec::new(),
    };
    let environment = platform::detect();
    let mut findings = preflight::machine(cwd, &environment);
    if findings.iter().any(|f| f.severity == Severity::Hard) {
        output.stop(&findings);
        return Ok(1);
    }
    let Some(root) = repository_root(cwd, git_init, &mut output, &mut findings)? else {
        return Ok(1);
    };
    findings.extend(preflight::repository(&root, &environment));
    if skip_checks {
        findings.clear();
    } else if findings.iter().any(|f| f.severity == Severity::Block) {
        output.stop(&findings);
        if !json {
            eprintln!(
                "agengo: fix this and run `agengo init` again (`--skip-checks` goes ahead anyway)."
            );
        }
        return Ok(1);
    } else {
        output.warn(&findings);
    }
    let changes = init::install(&root, agents_md)?;
    if json {
        output.chosen_agent(&root);
        let steps = preflight::next_steps(&root, &environment);
        Output::print_json(true, &findings, &changes, &steps);
        return Ok(0);
    }
    if verbose {
        output.chosen_agent(&root);
        let next = output.print_done(&root, &changes);
        if interactive() {
            offer::first_commit(&root)?;
            offer_sandbox_tools(&root, &environment)?;
        }
        output.print_next(next, preflight::next_steps(&root, &environment));
        return Ok(0);
    }
    short(&root, &environment, &findings, &changes)?;
    Ok(0)
}

fn has_commit(root: &std::path::Path) -> bool {
    process::run(
        process::git_command()
            .current_dir(root)
            .args(["rev-parse", "--verify", "--quiet", "HEAD"]),
        None,
        None,
    )
    .is_ok_and(|o| o.status.success())
}

fn sandbox_tools_missing(root: &std::path::Path, environment: &platform::Environment) -> bool {
    use platform::Environment;
    matches!(
        environment,
        Environment::Linux | Environment::Wsl2(_) | Environment::Container
    ) && ["bwrap", "socat"]
        .into_iter()
        .any(|program| process::resolve(std::ffi::OsStr::new(program), root).is_none())
}

/// The agent line. With several agents and no host, a terminal is asked once
/// and the answer is kept for this clone only (never in the committed config);
/// without a terminal the command is printed.
fn agent_line(root: &std::path::Path) -> (Option<String>, (&'static str, String)) {
    use driver::Selection;
    let installed = driver::installed(root);
    let preferred = |names: &[String]| {
        names
            .iter()
            .position(|n| Some(n.as_str()) == driver::host())
            .or_else(|| names.iter().position(|n| n == driver::CLAUDE))
            .unwrap_or(0)
    };
    match driver::selection(None, root) {
        Ok(Selection::Chosen { name, .. }) => (Some(name.clone()), ("✓", format!("Agent      {name}"))),
        Ok(Selection::Several(names)) => {
            let default = preferred(&names);
            if interactive() {
                if let Ok(index) = offer::choose("Which agent should agengo use?", &names, default)
                {
                    let name = names[index].clone();
                    if driver::set_local_agent(root, Some(&name)).is_ok() {
                        return (Some(name.clone()), ("✓", format!("Agent      {name}")));
                    }
                }
            }
            (
                None,
                (
                    "✗",
                    format!("Agent      run `agengo agent use {}` ({} installed)", names[default], names.join(", ")),
                ),
            )
        }
        Ok(Selection::Nothing) | Err(_) if installed.is_empty() => (
            None,
            (
                "✗",
                "Agent      none found: `npm install -g @anthropic-ai/claude-code`, then `agengo init`".to_owned(),
            ),
        ),
        _ => (None, ("✗", "Agent      run `agengo agent use NAME`".to_owned())),
    }
}

/// The short form: Files, Agent, what is missing to log in, and one next step.
/// Each `✗` or `!` line carries one command; the rest is left to `doctor`.
fn short(
    root: &std::path::Path,
    environment: &platform::Environment,
    findings: &[preflight::Finding],
    changes: &[(String, init::Change)],
) -> Result<()> {
    use credentials::Host;
    let count = |label: &str| changes.iter().filter(|(_, c)| c.label() == label).count();
    let (created, updated) = (count("created"), count("updated"));
    let files = match (created, updated) {
        (0, 0) => "up to date".to_owned(),
        (c, 0) => format!("{c} created"),
        (0, u) => format!("{u} updated"),
        (c, u) => format!("{c} created, {u} updated"),
    };
    let mut status = vec![("✓", format!("Files      {files}"))];
    if changes.iter().any(|(path, _)| path.ends_with(".bak")) {
        status.push((
            "!",
            "Skill      yours was replaced; the old text is the .bak file".to_owned(),
        ));
    }
    for found in findings {
        match found.code {
            "environment" if environment.tier() == 3 => status.push((
                "!",
                "Machine    native Windows is experimental: use WSL2 (`wsl --install -d Ubuntu-24.04`; docs/platforms.md)".to_owned(),
            )),
            "git-identity" => status.push((
                "!",
                "Git        run `git config --global user.name \"Your Name\"` and `git config --global user.email you@example.com`".to_owned(),
            )),
            "git-is-windows-program" => status.push(("!", found.text.clone())),
            _ => {}
        }
    }
    let (agent, line) = agent_line(root);
    status.push(line);
    if agent.as_deref() == Some(driver::CLAUDE) && credentials::current_source().is_none() {
        if credentials::host() == Host::CloudVm {
            status.push((
                "!",
                format!(
                    "Token      add {} to this Environment (value from `claude setup-token`)",
                    credentials::TOKEN_VARIABLE
                ),
            ));
        } else if doctor::claude_login(root) == Some(false) {
            status.push((
                "✗",
                "Login      run `claude`, then `/login` (or `agengo auth claude`)".to_owned(),
            ));
        }
    }
    if interactive() {
        offer::first_commit(root)?;
        offer_sandbox_tools(root, environment)?;
    }
    if !has_commit(root) {
        status.push((
            "!",
            "Commit     git add -A && git commit -m \"Initial commit\"".to_owned(),
        ));
    }
    if sandbox_tools_missing(root, environment) {
        status.push((
            "!",
            "Sandbox    run `agengo setup --apply` (bubblewrap, socat)".to_owned(),
        ));
    }
    status.sort_by_key(|(mark, _)| match *mark {
        "✓" => 0,
        "!" => 1,
        _ => 2,
    });
    println!("agengo init · {}", root.display());
    for (mark, text) in &status {
        println!("  {mark} {text}");
    }
    println!("Next: agengo doctor (`git add .agengo` to share these files)");
    Ok(())
}
