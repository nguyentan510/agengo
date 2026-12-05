//! `agengo run`: start a run from a plan and hand it to the engine.

use crate::*;

/// Checks a plan's spec coverage and prints the warnings; returns the spec to
/// keep with the run.
pub(crate) fn checked_spec(plan: &plan::Plan, repo: &Repo) -> Result<Option<Value>> {
    Ok(spec::coverage(plan, &repo.root)?.map(|(spec, warnings)| {
        for warning in warnings {
            eprintln!("agengo: warning: {warning}");
        }
        spec
    }))
}

/// The run ID a plan file names: its file name without the extension, for a
/// plan kept in `.agengo/plans/` whose name is a valid run ID
/// (`.agengo/plans/p1-admin.yaml` → `p1-admin`). Plans elsewhere, such as a
/// reused `plan.yaml`, keep getting a generated ID.
pub(crate) fn run_id_from(plan_file: &std::path::Path) -> Option<String> {
    if !plan_file
        .parent()?
        .ends_with(std::path::Path::new(init::PLANS_DIR))
    {
        return None;
    }
    let stem = plan_file.file_stem()?.to_str()?;
    identifier(stem, "run id").ok()?;
    Some(stem.to_owned())
}

pub(crate) fn start(repo: &Repo, args: Run) -> Result<bool> {
    let plan = contract::load_plan(&args.plan_file)?;
    let spec_body = checked_spec(&plan, repo)?;
    if args.estimate {
        estimate::print(repo, &plan)?;
        return Ok(true);
    }
    let profile = contract::profile(args.roles.as_deref())?;
    let agent = adapter::select(args.agent.as_deref(), &repo.root)?;
    adapter::check_sandbox(agent.as_deref(), &repo.root)?;
    agent_check::warn_if_unchecked(&repo.data, agent.as_deref());
    let mode = match args.builder_handoff {
        Some(Handoff::Commit) => "commit",
        Some(Handoff::Worktree) => "worktree",
        None => agent.as_deref().map_or("worktree", driver::default_handoff),
    };
    // Without --id the run is named after the plan file, so the plan, the
    // branch agengo/<run-id> and the reports share one name.
    let named = args.id.is_none();
    let id = args
        .id
        .clone()
        .or_else(|| run_id_from(&args.plan_file))
        .unwrap_or_else(|| engine::id()[..12].to_owned());
    identifier(&id, "run id")?;
    let _lock = store::lock(&repo.data, &id)?;
    let store = Store::open(&repo.data)?;
    refuse_existing_run(repo, &store, &id, named)?;
    let base = check_start_point(repo, &args, agent.as_deref())?;
    check_plan_runs_here(&plan, repo)?;
    let requested = choose_jobs(&plan, args.jobs);
    if let Some(warning) = crate::preflight::low_disk(&repo.root, requested) {
        eprintln!("agengo: warning: {warning}");
    }
    let jobs = i64::try_from(requested).context("--jobs is too large")?;
    let timeout = i64::try_from(args.timeout).context("--timeout is too large")?;
    let review_limit = i64::try_from(args.review_limit).context("--review-limit is too large")?;
    let gate_limit = i64::try_from(args.gate_limit).context("--gate-limit is too large")?;
    if let Some(usd) = args.budget {
        eprintln!("agengo: cost limit {} (new tasks stop being started once the reported cost reaches it)", usage::dollars(usd));
    }
    eprintln!(
        "agengo: run {id} · {} · handoff {mode} · jobs {jobs} · review limit {review_limit} · gate limit {gate_limit} · timeout {timeout}s per attempt{}",
        adapter::label(agent.as_deref(), args.auth.into()),
        if args.await_approval {
            " · waits for plan approval"
        } else {
            ""
        }
    );
    let notice = store.atomic(|| {
        store.0.execute("INSERT INTO runs (id,base,tip,state,jobs,agent,timeout,review_limit,gate_limit) VALUES (?,?,?,?,?,?,?,?,?)",
            params![id,base,base,if args.await_approval {"awaiting_approval"} else {"running"},jobs,agent,timeout,review_limit,gate_limit])?;
        store.0.execute("INSERT INTO plans VALUES (?,1,?)",params![id,plan.to_value().to_string()])?;
        store.0.execute("INSERT INTO run_handoff VALUES (?,?)",params![id,mode])?;
        if let Some(usd) = args.budget {
            store.0.execute("INSERT INTO run_budget (run_id,usd) VALUES (?,?)",params![id,usd])?;
        }
        store.0.execute("INSERT INTO run_auth VALUES (?,?)",params![id,adapter::Auth::from(args.auth).as_str()])?;
        store.0.execute("INSERT INTO run_role_profiles VALUES (?,?)",params![id,profile.to_string()])?;
        spec::keep_with_run(&store,&id,&plan,spec_body.as_ref())?;
        for task in &plan.tasks {
            store.0.execute("INSERT INTO tasks (run_id,id) VALUES (?,?)",params![id,task.id])?;
        }
        let tasks = plan.tasks.len();
        if args.await_approval {
            store.notice(&id,None,"approval",&plan.goal,json!({
                "situation":format!("Plan v1 has {}, starting from commit {base}.",count(tasks,"task")),
                "recommendation":"Approve after confirming the scopes and acceptance criteria.",
                "reason":"The run executes the tasks and check commands in this version.",
                "response":"Approve or reject the plan.","impact":"The run waits for approval before the first dispatch.",
                "commands":plan.command_lines()
            }),Some(json!({"phase":"plan","head":base})))?;
            Ok(None)
        } else {
            Ok(Some(store.notice(&id,None,"progress",&plan.goal,json!({
                "situation":format!("Starting plan v1 with {} from commit {base}.",count(tasks,"task"))}),None)?))
        }
    })?;
    if let Some(notice) = notice {
        show(&notice)?;
    }
    engine::Engine::new(repo, &store, &id)?.execute()
}

/// A run or integration branch with this ID must not exist yet.
fn refuse_existing_run(repo: &Repo, store: &Store, id: &str, named: bool) -> Result<()> {
    if store
        .one("SELECT 1 FROM runs WHERE id=?", &[&id])?
        .is_some()
    {
        if named {
            bail!(
                "run already exists: {id} (named after the plan file); use agengo resume {id}, or pass --id for a new run"
            );
        }
        bail!("run already exists: {id}; use resume");
    }
    if repo.current(&engine::reference(id))?.is_some() {
        if named {
            bail!(
                "integration branch already exists: agengo/{id} (the run is named after the plan file); pass --id for another name"
            );
        }
        bail!("integration branch already exists: agengo/{id}");
    }
    Ok(())
}

/// Check that the repository has something to build on, say what the agents
/// will not see, and return the commit the run starts from.
fn check_start_point(repo: &Repo, args: &Run, agent: Option<&str>) -> Result<String> {
    if repo.current("HEAD")?.is_none() {
        bail!("this repository has no commits yet; run `git add -A && git commit -m \"Initial commit\"` so agengo has a base to build on");
    }
    let base = repo.sha(&args.base)?;
    if matches!(args.auth, AuthMode::Subscription)
        && std::env::var_os("ANTHROPIC_API_KEY").is_some()
    {
        eprintln!("agengo: note: ANTHROPIC_API_KEY is set but agengo removes it for agents (--auth subscription); pass --auth api to bill the key instead.");
    }
    let pending = repo.git(&["status", "--porcelain"])?;
    if !pending.is_empty() {
        eprintln!(
            "agengo: warning: {} file(s) are not committed. Agents build from {}, so they will not see those changes; commit them first if the run needs them.",
            pending.lines().count(),
            args.base
        );
    }
    if agent.is_none() && adapter::claude_logged_out(&repo.root) {
        bail!("Claude Code is not logged in, so the run would stop at its first step; run `claude`, then `/login` (`agengo agent check` confirms it)");
    }
    Ok(base)
}

/// Warn about what the plan needs that is missing or ignored, and stop when
/// the plan cannot run on this machine.
fn check_plan_runs_here(plan: &plan::Plan, repo: &Repo) -> Result<()> {
    let preflight = plan.preflight(&repo.root, &platform::detect(), &|program, base| {
        process::resolve(program, base)
    });
    for warning in &preflight.warnings {
        eprintln!("agengo: warning: {warning}");
    }
    for warning in
        plan.ignored_program_warnings(&|path| repo.git(&["check-ignore", "-q", "--", path]).is_ok())
    {
        eprintln!("agengo: warning: {warning}");
    }
    let setup_words: Vec<&str> = plan
        .setup
        .iter()
        .chain(plan.tasks.iter().flat_map(|task| &task.setup))
        .flatten()
        .map(String::as_str)
        .collect();
    for (kind, warning) in crate::preflight::worktree_gaps(&repo.root) {
        let word = if kind == "lfs" { "lfs" } else { "submodule" };
        if !setup_words.contains(&word) {
            eprintln!("agengo: warning: {warning}");
        }
    }
    if !preflight.errors.is_empty() {
        bail!(
            "the plan cannot run here:\n- {}",
            preflight.errors.join("\n- ")
        );
    }
    Ok(())
}

/// How many tasks to run at once: `--jobs N`, `--jobs auto` (0), or one.
fn choose_jobs(plan: &plan::Plan, jobs: Option<u64>) -> u64 {
    // SQLite integers are signed 64-bit.
    let width = u64::try_from(plan.parallel_width()).unwrap_or(1);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    match jobs {
        Some(0) => {
            let chosen = width.min(cores).clamp(1, AUTO_JOBS_CAP);
            eprintln!("agengo: --jobs auto: {chosen} at once (the plan allows {width} in parallel, this machine has {cores} cores, at most {AUTO_JOBS_CAP})");
            chosen
        }
        Some(number) => number,
        None => {
            if width > 1 {
                eprintln!("agengo: the plan allows up to {width} tasks in parallel; `--jobs auto` (or `--jobs {width}`) runs them together instead of one at a time");
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run_id_from;
    use std::path::Path;

    #[test]
    fn a_plan_file_names_its_run() {
        assert_eq!(
            run_id_from(Path::new(".agengo/plans/p1-admin.yaml")).as_deref(),
            Some("p1-admin")
        );
        assert_eq!(
            run_id_from(Path::new("/work/repo/.agengo/plans/fix_login.json")).as_deref(),
            Some("fix_login")
        );
        // Plans elsewhere, and names that are not valid run IDs, leave the
        // ID to agengo.
        assert_eq!(run_id_from(Path::new("plan.yaml")), None);
        assert_eq!(run_id_from(Path::new("plans/p1-admin.yaml")), None);
        assert_eq!(run_id_from(Path::new(".agengo/plans/old/p1.yaml")), None);
        assert_eq!(run_id_from(Path::new(".agengo/plans/plan v2.yaml")), None);
        assert_eq!(run_id_from(Path::new(".agengo/plans/.yaml")), None);
    }
}
