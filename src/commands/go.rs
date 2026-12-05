//! `agengo go`: one entry point for the two phases. It looks at where the
//! repository is (no spec, an unapproved spec, an approved spec without a
//! plan, a plan without a run, a run) and does or prints only the next step,
//! stopping at each approval. It adds no logic of its own: every step is an
//! existing command, so approvals, digests and the invariants are unchanged.

use crate::*;
use std::path::Path;

/// Plan files in `.agengo/plans/`, sorted by name.
fn plan_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(init::PLANS_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("yaml" | "yml" | "json")
            )
        })
        .collect();
    files.sort();
    files
}

fn run_exists(repo: &Repo, id: &str) -> bool {
    repo.data.join("state.sqlite3").exists()
        && Store::open(&repo.data).is_ok_and(|store| store.run(id).is_ok())
}

pub(crate) fn go(cwd: &Path, idea: Option<String>, agent: Option<String>) -> Result<i32> {
    let repo = Repo::open(cwd)?;
    // The spec lives at the repository root. `agengo spec` resolves its
    // default path from the directory it runs in, so from anywhere else (a
    // subfolder, or `-C`) pass the root's path instead.
    let at_root = std::env::current_dir()
        .and_then(|here| Ok((here.canonicalize()?, repo.root.canonicalize()?)))
        .is_ok_and(|(here, root)| here == root);
    let spec_path = if at_root {
        PathBuf::from(spec::SPEC_PATH)
    } else {
        repo.root.join(spec::SPEC_PATH)
    };
    let spec_file = repo.root.join(spec::SPEC_PATH);
    if !spec_file.exists() {
        let Some(idea) = idea else {
            println!("[GO] Step 1 of 2 · Scope · There is no spec yet.");
            println!("Command — agengo go \"your idea in your own words\"");
            return Ok(0);
        };
        println!("[GO] Step 1 of 2 · Scope · Turning your idea into a spec.");
        return spec::execute(
            &repo.root,
            spec_args(Some(idea), None, Some(spec_path), agent),
        );
    }
    if idea.is_some() {
        bail!(
            "{} already exists; run `agengo go` without an idea to continue, or `agengo spec --idea … --force` to start over",
            spec::SPEC_PATH
        );
    }
    let loaded = spec::load(&spec_file)?;
    if !spec::approved(&loaded) {
        println!(
            "[GO] Step 1 of 2 · Scope · The spec is not approved yet. Answer, then approve it."
        );
        return spec::execute(&repo.root, spec_args(None, Some(spec_path), None, agent));
    }
    println!("[GO] Step 1 of 2 · Scope · The spec is approved.");
    let plans = plan_files(&repo.root);
    if plans.is_empty() {
        println!("[GO] Step 2 of 2 · Execute · No plan yet. Draft one that covers the spec, then read it before it runs.");
        println!("Command — agengo plan --spec {} --format yaml > .agengo/plans/<run-id>.yaml   (the plan is printed, so save it)", spec::SPEC_PATH);
        return Ok(0);
    }
    for file in plans {
        let shown = file
            .strip_prefix(&repo.root)
            .unwrap_or(&file)
            .display()
            .to_string();
        match commands::run::run_id_from(&file) {
            Some(id) if run_exists(&repo, &id) => {
                println!("[GO] Step 2 of 2 · Execute · Run {id} exists.");
                println!("Command — agengo status {id}   (progress)");
                println!("Command — agengo inbox {id} --next   (the request to answer first)");
                println!("Command — agengo resume {id}   (continue after an answer or an interruption)");
            }
            Some(id) => {
                println!("[GO] Step 2 of 2 · Execute · Plan {shown} has not run yet. Read it, then start it.");
                println!("Command — agengo plan --file {shown} --brief");
                println!("Command — agengo run {shown} --id {id}");
            }
            None => println!("- {shown}: its name is not a valid run ID; name plan files after their run, such as p1-login.yaml."),
        }
    }
    Ok(0)
}

fn spec_args(
    idea: Option<String>,
    path: Option<PathBuf>,
    output: Option<PathBuf>,
    agent: Option<String>,
) -> spec::Command {
    spec::Command {
        idea,
        path,
        output,
        force: false,
        answers: Vec::new(),
        decisions: Vec::new(),
        proceed: false,
        approve: false,
        depth: None,
        json: false,
        agent,
        auth: adapter::Auth::Subscription,
        timeout: 900,
        roles: None,
    }
}
