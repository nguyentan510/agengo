mod adapter;
mod agent;
mod agent_check;
mod commands;
mod config;
mod context;
mod contract;
mod control;
mod credentials;
mod detect;
mod doctor;
mod driver;
mod engine;
mod estimate;
mod failure;
mod frame;
mod guard;
mod handoff;
mod inbox;
mod init;
mod lane;
mod metrics;
mod offer;
mod plan;
mod platform;
mod preflight;
mod process;
mod quality;
mod report;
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
    /// Find where this repository is (idea, spec, plan, run) and do or print the next step, stopping at each approval.
    Go {
        /// A rough idea in your own words; only for the first step.
        idea: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        /// Print the step as JSON (the spec's own JSON while the spec is open), for a coding agent to read.
        #[arg(long)]
        json: bool,
    },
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
        /// First answer A ("try again") to every open request about a
        /// technical failure (agent crash, timeout, a reply that broke the
        /// contract), for example after the network or the login is back.
        #[arg(long, conflicts_with = "task")]
        retry_incidents: bool,
        /// Set or raise the run's cost limit in US dollars (see `agengo run --budget`).
        #[arg(long, value_parser = money, conflicts_with = "task")]
        budget: Option<f64>,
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
    /// Show what proves each acceptance criterion of a run.
    Report {
        run_id: String,
        #[arg(long)]
        json: bool,
    },
    /// List decisions and replies awaiting action.
    Inbox {
        run_id: String,
        #[arg(long)]
        json: bool,
        /// Show only the one request to answer first.
        #[arg(long)]
        next: bool,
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
        /// Answer as the agent that drives agengo, under `.agengo/frame.yaml`.
        #[arg(long, value_enum)]
        by: Option<By>,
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
    /// Store a coding agent's login token where agengo and your shell find it (Claude: `agengo auth claude`).
    Auth {
        #[command(subcommand)]
        action: AuthAction,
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
enum AuthAction {
    /// Read a token made by `claude setup-token` from the terminal or stdin, keep it in a private file (mode 600) and make your shell load it. On Claude Code Cloud it explains how to set AGENGO_CLAUDE_TOKEN instead.
    Claude,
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
    /// `single` drafts a plan of exactly one task, for small and medium work: one agent session builds it all and one independent review checks it. Default: `plan` (several tasks).
    #[arg(long, value_enum, requires = "spec")]
    lane: Option<lane::Lane>,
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

/// Who answers a request when it is not the person.
#[derive(ValueEnum, Clone, Copy, PartialEq)]
enum By {
    /// The agent that drives agengo for the person, within the frame the
    /// person signed in `.agengo/frame.yaml`.
    Conductor,
}

#[derive(ValueEnum, Clone, Copy, PartialEq)]
enum Choice {
    A,
    B,
    C,
    Approve,
    Reject,
}
impl Choice {
    fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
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
    /// Stop starting tasks once the cost agents reported reaches this many US
    /// dollars. Attempts already running finish first, so the total can end
    /// above it; attempts that report no cost are not counted.
    #[arg(long, value_parser = money)]
    budget: Option<f64>,
    /// Print a cost range from this repository's earlier runs and exit
    /// without starting a run.
    #[arg(long)]
    estimate: bool,
}

/// `--budget`: a positive amount of US dollars.
fn money(value: &str) -> std::result::Result<f64, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|amount| amount.is_finite() && *amount > 0.0)
        .ok_or_else(|| "expected a positive amount of US dollars, such as 5 or 12.50".to_owned())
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

fn execution(cli: Cli) -> Result<i32> {
    let cwd = &cli.repo;
    match cli.command {
        Command::Spec(args) => spec_command(cwd, args),
        Command::Go { idea, agent, json } => commands::go::go(cwd, idea, agent, json),
        Command::Plan(args) => commands::plan::plan(args, cwd),
        Command::Doctor { json, verbose } => Ok(if doctor::report(cwd, json, verbose)? {
            0
        } else {
            1
        }),
        Command::Setup { apply } => {
            setup::run_setup(cwd, apply)?;
            Ok(0)
        }
        Command::Auth {
            action: AuthAction::Claude,
        } => {
            credentials::auth_command()?;
            Ok(0)
        }
        Command::Agent { action } => agent_command(cwd, action),
        Command::Config { action } => config_command(cwd, action),
        Command::Init {
            no_agents_md,
            git_init,
            skip_checks,
            json,
            verbose,
        } => commands::init::init_command(cwd, !no_agents_md, git_init, skip_checks, json, verbose),
        Command::Roles { file } => roles_command(file.as_deref()),
        command => repository_command(cwd, command),
    }
}

fn spec_command(cwd: &std::path::Path, args: Spec) -> Result<i32> {
    spec::execute(
        cwd,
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
    )
}

fn agent_command(cwd: &std::path::Path, action: Option<AgentAction>) -> Result<i32> {
    let repo = Repo::open(cwd)?;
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
    Ok(0)
}

fn config_command(cwd: &std::path::Path, action: Option<ConfigAction>) -> Result<i32> {
    let repo = Repo::open(cwd)?;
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
    Ok(0)
}

fn roles_command(file: Option<&std::path::Path>) -> Result<i32> {
    let roles = contract::profile(file)?;
    let mut summary = json!({"schema_version":roles["schema_version"],"roles":{}});
    for (name, role) in roles["roles"]
        .as_object()
        .context("the roles profile has no roles table")?
    {
        summary["roles"][name] =
            json!({"purpose":role["purpose"],"file_access":role["file_access"]});
    }
    print!("{}", serde_yaml_ng::to_string(&summary)?);
    Ok(0)
}

/// The commands that need a repository: `run`, `metrics --all`, and every
/// command that names a run.
fn repository_command(cwd: &std::path::Path, command: Command) -> Result<i32> {
    let repo = Repo::open(cwd)?;
    handoff::migrate_legacy_refs(&repo)?;
    match command {
        Command::Run(args) => Ok(if commands::run::start(&repo, args)? {
            0
        } else {
            2
        }),
        Command::Metrics {
            run_id: None, json, ..
        } => {
            let store = Store::open(&repo.data)?;
            let transaction = store.0.unchecked_transaction()?;
            metrics::show_all(&store, json)?;
            transaction.commit()?;
            Ok(0)
        }
        command => run_command(&repo, command),
    }
}

/// A command that names a run: look at it, or change it.
fn run_command(repo: &Repo, command: Command) -> Result<i32> {
    let id = match &command {
        Command::Status { run_id, .. }
        | Command::Inbox { run_id, .. }
        | Command::Report { run_id, .. }
        | Command::Metrics {
            run_id: Some(run_id),
            ..
        }
        | Command::Resume { run_id, .. }
        | Command::Pause { run_id, .. }
        | Command::Resolve { run_id, .. }
        | Command::Respond { run_id, .. }
        | Command::Amend { run_id, .. }
        | Command::Clean { run_id } => run_id.clone(),
        _ => unreachable!(),
    };
    let id = id.as_str();
    identifier(id, "run id")?;
    let store = Store::open(&repo.data)?;
    match command {
        Command::Status {
            watch: true,
            interval,
            ..
        } => {
            drop(store);
            control::watch(repo, id, interval)?;
        }
        Command::Status { json, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            control::status(repo, &store, id, json)?;
            transaction.commit()?;
        }
        Command::Report { json, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            report::show(repo, &store, id, json)?;
            transaction.commit()?;
        }
        Command::Inbox { json, next, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            inbox::view(&store, &repo.data, id, json, next)?;
            transaction.commit()?;
        }
        Command::Metrics { json, .. } => {
            let transaction = store.0.unchecked_transaction()?;
            metrics::show(&store, id, json)?;
            transaction.commit()?;
        }
        Command::Resume {
            task: None,
            agent,
            retry_incidents,
            budget,
            ..
        } => return resume_command(repo, &store, id, agent.as_deref(), retry_incidents, budget),
        Command::Resume {
            task: Some(task), ..
        } => pause_command(&store, id, &task, false)?,
        Command::Pause { task, .. } => pause_command(&store, id, &task, true)?,
        Command::Resolve { task_id, note, .. } => {
            identifier(&task_id, "task id")?;
            let _lock = store::lock(&repo.data, id)?;
            let notice = store
                .atomic(|| control::resolve_command(&store, &store.run(id)?, &task_id, &note))?;
            show(&notice)?;
        }
        Command::Respond {
            code,
            choice,
            note,
            plan,
            by,
            ..
        } => respond_command(
            repo,
            &store,
            id,
            &code,
            choice,
            note.as_deref(),
            plan.as_deref(),
            by,
        )?,
        Command::Clean { .. } => {
            let _lock = store::lock(&repo.data, id)?;
            let delivered = store.run(id)?["state"] == "done";
            println!("[CLEANUP] {id}");
            println!("- {}", engine::cleanup(repo, id, delivered)?);
            if !delivered {
                println!("- The run is not delivered, so its agengo-work/{id}/* branches and candidate refs are kept; resume creates new worktrees as needed.");
            }
        }
        Command::Amend {
            plan_file, note, ..
        } => amend_command(repo, &store, id, &plan_file, &note)?,
        _ => unreachable!(),
    }
    Ok(0)
}

fn pause_command(store: &Store, id: &str, task: &str, paused: bool) -> Result<()> {
    identifier(task, "task id")?;
    let notice = store.atomic(|| control::pause(store, id, task, paused))?;
    show(&notice)
}

/// Continue a run, with `--agent` switching the agent it uses from here on.
fn resume_command(
    repo: &Repo,
    store: &Store,
    id: &str,
    agent: Option<&str>,
    retry_incidents: bool,
    budget: Option<f64>,
) -> Result<i32> {
    let _lock = store::lock(&repo.data, id)?;
    if let Some(usd) = budget {
        store.0.execute(
            "INSERT OR REPLACE INTO run_budget (run_id,usd) VALUES (?,?)",
            rusqlite::params![id, usd],
        )?;
        eprintln!(
            "agengo: run {id} has a cost limit of {}",
            usage::dollars(usd)
        );
    }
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
    } else if let Ok(driver::Selection::Chosen { name, .. }) = driver::selection(None, &repo.root) {
        if let Some(note) = driver::resume_note(id, stored.as_deref(), &name) {
            eprintln!("{note}");
        }
    }
    if retry_incidents {
        let answered = control::retry_incidents(
            store,
            id,
            "Retry after a technical failure (resume --retry-incidents).",
        )?;
        eprintln!(
            "agengo: answered A (try again) to {answered} request(s) about technical failures"
        );
    }
    Ok(if engine::Engine::new(repo, store, id)?.execute()? {
        0
    } else {
        2
    })
}

#[allow(clippy::too_many_arguments)]
fn respond_command(
    repo: &Repo,
    store: &Store,
    id: &str,
    code: &str,
    choice: Option<Choice>,
    note: Option<&str>,
    plan: Option<&std::path::Path>,
    by: Option<By>,
) -> Result<()> {
    let delegated = by.map(|_| frame::load(&repo.root)).transpose()?;
    let _lock = if choice == Some(Choice::B) {
        Some(store::lock(&repo.data, id)?)
    } else {
        None
    };
    let replacement = plan.map(contract::load_plan).transpose()?;
    let spec_body = match &replacement {
        Some(plan) => commands::run::checked_spec(plan, repo)?,
        None => None,
    };
    let notice = store.atomic(|| {
        let notice = control::respond(
            store,
            id,
            code,
            choice.map(Choice::name),
            note,
            replacement.as_ref(),
            delegated.as_ref(),
        )?;
        if let Some(plan) = &replacement {
            spec::keep_with_run(store, id, plan, spec_body.as_ref())?;
        }
        Ok(notice)
    })?;
    show(&notice)
}

fn amend_command(
    repo: &Repo,
    store: &Store,
    id: &str,
    plan_file: &std::path::Path,
    note: &str,
) -> Result<()> {
    let _lock = store::lock(&repo.data, id)?;
    text(&Value::String(note.to_owned()), "decision note")?;
    let replacement = contract::load_plan(plan_file)?;
    let spec_body = commands::run::checked_spec(&replacement, repo)?;
    let notice = store.atomic(|| {
        let notice = control::amend(store, &store.run(id)?, &replacement, note, None)?;
        spec::keep_with_run(store, id, &replacement, spec_body.as_ref())?;
        Ok(notice)
    })?;
    show(&notice)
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
                let text = format!("{error:#}");
                eprintln!("agengo: {text}");
                if disk_full(&text) {
                    eprintln!("agengo: the disk is full. Free some space (finished runs: `agengo clean ID`), then continue an unfinished run with `agengo resume ID`; nothing it had already recorded is lost.");
                }
                1
            }
        }
    };
    std::process::exit(code);
}

/// Whether an error says the disk has no room left, on Linux, macOS or
/// Windows, or in SQLite's own words.
fn disk_full(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "no space left on device",
        "database or disk is full",
        "not enough space on the disk",
        "there is not enough space",
    ]
    .iter()
    .any(|pattern| text.contains(pattern))
}

#[cfg(test)]
mod tests {
    use super::{closed_output, disk_full};

    #[test]
    fn a_full_disk_is_recognised() {
        assert!(disk_full("agengo: No space left on device (os error 28)"));
        assert!(disk_full("database or disk is full: Error code 13"));
        assert!(!disk_full("permission denied"));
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
