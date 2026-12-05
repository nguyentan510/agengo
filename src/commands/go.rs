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

/// Print where the repository is: a line for people, or one JSON object
/// (`stage`, the `step` of 2 and the `commands` that follow) for an agent.
fn say(json: bool, step: u8, stage: &str, text: &str, commands: &[String]) {
    say_with(json, step, stage, text, commands, Value::Null);
}

/// `say`, with more keys (an object) in the JSON form.
fn say_with(json: bool, step: u8, stage: &str, text: &str, commands: &[String], extra: Value) {
    let phase = if step == 1 { "Scope" } else { "Execute" };
    if json {
        let mut body = json!({"step":step,"of":2,"phase":phase.to_lowercase(),"stage":stage,"text":text,"commands":commands});
        if let (Some(object), Some(more)) = (body.as_object_mut(), extra.as_object()) {
            object.extend(more.clone());
        }
        println!("{body}");
        return;
    }
    println!("[GO] Step {step} of 2 · {phase} · {text}");
    for command in commands {
        println!("Command — {command}");
    }
}

fn run_exists(repo: &Repo, id: &str) -> bool {
    repo.data.join("state.sqlite3").exists()
        && Store::open(&repo.data).is_ok_and(|store| store.run(id).is_ok())
}

pub(crate) fn go(
    cwd: &Path,
    idea: Option<String>,
    agent: Option<String>,
    json: bool,
) -> Result<i32> {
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
            say(
                json,
                1,
                "no_spec",
                "There is no spec yet.",
                &["agengo go \"your idea in your own words\"".into()],
            );
            return Ok(0);
        };
        if !json {
            println!("[GO] Step 1 of 2 · Scope · Turning your idea into a spec.");
        }
        return spec::execute(
            &repo.root,
            spec_args(Some(idea), None, Some(spec_path), agent, json),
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
        if !json {
            println!(
                "[GO] Step 1 of 2 · Scope · The spec is not approved yet. Answer, then approve it."
            );
        }
        return spec::execute(
            &repo.root,
            spec_args(None, Some(spec_path), None, agent, json),
        );
    }
    if !json {
        println!("[GO] Step 1 of 2 · Scope · The spec is approved.");
    }
    let plans = plan_files(&repo.root);
    if plans.is_empty() {
        let advice = spec::select_stories(&loaded, None)
            .map(|stories| lane::advise(&loaded, &stories))
            .ok();
        let plan_command = format!(
            "agengo plan --spec {} --format yaml > .agengo/plans/<run-id>.yaml   (the plan is printed, so save it)",
            spec::SPEC_PATH
        );
        let single_command = format!(
            "agengo plan --spec {} --lane single --format yaml > .agengo/plans/<run-id>.yaml   (lane S: one task, one agent session, one independent review)",
            spec::SPEC_PATH
        );
        let (text, commands, lane_name) = match &advice {
            Some(advice) if advice.lane == lane::Lane::Single => (
                format!(
                    "No plan yet. This is small ({}), so lane S is suggested: one agent session builds it all and one independent reviewer checks it. Draft the plan, then read it before it runs.",
                    advice.reason()
                ),
                vec![single_command.clone(), plan_command.clone()],
                "single",
            ),
            Some(advice) => (
                format!(
                    "No plan yet ({}). Draft one that covers the spec, then read it before it runs.",
                    advice.reason()
                ),
                vec![plan_command.clone()],
                "plan",
            ),
            None => (
                "No plan yet. Draft one that covers the spec, then read it before it runs."
                    .to_owned(),
                vec![plan_command.clone()],
                "plan",
            ),
        };
        say_with(
            json,
            2,
            "no_plan",
            &text,
            &commands,
            json!({"lane":lane_name,"lane_reason":advice.as_ref().map(lane::Advice::reason)}),
        );
        return Ok(0);
    }
    // One item per plan file: its stage, a sentence, the commands that follow and the file.
    let mut items: Vec<(&str, String, Vec<String>, String)> = Vec::new();
    for file in plans {
        let shown = file
            .strip_prefix(&repo.root)
            .unwrap_or(&file)
            .display()
            .to_string();
        items.push(match commands::run::run_id_from(&file) {
            Some(id) if run_exists(&repo, &id) => (
                "run_exists",
                format!("Run {id} exists."),
                vec![
                    format!("agengo status {id}   (progress)"),
                    format!("agengo inbox {id} --next   (the request to answer first)"),
                    format!("agengo resume {id}   (continue after an answer or an interruption)"),
                ],
                shown,
            ),
            Some(id) => (
                "plan_not_run",
                format!("Plan {shown} has not run yet. Read it, then start it."),
                vec![
                    format!("agengo plan --file {shown} --brief"),
                    format!("agengo run {shown} --estimate   (a cost range from your earlier runs)"),
                    format!("agengo run {shown} --id {id}"),
                ],
                shown,
            ),
            None => (
                "plan_name_invalid",
                format!("{shown}: its name is not a valid run ID; name plan files after their run, such as p1-login.yaml."),
                Vec::new(),
                shown,
            ),
        });
    }
    if json {
        let plans: Vec<Value> = items
            .iter()
            .map(|(stage, text, commands, file)| {
                json!({"file":file,"stage":stage,"text":text,"commands":commands})
            })
            .collect();
        println!(
            "{}",
            json!({"step":2,"of":2,"phase":"execute","stage":"plans","plans":plans})
        );
    } else {
        for (_, text, commands, _) in items {
            say(false, 2, "", &text, &commands);
        }
    }
    Ok(0)
}

fn spec_args(
    idea: Option<String>,
    path: Option<PathBuf>,
    output: Option<PathBuf>,
    agent: Option<String>,
    json: bool,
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
        json,
        agent,
        auth: adapter::Auth::Subscription,
        timeout: 900,
        roles: None,
    }
}
