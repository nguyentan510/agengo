mod adapter;
mod agent;
mod agent_check;
mod config;
mod context;
mod contract;
mod control;
mod detect;
mod doctor;
mod driver;
mod engine;
mod failure;
mod handoff;
mod inbox;
mod init;
mod integrity;
mod metrics;
mod offer;
mod plan;
mod platform;
mod preflight;
mod process;
mod quality;
mod sandbox;
mod setup;
mod spec;
mod store;
mod usage;
mod verification;

use anyhow::{bail, Context, Result};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use contract::{array_or_empty, count, identifier, string_or_empty, text};
use process::{Repo, INTERRUPTED};
use rusqlite::params;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::atomic::Ordering};
use store::{show, Store};

#[derive(Parser)]
#[command(version, about = "Build, review and integrate a Git work plan")]
struct Cli {
    #[arg(short = 'C', long, global = true, default_value = ".")]
    repo: PathBuf,
    /// How far to confine agents: off (as before), auto (use the agent's OS
    /// sandbox where agengo can enable it; pass only a short list of
    /// environment variables) or strict (as auto, but refuse an agent whose
    /// sandbox agengo cannot enforce). Overrides `sandbox:` in the config file.
    #[arg(long, global = true, value_enum)]
    sandbox: Option<config::Sandbox>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Turn a rough idea into an approved spec by answering a few questions.
    Spec(Spec),
    /// Validate a plan or draft one from a goal or existing plan.
    Plan(Plan),
    /// Start a run from a YAML or JSON plan.
    Run(Run),
    /// Recover or continue a run.
    Resume {
        run_id: String,
        #[arg(long)]
        task: Option<String>,
        /// Continue with this agent instead of the one the run started with
        /// (claude, codex, agy or a custom adapter path).
        #[arg(long, conflicts_with = "task")]
        agent: Option<String>,
    },
    /// Show plan, tasks and evidence.
    Status {
        run_id: String,
        #[arg(long)]
        json: bool,
        /// Print the status and cost again until the run ends, waits for you, or stops.
        #[arg(long, conflicts_with = "json")]
        watch: bool,
        /// Seconds between two --watch reports.
        #[arg(long, value_name = "SECONDS", default_value = "10", value_parser = positive, requires = "watch")]
        interval: u64,
    },
    /// List decisions and replies awaiting action.
    Inbox {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// Summarize recorded attempt durations, repeated assignments and reliability.
    #[command(group(ArgGroup::new("target").required(true).args(["run_id", "all"])))]
    Metrics {
        run_id: Option<String>,
        /// Report every run in the state database with a combined row.
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Record a decision and reopen a blocked task.
    Resolve {
        run_id: String,
        task_id: String,
        #[arg(long)]
        note: String,
    },
    /// Answer a request by its Y- code.
    Respond {
        run_id: String,
        code: String,
        #[arg(long, value_enum, ignore_case = true)]
        choice: Option<Choice>,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        plan: Option<PathBuf>,
    },
    /// Pause a task before its next workflow step.
    Pause {
        run_id: String,
        #[arg(long)]
        task: String,
    },
    /// Approve a new revision of the plan.
    Amend {
        run_id: String,
        plan_file: PathBuf,
        #[arg(long)]
        note: String,
    },
    /// Remove a run's worktrees; for a delivered run also its temporary refs.
    Clean { run_id: String },
    /// Install the agengo skill so coding agents in this repository know when to call agengo.
    Init {
        /// Do not add the agengo section to AGENTS.md.
        #[arg(long)]
        no_agents_md: bool,
        /// If this folder is not a Git repository, run `git init` here first (without asking).
        #[arg(long)]
        git_init: bool,
        /// Do not stop for problems that can be worked around (old git, bare repository) and print no warnings. A missing git still stops init.
        #[arg(long)]
        skip_checks: bool,
        /// Print the result as one JSON object (never asks a question), for a coding agent to read.
        #[arg(long)]
        json: bool,
        /// List every file and step instead of a short status.
        #[arg(long)]
        verbose: bool,
    },
    /// Check that git, the repository and a coding agent are ready for a run.
    Doctor {
        /// Print the checks as JSON (level, code and text of each), for a coding agent to read.
        #[arg(long)]
        json: bool,
        /// List every check, including those that passed.
        #[arg(long)]
        verbose: bool,
    },
    /// Print what this Linux or WSL2 machine still needs (packages, agents on PATH, logins); with --apply, install the missing packages.
    Setup {
        /// Run the package installation (apt-get) instead of only printing it.
        #[arg(long)]
        apply: bool,
    },
    /// Show the coding agents installed and which one commands use, or choose one.
    Agent {
        #[command(subcommand)]
        action: Option<AgentAction>,
    },
    /// Show or change the repository's settings in `.agengo/config.yaml`.
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Validate a YAML role catalog and its prompt references.
    Roles {
        #[arg(long)]
        file: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Set KEY to VALUE: agent, think.model, think.effort (low|medium|high|max), build.model, build.effort, think.models.AGENT, build.models.AGENT.
    Set { key: String, value: String },
    /// Remove KEY, so the agent's own default applies again.
    Unset { key: String },
}

#[derive(Subcommand)]
enum AgentAction {
    /// Use NAME (claude, codex, agy or the path of a custom adapter) in this repository; `auto` uses the only agent installed again.
    Use { name: String },
    /// Ask the agent (NAME, or the one chosen) to write a file and run a command in a scratch repository, the way a run needs it, and say what it could not do.
    Check { name: Option<String> },
}

#[derive(Args)]
#[command(group(ArgGroup::new("source").required(true).args(["idea", "file"])))]
struct Spec {
    /// Start a new spec from an idea in your own words.
    #[arg(long)]
    idea: Option<String>,
    /// An existing spec to answer, approve or show.
    file: Option<PathBuf>,
    /// Where --idea writes the spec.
    /// Default: .agengo/spec.yaml.
    #[arg(short, long, requires = "idea", value_name = "PATH")]
    output: Option<PathBuf>,
    /// Replace an existing file at the --idea output path.
    #[arg(long, requires = "idea")]
    force: bool,
    /// Answer an open question: Q-n=KEY, Q-n=yes (take the recommendation) or Q-n="your own words".
    #[arg(long = "answer", value_name = "Q-n=VALUE", requires = "file")]
    answers: Vec<String>,
    /// Record a decision made after the interview, such as the answer to a question from agengo plan --spec, and revise the spec with it.
    #[arg(
        long = "decision",
        value_name = "TEXT",
        requires = "file",
        conflicts_with = "approve"
    )]
    decisions: Vec<String>,
    /// Accept the recommendation for every open question and finish the spec.
    #[arg(long, conflicts_with = "approve")]
    proceed: bool,
    /// Check that the spec is ready and lock it with its digest.
    #[arg(long, requires = "file", conflicts_with = "answers")]
    approve: bool,
    /// How many questions to allow: quick (3 per round, 2 rounds), standard (5, 3) or deep (8, 4). Kept in the spec.
    #[arg(long, value_enum, conflicts_with = "approve")]
    depth: Option<Depth>,
    /// Print the open questions and readiness as JSON.
    #[arg(long)]
    json: bool,
    #[arg(long)]
    agent: Option<String>,
    /// subscription: agents use their CLI login and never see API key variables.
    #[arg(long, value_enum, default_value = "subscription")]
    auth: AuthMode,
    #[arg(long, default_value = "900", value_parser = positive)]
    timeout: u64,
    #[arg(long)]
    roles: Option<PathBuf>,
}

#[derive(Args)]
#[command(group(ArgGroup::new("source").required(true).args(["file", "source_plan", "goal", "spec"])))]
struct Plan {
    #[arg(long)]
    file: Option<PathBuf>,
    /// Draft a plan from an approved spec; its acceptance criteria must cover every requirement of the chosen stories.
    #[arg(long, value_name = "SPEC")]
    spec: Option<PathBuf>,
    /// Stories to plan with --spec: priorities (P1,P2) or story IDs (US-1,US-3). Default: P1.
    #[arg(long, requires = "spec")]
    stories: Option<String>,
    /// Approve the spec first, but only if it is still the version whose approval code agengo spec printed.
    #[arg(long, value_name = "CODE", requires = "spec")]
    approve_spec: Option<String>,
    #[arg(long = "from")]
    source_plan: Option<PathBuf>,
    #[arg(long)]
    goal: Option<String>,
    #[arg(long)]
    context: Option<String>,
    #[arg(long)]
    agent: Option<String>,
    /// subscription: agents use their CLI login and never see API key variables.
    #[arg(long, value_enum, default_value = "subscription")]
    auth: AuthMode,
    #[arg(long, default_value = "900", value_parser = positive)]
    timeout: u64,
    #[arg(long)]
    brief: bool,
    #[arg(long, value_enum, default_value = "json")]
    format: Format,
    #[arg(long)]
    roles: Option<PathBuf>,
}

#[derive(ValueEnum, Clone, Copy)]
enum Depth {
    Quick,
    Standard,
    Deep,
}

#[derive(ValueEnum, Clone)]
enum Format {
    Json,
    Yaml,
}

#[derive(ValueEnum, Clone, Copy, PartialEq)]
enum Choice {
    A,
    B,
    Approve,
    Reject,
}
impl Choice {
    fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::Approve => "APPROVE",
            Self::Reject => "REJECT",
        }
    }
}

/// How agents authenticate.
#[derive(ValueEnum, Clone, Copy)]
enum AuthMode {
    /// Use the agent CLI's own login and hide API keys from it.
    Subscription,
    /// Pass API key variables through to the agent.
    Api,
}
impl From<AuthMode> for adapter::Auth {
    fn from(mode: AuthMode) -> Self {
        match mode {
            AuthMode::Subscription => Self::Subscription,
            AuthMode::Api => Self::Api,
        }
    }
}

#[derive(ValueEnum, Clone)]
enum Handoff {
    Worktree,
    Commit,
}

#[derive(Args)]
struct Run {
    plan_file: PathBuf,
    #[arg(long)]
    id: Option<String>,
    #[arg(long, default_value = "HEAD")]
    base: String,
    /// Tasks to run at once: a number, or `auto` (as many as the plan and this
    /// machine allow, at most 4). Default 1.
    #[arg(long, value_parser = jobs_value)]
    jobs: Option<u64>,
    #[arg(long, default_value = "3", value_parser = positive)]
    review_limit: u64,
    #[arg(long, default_value = "2", value_parser = positive)]
    gate_limit: u64,
    #[arg(long)]
    agent: Option<String>,
    /// subscription: agents use their CLI login and never see API key variables.
    #[arg(long, value_enum, default_value = "subscription")]
    auth: AuthMode,
    #[arg(long, value_enum)]
    builder_handoff: Option<Handoff>,
    #[arg(long, default_value = "900", value_parser = positive)]
    timeout: u64,
    #[arg(long)]
    await_approval: bool,
    #[arg(long)]
    roles: Option<PathBuf>,
}

/// `--jobs`: a positive number, or `auto`, which is 0 here and is resolved
/// from the plan and the machine when the run starts.
fn jobs_value(value: &str) -> std::result::Result<u64, String> {
    if value.eq_ignore_ascii_case("auto") {
        return Ok(0);
    }
    positive(value).map_err(|_| "expected a positive integer or `auto`".to_owned())
}

/// The most tasks `--jobs auto` starts at once: several agents at once use
/// the plan's rate limits several times as fast.
const AUTO_JOBS_CAP: u64 = 4;

fn positive(value: &str) -> std::result::Result<u64, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|value| (1..=i64::MAX as u64).contains(value))
        .ok_or("expected a positive integer".into())
}

/// Exit code 2 means a `--spec` draft holds questions for the user.
fn plan(args: Plan, cwd: &std::path::Path) -> Result<i32> {
    let plan = if let Some(file) = args.file {
        if args.context.is_some() {
            bail!("--context is only available with --goal, --from or --spec");
        }
        contract::load_plan(&file)?.to_value()
    } else {
        let repo = Repo::open(cwd)?;
        let profile = contract::profile(args.roles.as_deref())?;
        let agent = adapter::select(args.agent.as_deref(), &repo.root)?;
        adapter::check_sandbox(agent.as_deref(), &repo.root)?;
        let mut request = json!({"schema_version":1,"role":"plan","context":args.context,
            "principles":spec::principles_or_note(&repo.root)?});
        let mut spec_ref = None;
        let mut memory = None;
        if let Some(path) = &args.spec {
            let mut spec = spec::load(path)?;
            if let Some(code) = &args.approve_spec {
                spec::approve_shown(path, &mut spec, code)?;
            }
            if !spec::approved(&spec) {
                bail!(
                    "{} is not approved or changed after approval; run agengo spec {} --approve first",
                    path.display(),
                    path.display()
                );
            }
            let stories = spec::select_stories(&spec, args.stories.as_deref())?;
            request["goal"] = json!(format!(
                "Implement user stories {} of the approved spec in spec.",
                stories.join(", ")
            ));
            request["spec"] = spec::planning_view(&spec, &stories);
            let stored = spec::stored_path(path, &repo.root)?;
            let drafts = spec::Drafts::new(&repo, &stored, &stories);
            if let Some(previous) = drafts.previous(&spec)? {
                eprintln!("agengo: revising the previous draft with the decisions recorded since");
                request["previous_draft"] = previous;
            }
            memory = Some((drafts, spec["rounds"].clone()));
            spec_ref = Some(json!({"path":stored,
                "digest":spec["approved"]["digest"],"stories":stories}));
        } else if let Some(source) = &args.source_plan {
            let existing = json!(adapter::existing_source(source)?);
            request["existing_plan"] = json!(text(&existing, "existing plan")?);
        } else {
            let goal = json!(args.goal);
            request["goal"] = json!(text(&goal, "goal")?);
        }
        eprintln!(
            "agengo: drafting the plan · {} · timeout {}s",
            adapter::label(agent.as_deref(), args.auth.into()),
            args.timeout
        );
        let invocation = adapter::invoke_measured(
            agent.as_deref(),
            args.auth.into(),
            &request,
            &repo.root,
            args.timeout,
            &profile,
            &config::load(&repo.root)?,
        );
        if let Some(summary) = invocation.usage.as_ref().and_then(usage::describe_call) {
            eprintln!("agengo: plan drafting used {summary}");
        }
        let draft = invocation.reply?;
        contract::validate_version(&draft)?;
        if let Some(questions) = draft.get("questions") {
            if !questions.is_array() {
                bail!("questions must be a list");
            }
            for question in array_or_empty(questions) {
                text(question, "questions")?;
            }
        }
        let mut draft = draft;
        settle_acceptance(&mut draft, spec_ref.is_some());
        if let Some(reference) = spec_ref {
            draft["spec"] = reference;
        }
        // A draft that still asks is kept, so the next draft revises it
        // instead of starting over; a complete one ends the exchange.
        let complete = array_or_empty(&draft["questions"]).is_empty();
        let draft = if complete {
            contract::validate_plan(draft)?
        } else {
            draft
        };
        if let Some((drafts, round)) = memory {
            let kept = if complete {
                drafts.forget()
            } else {
                drafts.remember(&draft, &round)
            };
            if let Err(error) = kept {
                eprintln!("agengo: warning: cannot keep the draft for the next one: {error:#}");
            }
        }
        draft
    };
    if array_or_empty(&plan["questions"]).is_empty() && plan.get("spec").is_some() {
        let typed = plan::Plan::from_value(plan.clone())?;
        let repo = Repo::open(cwd)?;
        if let Some((_, warnings)) = spec::coverage(&typed, &repo.root)? {
            for warning in warnings {
                eprintln!("agengo: warning: {warning}");
            }
        }
    }
    let guidance = args
        .spec
        .as_deref()
        .filter(|_| !array_or_empty(&plan["questions"]).is_empty())
        .map(|path| {
            spec_questions(
                array_or_empty(&plan["questions"]),
                path,
                args.stories.as_deref(),
            )
        });
    if args.brief {
        let questions = array_or_empty(&plan["questions"]);
        let title = plan["goal"]
            .as_str()
            .or(args.goal.as_deref())
            .map(str::to_owned)
            .or_else(|| {
                args.source_plan
                    .as_ref()
                    .map(|source| source.display().to_string())
            })
            .unwrap_or_else(|| "Plan".into());
        let response = if args.spec.is_some() {
            "Record each answer in the spec with agengo spec --decision, show the user what it changed, then approve that version and draft the plan again with agengo plan --spec --approve-spec <code>."
        } else {
            "Answer the questions and draft the plan again with --context."
        };
        let (kind, detail) = if questions.is_empty() {
            (
                "approval",
                json!({"situation":format!("{} with scopes and acceptance checks{}.",count(array_or_empty(&plan["tasks"]).len(),"task"),
                    match notable_assumptions(&plan).len() {
                        0 => String::new(),
                        n => format!("; {} to confirm", count(n, "assumption")),
                    }),
                "recommendation":"Approve if the plan matches the goal and scope.",
                "reason":"agengo run executes the plan's tasks and check commands.",
                "response":"Approve by passing the YAML or JSON plan to agengo run, or edit the plan first.",
                "commands":plan::Plan::from_value(plan.clone()).map(|plan| plan.command_lines()).unwrap_or_default()}),
            )
        } else {
            (
                "information",
                json!({"situation":format!("Needs clarification: {}",questions.iter().map(string_or_empty).collect::<Vec<_>>().join(" ")),
                "response":response}),
            )
        };
        let message =
            json!({"kind":kind,"run_id":"PLAN","title":title,"detail":detail.to_string()});
        // This draft has no persisted request code.
        show(&message)?;
        for task in array_or_empty(&plan["tasks"])
            .iter()
            .filter(|_| questions.is_empty())
        {
            println!(
                "- {} · {}",
                string_or_empty(&task["id"]),
                task["title"]
                    .as_str()
                    .unwrap_or_else(|| string_or_empty(&task["goal"]))
            );
        }
        for assumption in notable_assumptions(&plan) {
            println!(
                "- Assumed [{}]: {} (if wrong: {})",
                string_or_empty(&assumption["impact"]),
                string_or_empty(&assumption["text"]),
                string_or_empty(&assumption["if_wrong"])
            );
        }
    } else {
        match args.format {
            Format::Yaml => {
                let mut document = plan;
                document["schema_version"] = json!(1);
                print!("{}", serde_yaml_ng::to_string(&document)?);
            }
            Format::Json => println!("{}", serde_json::to_string_pretty(&plan)?),
        }
    }
    if let Some(guidance) = guidance {
        eprint!("{guidance}");
        return Ok(2);
    }
    Ok(0)
}

/// What to do with the questions in a draft from a spec: the answers are
/// decisions about the product, so they go into the spec, which stays the
/// single record of what the user decided.
fn spec_questions(questions: &[Value], spec: &std::path::Path, stories: Option<&str>) -> String {
    let spec = spec.display();
    let mut text = format!(
        "agengo: the planner needs {} before this plan can run:
",
        count(questions.len(), "answer")
    );
    for (index, question) in questions.iter().enumerate() {
        text += &format!(
            "  {}. {}
",
            index + 1,
            string_or_empty(question)
        );
    }
    let stories = stories.map_or(String::new(), |stories| format!(" --stories {stories}"));
    text += &format!(
        "Next: record each answer in the spec; agengo shows what it changed and an approval code:
           agengo spec {spec} --decision \"<question and answer in one sentence>\"
         Once the user has reviewed those changes, approve that version and draft the plan again,
         which revises this draft instead of starting over:
           agengo plan --spec {spec}{stories} --approve-spec <code>
         An answer that changes nothing the user gets can instead go to this command with --context \"<answer>\".
"
    );
    text
}

/// The planner's high and medium assumptions, high first: the guesses the
/// person approving the plan should confirm.
fn notable_assumptions(plan: &Value) -> Vec<&Value> {
    ["high", "medium"]
        .iter()
        .flat_map(|impact| {
            array_or_empty(&plan["assumptions"])
                .iter()
                .filter(move |item| item["impact"] == *impact)
        })
        .collect()
}

/// The planner returns acceptance criteria as `{id, text, refs}`. Without a
/// spec, refs mean nothing, so criteria with the default ID go back to plain
/// text; with one, empty refs are dropped and the coverage gate reports them.
fn settle_acceptance(draft: &mut Value, with_spec: bool) {
    let Some(tasks) = draft["tasks"].as_array_mut() else {
        return;
    };
    for task in tasks {
        let Some(criteria) = task["acceptance"].as_array_mut() else {
            continue;
        };
        for (index, criterion) in criteria.iter_mut().enumerate() {
            let Some(fields) = criterion.as_object_mut() else {
                continue;
            };
            let empty = fields
                .get("refs")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty);
            if !with_spec || empty {
                fields.remove("refs");
            }
            if !with_spec
                && fields.len() == 2
                && fields.get("id").and_then(Value::as_str) == Some(&format!("AC-{}", index + 1))
            {
                *criterion = fields.get("text").cloned().unwrap_or(Value::Null);
            }
        }
    }
}

/// Checks a plan's spec coverage and prints the warnings; returns the spec to
/// keep with the run.
fn checked_spec(plan: &plan::Plan, repo: &Repo) -> Result<Option<Value>> {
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
fn run_id_from(plan_file: &std::path::Path) -> Option<String> {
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

fn start(repo: &Repo, args: Run) -> Result<bool> {
    let plan = contract::load_plan(&args.plan_file)?;
    let spec_body = checked_spec(&plan, repo)?;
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
        .or_else(|| run_id_from(&args.plan_file))
        .unwrap_or_else(|| engine::id()[..12].to_owned());
    identifier(&id, "run id")?;
    let _lock = store::lock(&repo.data, &id)?;
    let store = Store::open(&repo.data)?;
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
    if repo.current(&engine::reference(&id))?.is_some() {
        if named {
            bail!(
                "integration branch already exists: agengo/{id} (the run is named after the plan file); pass --id for another name"
            );
        }
        bail!("integration branch already exists: agengo/{id}");
    }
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
    if !preflight.errors.is_empty() {
        bail!(
            "the plan cannot run here:\n- {}",
            preflight.errors.join("\n- ")
        );
    }
    // SQLite integers are signed 64-bit.
    let width = u64::try_from(plan.parallel_width()).unwrap_or(1);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    let requested = match args.jobs {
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
    };
    let jobs = i64::try_from(requested).context("--jobs is too large")?;
    let timeout = i64::try_from(args.timeout).context("--timeout is too large")?;
    let review_limit = i64::try_from(args.review_limit).context("--review-limit is too large")?;
    let gate_limit = i64::try_from(args.gate_limit).context("--gate-limit is too large")?;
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

fn execution(cli: Cli) -> Result<i32> {
    if let Command::Spec(args) = cli.command {
        return spec::execute(
            &cli.repo,
            spec::Command {
                idea: args.idea,
                path: args.file,
                output: args.output,
                force: args.force,
                answers: args.answers,
                decisions: args.decisions,
                proceed: args.proceed,
                approve: args.approve,
                depth: args.depth.map(|depth| {
                    match depth {
                        Depth::Quick => "quick",
                        Depth::Standard => "standard",
                        Depth::Deep => "deep",
                    }
                    .to_owned()
                }),
                json: args.json,
                agent: args.agent,
                auth: args.auth.into(),
                timeout: args.timeout,
                roles: args.roles,
            },
        );
    }
    if let Command::Plan(args) = cli.command {
        return plan(args, &cli.repo);
    }
    if let Command::Doctor { json, verbose } = cli.command {
        return Ok(if doctor::report(&cli.repo, json, verbose)? {
            0
        } else {
            1
        });
    }
    if let Command::Setup { apply } = cli.command {
        setup::run_setup(&cli.repo, apply)?;
        return Ok(0);
    }
    if let Command::Agent { action } = cli.command {
        let repo = Repo::open(&cli.repo)?;
        match action {
            None => driver::show(&repo.root)?,
            Some(AgentAction::Check { name }) => {
                let passed = agent_check::run_check(&repo.root, &repo.data, name.as_deref())?;
                return Ok(i32::from(!passed));
            }
            Some(AgentAction::Use { name }) => {
                driver::use_agent(&repo.root, &name)?;
                if name != "auto" && repo.data.join("state.sqlite3").exists() {
                    let store = store::Store::open(&repo.data)?;
                    let runs: Vec<(String, Option<String>)> = store
                        .rows("SELECT id, agent FROM runs WHERE state <> 'done'", &[])?
                        .iter()
                        .filter_map(|run| {
                            Some((
                                run["id"].as_str()?.to_owned(),
                                run["agent"].as_str().map(str::to_owned),
                            ))
                        })
                        .collect();
                    if let Some(note) = driver::pinned_runs_note(&runs, &name) {
                        eprintln!("{note}");
                    }
                }
            }
        }
        return Ok(0);
    }
    if let Command::Config { action } = cli.command {
        let repo = Repo::open(&cli.repo)?;
        match action {
            None => {
                for line in config::describe(&repo.root)? {
                    println!("{line}");
                }
            }
            Some(ConfigAction::Set { key, value }) => {
                config::set(&repo.root, &key, Some(&value))?;
                println!("agengo: {key} = {value} ({})", config::PATH);
            }
            Some(ConfigAction::Unset { key }) => {
                config::set(&repo.root, &key, None)?;
                println!("agengo: {key} removed from {}", config::PATH);
            }
        }
        return Ok(0);
    }
    if let Command::Init {
        no_agents_md,
        git_init,
        skip_checks,
        json,
        verbose,
    } = cli.command
    {
        return init_command(
            &cli.repo,
            !no_agents_md,
            git_init,
            skip_checks,
            json,
            verbose,
        );
    }
    if let Command::Roles { file } = cli.command {
        let roles = contract::profile(file.as_deref())?;
        let mut summary = json!({"schema_version":roles["schema_version"],"roles":{}});
        for (name, role) in roles["roles"]
            .as_object()
            .context("the roles profile has no roles table")?
        {
            summary["roles"][name] =
                json!({"purpose":role["purpose"],"file_access":role["file_access"]});
        }
        print!("{}", serde_yaml_ng::to_string(&summary)?);
        return Ok(0);
    }
    let repo = Repo::open(&cli.repo)?;
    handoff::migrate_legacy_refs(&repo)?;
    if let Command::Run(args) = cli.command {
        return Ok(if start(&repo, args)? { 0 } else { 2 });
    }
    if let Command::Metrics {
        run_id: None, json, ..
    } = cli.command
    {
        let store = Store::open(&repo.data)?;
        let transaction = store.0.unchecked_transaction()?;
        metrics::show_all(&store, json)?;
        transaction.commit()?;
        return Ok(0);
    }
    let id = match &cli.command {
        Command::Status { run_id, .. }
        | Command::Inbox { run_id, .. }
        | Command::Metrics {
            run_id: Some(run_id),
            ..
        }
        | Command::Resume { run_id, .. }
        | Command::Pause { run_id, .. }
        | Command::Resolve { run_id, .. }
        | Command::Respond { run_id, .. }
        | Command::Amend { run_id, .. }
        | Command::Clean { run_id } => run_id,
        _ => unreachable!(),
    };
    identifier(id, "run id")?;
    let store = Store::open(&repo.data)?;
    match cli.command {
        Command::Status {
            watch: true,
            interval,
            ..
        } => {
            drop(store);
            control::watch(&repo, id, interval)?;
        }
        Command::Status { json, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            control::status(&repo, &store, id, json)?;
            transaction.commit()?;
        }
        Command::Inbox { json, .. } | Command::Metrics { json, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            if matches!(cli.command, Command::Inbox { .. }) {
                inbox::view(&store, &repo.data, id, json)?;
            } else {
                metrics::show(&store, id, json)?;
            }
            transaction.commit()?;
        }
        Command::Resume {
            task: None,
            ref agent,
            ..
        } => {
            let _lock = store::lock(&repo.data, id)?;
            let stored = store.run(id)?["agent"].as_str().map(str::to_owned);
            if let Some(flag) = agent {
                let chosen = adapter::select(Some(flag), &repo.root)?;
                store.0.execute(
                    "UPDATE runs SET agent=? WHERE id=?",
                    rusqlite::params![chosen, id],
                )?;
                eprintln!(
                    "agengo: run {id} continues with {}",
                    adapter::label(chosen.as_deref(), adapter::Auth::Subscription)
                        .trim_start_matches("agent ")
                );
            } else if let Err(error) = adapter::executable(stored.as_deref()) {
                bail!("{error:#}\nThis run started with an agent that is not available now; continue with another one: agengo resume {id} --agent NAME (see `agengo agent`)");
            } else if let Ok(driver::Selection::Chosen { name, .. }) =
                driver::selection(None, &repo.root)
            {
                if let Some(note) = driver::resume_note(id, stored.as_deref(), &name) {
                    eprintln!("{note}");
                }
            }
            return Ok(if engine::Engine::new(&repo, &store, id)?.execute()? {
                0
            } else {
                2
            });
        }
        Command::Resume {
            task: Some(ref task),
            ..
        }
        | Command::Pause { ref task, .. } => {
            identifier(task, "task id")?;
            let paused = matches!(cli.command, Command::Pause { .. });
            let notice = store.atomic(|| control::pause(&store, id, task, paused))?;
            show(&notice)?;
        }
        Command::Resolve {
            ref task_id,
            ref note,
            ..
        } => {
            identifier(task_id, "task id")?;
            let _lock = store::lock(&repo.data, id)?;
            let notice = store
                .atomic(|| control::resolve_command(&store, &store.run(id)?, task_id, note))?;
            show(&notice)?;
        }
        Command::Respond {
            ref code,
            choice,
            ref note,
            ref plan,
            ..
        } => {
            let _lock = if choice == Some(Choice::B) {
                Some(store::lock(&repo.data, id)?)
            } else {
                None
            };
            let replacement = plan.as_deref().map(contract::load_plan).transpose()?;
            let spec_body = match &replacement {
                Some(plan) => checked_spec(plan, &repo)?,
                None => None,
            };
            let notice = store.atomic(|| {
                let notice = control::respond(
                    &store,
                    id,
                    code,
                    choice.map(Choice::name),
                    note.as_deref(),
                    replacement.as_ref(),
                )?;
                if let Some(plan) = &replacement {
                    spec::keep_with_run(&store, id, plan, spec_body.as_ref())?;
                }
                Ok(notice)
            })?;
            show(&notice)?;
        }
        Command::Clean { .. } => {
            let _lock = store::lock(&repo.data, id)?;
            let delivered = store.run(id)?["state"] == "done";
            println!("[CLEANUP] {id}");
            println!("- {}", engine::cleanup(&repo, id, delivered)?);
            if !delivered {
                println!("- The run is not delivered, so its agengo-work/{id}/* branches and candidate refs are kept; resume creates new worktrees as needed.");
            }
        }
        Command::Amend {
            ref plan_file,
            ref note,
            ..
        } => {
            let _lock = store::lock(&repo.data, id)?;
            text(&Value::String(note.clone()), "decision note")?;
            let replacement = contract::load_plan(plan_file)?;
            let spec_body = checked_spec(&replacement, &repo)?;
            let notice = store.atomic(|| {
                let notice = control::amend(&store, &store.run(id)?, &replacement, note, None)?;
                spec::keep_with_run(&store, id, &replacement, spec_body.as_ref())?;
                Ok(notice)
            })?;
            show(&notice)?;
        }
        _ => unreachable!(),
    }
    Ok(0)
}

/// Whether a panic came from printing to a closed stdout or stderr, as when
/// output is piped into `head`.
fn closed_output(message: &str) -> bool {
    message.starts_with("failed printing to stdout")
        || message.starts_with("failed printing to stderr")
}

/// Exit quietly when the reader of agengo's output went away, instead of
/// printing a panic. 141 is the status shells report for a closed pipe. Any
/// open transaction rolls back, and an interrupted run continues with resume.
fn quiet_closed_output() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if closed_output(message) {
            std::process::exit(141);
        }
        default(info);
    }));
}

fn main() {
    quiet_closed_output();
    let cli = Cli::parse();
    if let Some(mode) = cli.sandbox {
        config::override_sandbox(mode);
    }
    let result = ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::Relaxed))
        .map_err(anyhow::Error::from)
        .and_then(|()| execution(cli));
    let code = if INTERRUPTED.load(Ordering::Relaxed) {
        eprintln!("Run interrupted. Use status or resume with the same run ID.");
        130
    } else {
        match result {
            Ok(code) => code,
            Err(error) => {
                eprintln!("agengo: {error:#}");
                1
            }
        }
    };
    std::process::exit(code);
}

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

/// `agengo init`: check what init needs, then write the files and say what
/// is still missing before a run. With `json` it prints one JSON object and
/// never asks a question.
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

fn init_command(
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

#[cfg(test)]
mod tests {
    use super::{closed_output, run_id_from};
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

    #[test]
    fn only_printing_to_a_closed_stream_exits_quietly() {
        assert!(closed_output(
            "failed printing to stdout: Broken pipe (os error 32)"
        ));
        assert!(closed_output(
            "failed printing to stderr: The pipe is being closed. (os error 232)"
        ));
        assert!(!closed_output("index out of bounds"));
    }
}
