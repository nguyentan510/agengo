mod complete;
mod dispatch;
mod integrate;

use crate::failure::DependencyMissing;
use crate::process::CANCEL_ASSIGNMENTS;
use crate::{
    adapter::Action,
    agent::{Assignment, Blocker, BlockerKind, Choice, Handoff, Role},
    context,
    contract::{overlaps, string_or_empty},
    guard::Baseline,
    handoff, inbox,
    plan::{Argv, Plan, Task},
    process::{run, Repo, INTERRUPTED},
    store::{code, parse, request_kind, show, Settings, Store, HANDOFFS},
};
use anyhow::{bail, Context, Result};
use dispatch::run_assignment;
use rusqlite::params;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{atomic::Ordering, mpsc, OnceLock},
    thread,
    time::Instant,
};
use uuid::Uuid;

struct CancelAssignments;

/// What an attempt's thread sends back: its key, how long it took, usage and
/// the reply.
type Finished = (
    String,
    std::time::Duration,
    Option<Value>,
    Result<AssignmentOutput>,
);

struct AssignmentOutput {
    response: Value,
    setup_artifacts: BTreeSet<String>,
    /// Verifier report on the review's blocking findings, when one ran.
    verification: Option<Value>,
    /// Milliseconds spent creating the attempt's worktree and running `setup`
    /// in it, kept in the attempt's result so that slow preparation shows.
    prepare: Value,
}

impl Drop for CancelAssignments {
    fn drop(&mut self) {
        CANCEL_ASSIGNMENTS.store(true, Ordering::Relaxed);
    }
}

pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
pub fn reference(id: &str) -> String {
    format!("refs/heads/agengo/{id}")
}

pub fn rows(store: &Store, id: &str) -> Result<BTreeMap<String, Value>> {
    Ok(store
        .rows("SELECT * FROM tasks WHERE run_id=?", &[&id])?
        .into_iter()
        .map(|value| (string_or_empty(&value["id"]).to_owned(), value))
        .collect())
}
/// Remove a run's worktrees. With `refs`, also delete its temporary build
/// branches and pinned candidate refs; only safe once the run is delivered,
/// because unfinished tasks still point at those commits.
pub fn cleanup(repo: &Repo, id: &str, refs: bool) -> Result<String> {
    let mut worktrees = 0;
    for root in repo.run_worktree_roots(id) {
        worktrees += repo.remove_worktrees_under(&root)?;
    }
    let deleted = if refs {
        repo.delete_refs(&[
            &format!("refs/heads/agengo-work/{id}/"),
            &format!("{}/{id}/", handoff::BUILD_REFS),
        ])?
        .len()
    } else {
        0
    };
    Ok(format!(
        "Removed {worktrees} worktree(s) and {deleted} temporary ref(s) of run {id}."
    ))
}

pub fn holds(store: &Store, id: &str) -> Result<BTreeSet<String>> {
    Ok(store
        .rows("SELECT task_id FROM task_holds WHERE run_id=?", &[&id])?
        .iter()
        .map(|value| string_or_empty(&value["task_id"]).to_owned())
        .collect())
}
/// Whether `task` can be started now: it is in `state`, not held, its
/// dependencies are integrated, and no running attempt owns paths that
/// overlap with its own.
fn can_start(
    task: &Task,
    state: &str,
    current: &BTreeMap<String, Value>,
    held: &BTreeSet<String>,
    active: &BTreeMap<String, Assignment>,
) -> bool {
    current[task.id.as_str()]["state"] == state
        && !held.contains(task.id.as_str())
        && task
            .depends
            .iter()
            .all(|dep| current[dep.as_str()]["state"] == "integrated")
        && !active
            .values()
            .any(|job| overlaps(&task.owns, &job.task.owns))
}

pub fn progress(plan: &Plan, rows: &BTreeMap<String, Value>, held: &BTreeSet<String>) -> String {
    let integrated = rows
        .values()
        .filter(|row| row["state"] == "integrated")
        .count();
    let mut result = format!("Integrated {integrated}/{} tasks.", rows.len());
    let mut active = Vec::new();
    let mut blocked = Vec::new();
    let mut waiting = Vec::new();
    let mut ready = Vec::new();
    for task in &plan.tasks {
        let key = task.id.as_str();
        if held.contains(key) {
            continue;
        }
        match string_or_empty(&rows[key]["state"]) {
            "building" | "verifying" | "ready_review" | "reviewing" | "passed" => active.push(key),
            "blocked" => blocked.push(key),
            "pending"
                if task
                    .depends
                    .iter()
                    .any(|dep| rows[dep.as_str()]["state"] != "integrated") =>
            {
                waiting.push(key)
            }
            "pending" => ready.push(key),
            _ => {}
        }
    }
    for (label, ids) in [
        ("Active", active),
        ("Blocked", blocked),
        ("Waiting on dependencies", waiting),
        ("Ready", ready),
        ("Paused", held.iter().map(String::as_str).collect()),
    ] {
        if !ids.is_empty() {
            let more = ids.len().saturating_sub(PROGRESS_LISTED);
            let shown = ids[..ids.len() - more].join(", ");
            let tail = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            result.push_str(&format!(" {label}: {shown}{tail}."));
        }
    }
    result
}

/// Task ids named per group in a progress line; the rest are counted. A plan
/// with hundreds of tasks would otherwise print every id at every milestone.
const PROGRESS_LISTED: usize = 8;

/// Decision offered when an assignment fails for a technical reason such as
/// an agent crash, a timeout, or a reply that breaks the contract.
fn incident_blocker(role: Role) -> Blocker {
    Blocker::decision(format!("Retry the {} attempt; add guidance with --note if needed.", role.as_str()))
        .incident()
        .alternative("Approve a revised plan if the problem comes from the scope, the checks or the environment.")
        .reason("The previous attempt failed for a technical reason (agent error, timeout or a reply that breaks the contract). See status --json for details.")
}

/// Whether a check that passed used at least 80% of its time limit.
fn nearly_out_of_time(elapsed: std::time::Duration, timeout: u64) -> bool {
    elapsed.as_secs_f64() * 5.0 >= timeout as f64 * 4.0
}

pub fn action_blocker(error: &anyhow::Error) -> Option<Blocker> {
    error
        .downcast_ref::<Action>()
        .map(|action| Blocker::action(&action.recommendation, &action.reason))
}

pub struct Engine<'a> {
    pub repo: &'a Repo,
    pub store: &'a Store,
    pub run: Value,
    pub settings: Settings,
    pub plan: Plan,
    pub profile: Value,
    pub id: &'a str,
    mode: Handoff,
    reference: String,
    /// Hooks, configuration and refs recorded when `execute` starts.
    guard: OnceLock<Baseline>,
}

impl<'a> Engine<'a> {
    pub fn new(repo: &'a Repo, store: &'a Store, id: &'a str) -> Result<Self> {
        let run = store.run(id)?;
        let plan = store.plan(&run)?;
        let saved = store.one("SELECT body FROM run_role_profiles WHERE run_id=?", &[&id])?;
        let mut profile = match saved {
            Some(row) => parse(&row["body"])?,
            None => crate::contract::profile(None)?,
        };
        // Runs started before the verifier existed saved profiles without it.
        if profile["roles"]["verify"].is_null() {
            profile["roles"]["verify"] = crate::contract::profile(None)?["roles"]["verify"].take();
        }
        let mut settings = Settings::from_row(&run)?;
        settings.config = crate::config::load(&repo.root)?;
        Ok(Self {
            repo,
            store,
            settings,
            run,
            plan,
            profile,
            id,
            mode: if store.handoff_mode(id)? == "commit" {
                Handoff::Commit
            } else {
                Handoff::Worktree
            },
            reference: reference(id),
            guard: OnceLock::new(),
        })
    }

    /// Remove a worktree that agengo no longer needs. Failure only warns,
    /// because the run's result does not depend on it.
    pub fn discard(&self, path: &Path) {
        if let Err(error) = self.repo.remove_worktree(path) {
            eprintln!(
                "agengo: could not remove worktree {}: {error:#}",
                path.display()
            );
        }
    }

    pub fn tip(&self) -> Result<String> {
        Ok(string_or_empty(&self.store.run(self.id)?["tip"]).into())
    }
    pub fn workspace(&self, phase: &str, key: &str) -> PathBuf {
        self.repo.worktrees.join(self.id).join(phase).join(key)
    }
    pub fn timeout(&self) -> u64 {
        self.settings.timeout
    }
    /// Stop for a person if agents changed Git hooks or configuration.
    fn guard(&self) -> Result<()> {
        match self.guard.get() {
            Some(baseline) => baseline.check(self.repo),
            None => Ok(()),
        }
    }
    fn notice(
        &self,
        task: Option<&Task>,
        kind: &str,
        detail: Value,
        checkpoint: Option<Value>,
    ) -> Result<Value> {
        self.store.notice(
            self.id,
            task.map(|task| task.id.as_str()),
            kind,
            task.map_or(self.plan.goal.as_str(), Task::title),
            detail,
            checkpoint,
        )
    }
    fn action(&self, task: Option<&str>, phase: &str) -> Result<Option<Value>> {
        let possible = self.store.pending(self.id, task)?;
        if let Some(row) = possible {
            if row["kind"] == "action"
                && row["state"] == "received"
                && parse(&row["checkpoint"])?["phase"] == phase
            {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }
    fn acknowledge(&self, request: &Value, task: Option<&Task>, outcome: &str) -> Result<Value> {
        self.store
            .transition(request, "resolved", None, Some(outcome))?;
        self.notice(
            task,
            "control",
            json!({"situation":format!("{} · {outcome}",code(request).unwrap_or_default())}),
            None,
        )
    }

    fn request(
        &self,
        task: Option<&Task>,
        phase: &str,
        head: &Value,
        message: &str,
        blocker: Option<&Blocker>,
    ) -> Result<Value> {
        let mut detail = json!({"situation":message});
        fn filled(value: &Option<String>) -> Option<&str> {
            value.as_deref().filter(|value| !value.trim().is_empty())
        }
        let recommendation = blocker.and_then(|blocker| filled(&blocker.recommendation));
        let reason = blocker.and_then(|blocker| filled(&blocker.reason));
        let kind = match blocker.map(|blocker| blocker.kind) {
            Some(BlockerKind::Action) => {
                detail["recommendation"] =
                    json!(recommendation.unwrap_or("Resolve the condition that blocks the run."));
                detail["reason"] = json!(
                    reason.unwrap_or("The task needs this condition before it can run again.")
                );
                detail["response"] =
                    json!("Confirm when it is done and briefly note what changed.");
                "action"
            }
            Some(BlockerKind::Decision) => {
                let choice = match blocker.and_then(|blocker| blocker.recommended_choice) {
                    Some(Choice::B) => "B",
                    _ => "A",
                };
                let alternative = blocker.and_then(|blocker| filled(&blocker.alternative));
                let a = if choice == "A" {
                    recommendation
                } else {
                    alternative
                }
                .unwrap_or("Retry with your guidance under the current plan.");
                let b = if choice == "B" {
                    recommendation
                } else {
                    alternative
                }
                .unwrap_or("Approve a revised plan.");
                detail["recommendation"] =
                    json!(format!("{choice} · {}", if choice == "A" { a } else { b }));
                detail["recommended_choice"] = json!(choice);
                detail["reason"] = json!(reason.unwrap_or(if choice == "A" {
                    "Keeps the approved commitments and gives the agent guidance."
                } else {
                    "Changing commitments must be recorded in the plan."
                }));
                detail["options"] = json!([{"id":"A","label":a},{"id":"B","label":b}]);
                if blocker.is_some_and(|blocker| blocker.incident) {
                    detail["incident"] = json!(true);
                }
                detail["response"] = json!("Choose A with guidance, or B with a new plan.");
                let criteria = blocker.map_or(&[][..], |blocker| blocker.criteria.as_slice());
                if !criteria.is_empty() {
                    let list = criteria.join(", ");
                    if let Some(options) = detail["options"].as_array_mut() {
                        options.push(json!({"id":"C","label":format!(
                            "Accept {list} as not met and review again (a waiver; say why in the note)")}));
                    }
                    detail["criteria"] = json!(criteria);
                    detail["response"] = json!(
                        "Choose A with guidance, B with a new plan, or C to accept the listed criteria as not met."
                    );
                }
                "decision"
            }
            _ => {
                detail["response"] = json!(recommendation.unwrap_or(
                    "Provide the information or constraint the task needs to continue."
                ));
                "information"
            }
        };
        let task_id = task.map(|task| task.id.as_str());
        detail["impact"] = json!(if let Some(id) = task_id {
            self.impact(id)?
        } else {
            "Integrated tasks are kept. The run is waiting for final checks.".into()
        });
        let checkpoint = json!({"phase":phase,"head":head});
        if let Some(previous) = self.store.pending(self.id, task_id)? {
            if kind == "action"
                && previous["kind"] == "action"
                && parse(&previous["checkpoint"])? == checkpoint
                && parse(&previous["detail"])?["situation"] == message
            {
                self.store.transition(
                    &previous,
                    "open",
                    None,
                    Some("The condition is still not met."),
                )?;
                self.store.0.execute(
                    "UPDATE notices SET detail=? WHERE id=?",
                    params![detail.to_string(), previous["id"].as_i64()],
                )?;
                return self
                    .store
                    .pending(self.id, task_id)?
                    .context("missing reopened request");
            }
            self.store.transition(
                &previous,
                "superseded",
                None,
                Some("The run raised a newer request."),
            )?;
        }
        self.notice(task, kind, detail, Some(checkpoint))
    }

    fn notify(&self, notice: &Value) -> Result<()> {
        if request_kind(notice) {
            inbox::publish(self.store, self.id, &self.plan, false)
        } else {
            show(notice)
        }
    }

    fn impact(&self, task: &str) -> Result<String> {
        let tasks = rows(self.store, self.id)?;
        let waits = inbox::waiting_dependents(&self.plan, &tasks, task);
        let consequence = if waits.is_empty() {
            String::new()
        } else {
            format!(". Waiting dependents: {}", waits.join(", "))
        };
        Ok(format!(
            "{task} is on hold{consequence}. Independent tasks continue."
        ))
    }

    fn reconcile(&self) -> Result<()> {
        let current = self.repo.current(&self.reference)?;
        if let Some(intent) = self
            .store
            .one("SELECT * FROM integrations WHERE run_id=?", &[&self.id])?
        {
            let previous = string_or_empty(&intent["previous"]);
            let candidate = string_or_empty(&intent["candidate"]);
            let task = string_or_empty(&intent["task_id"]);
            if current.as_deref() == Some(previous) && previous != candidate {
                if self.repo.checked_out(&self.reference)? {
                    bail!(
                        "switch away from {} before resuming the run",
                        self.reference
                    );
                }
                self.repo
                    .set_ref(&self.reference, candidate, Some(previous))?;
            } else if current.as_deref() != Some(candidate) {
                bail!(
                    "{} changed outside agengo during integration",
                    self.reference
                );
            }
            let applied = self.store.atomic(|| {
                self.store.0.execute(
                    "UPDATE runs SET tip=? WHERE id=?",
                    params![candidate, self.id],
                )?;
                self.store.0.execute(
                    "UPDATE tasks SET state='integrated',message=NULL WHERE run_id=? AND id=?",
                    params![self.id, task],
                )?;
                self.store.0.execute(
                    "INSERT OR REPLACE INTO integrated_tasks VALUES (?,?,?)",
                    params![self.id, task, candidate],
                )?;
                self.store
                    .0
                    .execute("DELETE FROM integrations WHERE run_id=?", params![self.id])?;
                self.action(Some(task), "integration")?
                    .map(|action| {
                        self.acknowledge(
                            &action,
                            Some(self.plan.task(task)?),
                            &format!("Unblocked {task}. Integration checks passed."),
                        )
                    })
                    .transpose()
            })?;
            if let Some(applied) = applied {
                show(&applied)?;
            }
            return Ok(());
        }
        let base = string_or_empty(&self.run["base"]);
        let current = if self.store.run(self.id)?["ref_initialized"] == 0 {
            if current.is_none() {
                self.repo.set_ref(&self.reference, base, None)?;
            }
            let current = current.unwrap_or_else(|| base.into());
            if current == base {
                self.store.0.execute(
                    "UPDATE runs SET ref_initialized=1 WHERE id=?",
                    params![self.id],
                )?;
            }
            Some(current)
        } else {
            current
        };
        if current.as_deref() != Some(self.tip()?.as_str()) {
            bail!(
                "{} differs from the recorded integration commit {tip}; restore it with `git update-ref {} {tip}` before resuming",
                self.reference,
                self.reference,
                tip = self.tip()?
            );
        }
        Ok(())
    }

    pub fn attempt(
        &self,
        attempt: &str,
        task: Option<&str>,
        role: &str,
        request: &Value,
    ) -> Result<()> {
        self.store.0.execute(
            "INSERT INTO attempts VALUES (?,?,?,?,'active',?,NULL)",
            params![attempt, self.id, task, role, request.to_string()],
        )?;
        Ok(())
    }
    pub fn result(&self, attempt: &str, state: &str, report: &Value) -> Result<()> {
        self.store.0.execute(
            "UPDATE attempts SET state=?,result=? WHERE id=?",
            params![state, report.to_string(), attempt],
        )?;
        Ok(())
    }

    /// A check that finished but used most of the time limit will time out on
    /// a slower machine or a busier day; say so while it still passes.
    fn warn_slow(
        &self,
        task: Option<&str>,
        command: &Argv,
        elapsed: std::time::Duration,
    ) -> Result<()> {
        let title = task
            .and_then(|id| self.plan.tasks.iter().find(|item| item.id == id))
            .map_or(self.plan.goal.as_str(), Task::title);
        let notice = self.store.notice(
            self.id,
            task,
            "event",
            title,
            json!({"situation":format!(
                "The check {} took {} seconds of the {} second limit and may time out next time. Raise --timeout, or shorten it and move slow cases to integration_verify.",
                json!(command),
                elapsed.as_secs(),
                self.timeout()
            )}),
            None,
        )?;
        self.notify(&notice)
    }

    pub fn checks<'b>(
        &self,
        commands: impl IntoIterator<Item = &'b Argv>,
        path: &Path,
        role: &str,
        task: Option<&str>,
    ) -> Result<()> {
        self.run_checks(commands, path, role, task, &Value::Null, false)
    }

    /// The setup commands that prepare a worktree for `task`, as recorded
    /// with its checks: a check result only carries over to a worktree
    /// prepared the same way.
    pub fn setup_key(&self, task: Option<&Task>) -> Value {
        json!(self
            .plan
            .setup
            .iter()
            .chain(task.iter().flat_map(|task| &task.setup))
            .collect::<Vec<_>>())
    }

    /// Whether any of `commands` still has to run on the files of `path`:
    /// when every one already passed there after the same `setup`, the
    /// setup that would prepare them is not needed either.
    pub fn needs_run(&self, commands: &[&Argv], setup: &Value, path: &Path) -> Result<bool> {
        let tree = self.repo.tree_at("HEAD", path)?;
        for command in commands {
            if context::passed_before(self.store, self.id, command, &tree, setup)?.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Run a task's or the run's checks after `setup`. With `reuse`, a
    /// command that already passed in this run on exactly these files, after
    /// the same setup, is not run again.
    pub fn verify_checks<'b>(
        &self,
        commands: impl IntoIterator<Item = &'b Argv>,
        setup: &Value,
        reuse: bool,
        path: &Path,
        role: &str,
        task: Option<&str>,
    ) -> Result<()> {
        self.run_checks(commands, path, role, task, setup, reuse)
    }

    fn run_checks<'b>(
        &self,
        commands: impl IntoIterator<Item = &'b Argv>,
        path: &Path,
        role: &str,
        task: Option<&str>,
        setup: &Value,
        reuse: bool,
    ) -> Result<()> {
        for command in commands {
            let key = id();
            let head = self.repo.sha_at("HEAD", path)?;
            let tree = self.repo.tree_at("HEAD", path)?;
            let mut request = json!({"command":command,"worktree":path,"head":head,"tree":tree});
            if !setup.is_null() {
                request["setup"] = setup.clone();
            }
            if reuse {
                if let Some(earlier) =
                    context::passed_before(self.store, self.id, command, &tree, setup)?
                {
                    self.attempt(&key, task, role, &request)?;
                    self.store.atomic(|| {
                        self.store
                            .record_duration(&key, std::time::Duration::ZERO)?;
                        self.result(&key, "reused", &json!({"exit":0,"reused_from":earlier}))
                    })?;
                    continue;
                }
            }
            self.attempt(&key, task, role, &request)?;
            let started = Instant::now();
            // Setup commands keep the network (they install dependencies), also
            // when they run again on a candidate commit.
            let phase = if role.ends_with("_setup") {
                crate::sandbox::Phase::Setup
            } else {
                crate::sandbox::Phase::Check
            };
            let result = run(
                &mut crate::sandbox::plan_command(command, path, &self.settings.config, phase)?,
                None,
                Some(self.timeout()),
            );
            let report = match &result {
                Ok(output) => match self.repo.snapshot(path, &head) {
                    Ok(()) => {
                        json!({"exit":output.status.code().unwrap_or(-1),"stdout":String::from_utf8_lossy(&output.stdout),
                        "stderr":String::from_utf8_lossy(&output.stderr)})
                    }
                    Err(error) => json!({"exit":null,"stderr":error.to_string()}),
                },
                Err(error) => json!({"exit":null,"stderr":format!("{error:#}")}),
            };
            let elapsed = started.elapsed();
            let success = report["exit"] == 0;
            self.store.atomic(|| {
                self.store.record_duration(&key, elapsed)?;
                self.result(&key, if success { "ok" } else { "failed" }, &report)
            })?;
            // Checks run code the agents wrote.
            self.guard()?;
            if success && nearly_out_of_time(elapsed, self.timeout()) {
                self.warn_slow(task, command, elapsed)?;
            }
            if !success {
                let mut message = format!(
                    "check failed ({})\n{}",
                    json!(command),
                    context::last_chars(context::failure_text(&report), 1500)
                );
                if !crate::preflight::worktree_gaps(&self.repo.root).is_empty() {
                    message.push_str(
                        "\n(This repository has submodules or Git LFS files that agent worktrees do not contain; `agengo doctor` says how to add them to `setup`.)",
                    );
                }
                if let Err(error) = result {
                    // Out of time is a limit of this machine or setting, not
                    // a defect the Builder can fix, so ask the person instead.
                    if error.downcast_ref::<crate::process::TimedOut>().is_some() {
                        return Err(Action {
                            message,
                            recommendation: format!(
                                "Raise --timeout (now {} seconds) or shorten the check, then confirm.",
                                self.timeout()
                            ),
                            reason: "The check ran out of time before it finished.".into(),
                        }
                        .into());
                    }
                    if error.downcast_ref::<std::io::Error>().is_some_and(|error| {
                        matches!(
                            error.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
                        )
                    }) {
                        return Err(Action {
                            message,
                            recommendation: format!(
                                "Check that {} is installed and executable.",
                                command.first().map_or("", String::as_str)
                            ),
                            reason: "The check command could not start.".into(),
                        }
                        .into());
                    }
                }
                bail!("{message}");
            }
        }
        Ok(())
    }

    /// A run whose final checks failed starts them again, unless an open
    /// action still blocks it. Returns whether it is blocked.
    fn reopen_final_checks(&self) -> Result<bool> {
        let blocked = self.store.atomic(|| {
            if let Some(pending) = self.store.pending(self.id, None)? {
                if pending["kind"] == "action" && pending["state"] == "open" {
                    return Ok(Some(pending));
                }
                if pending["kind"] == "decision" {
                    self.store.transition(
                        &pending,
                        "superseded",
                        None,
                        Some("Final checks re-run requested."),
                    )?;
                }
            }
            self.store.0.execute(
                "UPDATE runs SET state='running',message=NULL WHERE id=?",
                params![self.id],
            )?;
            Ok(None)
        })?;
        Ok(blocked.is_some())
    }

    /// Attempts that were running when the last process stopped are marked
    /// interrupted, and their tasks go back to the step before.
    fn recover_interrupted(&self) -> Result<()> {
        self.store.atomic(|| {
            self.store.0.execute("UPDATE attempts SET state='interrupted' WHERE run_id=? AND state='active'",params![self.id])?;
            self.store.0.execute("UPDATE tasks SET attempt=NULL,state=CASE state WHEN 'building' THEN 'pending' WHEN 'reviewing' THEN 'ready_review' END
                WHERE run_id=? AND state IN ('building','reviewing')",params![self.id])?;
            Ok(())
        })
    }

    /// A blocked task whose request was answered or closed gets a new one.
    fn reissue_blocked_requests(&self) -> Result<()> {
        self.store.atomic(|| {
            for (task,row) in rows(self.store,self.id)? {
                if row["state"] != "blocked" || self.store.one(
                    "SELECT 1 FROM notices WHERE run_id=? AND task_id=? AND (state IN ('open','received') OR kind='incident')",
                    &[&self.id,&task])?.is_some() { continue; }
                let phase = if row["retry_state"] == "ready_review" {"review"} else {"build"};
                self.request(Some(self.plan.task(&task)?),phase,
                    if phase == "review" {&row["head"]} else {&Value::Null},
                    row["message"].as_str().unwrap_or("Task blocked."),None)?;
            }
            Ok(())
        })
    }

    fn finish_verified_handoffs(&self) -> Result<()> {
        for record in self.store.rows(
            &format!(
                "{HANDOFFS} AND EXISTS(SELECT 1 FROM tasks t WHERE t.run_id=a.run_id
            AND t.id=a.task_id AND t.attempt=a.id AND t.state='verifying') ORDER BY a.rowid"
            ),
            &[&self.id],
        )? {
            self.finish_handoff(&record)?;
        }
        Ok(())
    }

    fn integrate_passed(&self, held: &BTreeSet<String>) -> Result<()> {
        for (task_id, row) in rows(self.store, self.id)? {
            if row["state"] == "passed" && !held.contains(&task_id) {
                self.integrate(self.plan.task(&task_id)?, &row)?;
            }
        }
        Ok(())
    }

    /// The run's cost limit and what agents have reported so far, when the
    /// limit is reached: the message to show. `None` without a limit or below it.
    fn over_budget(&self) -> Result<Option<String>> {
        let Some(limit) = self
            .store
            .one("SELECT usd FROM run_budget WHERE run_id=?", &[&self.id])?
            .and_then(|row| row["usd"].as_f64())
        else {
            return Ok(None);
        };
        let spent = self
            .store
            .one(
                "SELECT COALESCE(SUM(u.cost_usd),0.0) AS spent FROM attempts a
                JOIN attempt_usage u ON u.attempt_id=a.id WHERE a.run_id=?",
                &[&self.id],
            )?
            .and_then(|row| row["spent"].as_f64())
            .unwrap_or(0.0);
        if spent < limit {
            return Ok(None);
        }
        let unmetered = self
            .store
            .one(
                "SELECT COUNT(*) AS n FROM attempts a LEFT JOIN attempt_usage u ON u.attempt_id=a.id
                WHERE a.run_id=? AND a.role IN ('build','review') AND u.cost_usd IS NULL",
                &[&self.id],
            )?
            .and_then(|row| row["n"].as_i64())
            .unwrap_or(0);
        let waiting: Vec<String> = rows(self.store, self.id)?
            .into_iter()
            .filter(|(_, row)| matches!(row["state"].as_str(), Some("pending" | "ready_review")))
            .map(|(task, _)| task)
            .collect();
        Ok(Some(format!(
            "agengo: cost limit {} reached ({} reported so far{}). Not started: {}. Raise the limit and continue with `agengo resume {} --budget AMOUNT`.",
            crate::usage::dollars(limit),
            crate::usage::dollars(spent),
            if unmetered > 0 {
                format!("; {unmetered} attempt(s) reported no cost and are not counted")
            } else {
                String::new()
            },
            if waiting.is_empty() { "nothing".into() } else { waiting.join(", ") },
            self.id
        )))
    }

    /// Start the tasks that can run now, reviews before builds, up to the
    /// number of jobs. Each attempt runs on its own thread and reports on
    /// `send` when it ends.
    fn start_ready_tasks<'scope, 'env>(
        &'env self,
        scope: &'scope thread::Scope<'scope, 'env>,
        send: &mpsc::Sender<Finished>,
        active: &mut BTreeMap<String, Assignment>,
        current: &BTreeMap<String, Value>,
        held: &BTreeSet<String>,
    ) -> Result<()> {
        if self.over_budget()?.is_some() {
            return Ok(());
        }
        for (role, state) in [(Role::Review, "ready_review"), (Role::Build, "pending")] {
            for task in &self.plan.tasks {
                if active.len() >= crate::process::parallel_jobs(self.settings.jobs) {
                    return Ok(());
                }
                if !can_start(task, state, current, held, active) {
                    continue;
                }
                let Some(request) = self.dispatch_or_block(task, role, state, current)? else {
                    continue;
                };
                let key = request.attempt_id.clone();
                active.insert(key.clone(), request.clone());
                let sender = send.clone();
                let (repo, settings, plan, profile) =
                    (self.repo, &self.settings, &self.plan, &self.profile);
                scope.spawn(move || {
                    let started = Instant::now();
                    let (usage, reply) = run_assignment(repo, settings, plan, profile, &request);
                    let _ = sender.send((key, started.elapsed(), usage, reply));
                });
            }
        }
        Ok(())
    }

    /// Prepare an attempt for `task`; `None` when there is nothing to start,
    /// or when the task was blocked because a dependency is missing.
    fn dispatch_or_block(
        &self,
        task: &Task,
        role: Role,
        state: &str,
        current: &BTreeMap<String, Value>,
    ) -> Result<Option<Assignment>> {
        match self.dispatch(task, current, role) {
            Err(error) if error.is::<DependencyMissing>() => {
                self.block_on_missing_dependency(task, role, state, current, &error)?;
                Ok(None)
            }
            other => other,
        }
    }

    /// The task's starting commit lacks an integrated dependency: block it and
    /// ask for a revised plan.
    fn block_on_missing_dependency(
        &self,
        task: &Task,
        role: Role,
        state: &str,
        current: &BTreeMap<String, Value>,
        error: &anyhow::Error,
    ) -> Result<()> {
        let task_id = task.id.as_str();
        let notice = self.store.atomic(|| {
            self.store.0.execute(
                "UPDATE tasks SET state='blocked',retry_state=?,message=? WHERE run_id=? AND id=?",
                params![state, error.to_string(), self.id, task_id],
            )?;
            self.request(
                Some(task),
                role.as_str(),
                if role == Role::Review {
                    &current[task_id]["head"]
                } else {
                    &Value::Null
                },
                &error.to_string(),
                Some(
                    &Blocker::decision(
                        "Approve a revised plan whose dependencies match the integrated tasks.",
                    )
                    .recommend_b()
                    .alternative(format!("Retry after checking branch agengo/{}.", self.id))
                    .reason("The task's starting commit lacks an integrated dependency."),
                ),
            )
        })?;
        self.notify(&notice)
    }

    pub fn execute(&self) -> Result<bool> {
        if matches!(
            string_or_empty(&self.run["state"]),
            "awaiting_approval" | "approval_rejected"
        ) {
            inbox::publish(self.store, self.id, &self.plan, false)?;
            return Ok(false);
        }
        self.reconcile()?;
        if self.run["state"] == "done" {
            show(
                &json!({"kind":"delivery","run_id":self.id,"title":self.plan.goal,"detail":self.delivery(&self.tip()?)?.to_string()}),
            )?;
            return Ok(true);
        }
        if self.run["state"] == "final_failed" && self.reopen_final_checks()? {
            inbox::publish(self.store, self.id, &self.plan, false)?;
            return Ok(false);
        }
        let listed = self.repo.data.join("orphans").join(self.id);
        let stopped = crate::process::stop_orphans(&listed);
        if stopped > 0 {
            eprintln!(
                "agengo: stopped {stopped} agent or check process(es) that the previous coordinator left running"
            );
        }
        crate::process::track_children(listed);
        self.recover_interrupted()?;
        self.reissue_blocked_requests()?;
        inbox::publish(self.store, self.id, &self.plan, false)?;
        if self.guard.get().is_none() {
            let _ = self.guard.set(Baseline::capture(self.repo)?);
        }
        let (send, receive) = mpsc::channel();
        let result = thread::scope(|scope| -> Result<bool> {
            let _cancel_workers = CancelAssignments;
            let mut active = BTreeMap::<String, Assignment>::new();
            let mut integrated = rows(self.store, self.id)?
                .values()
                .filter(|row| row["state"] == "integrated")
                .count();
            loop {
                if INTERRUPTED.load(Ordering::Relaxed) {
                    bail!("run interrupted");
                }
                self.finish_verified_handoffs()?;
                let held = holds(self.store, self.id)?;
                self.integrate_passed(&held)?;
                let current = rows(self.store, self.id)?;
                let now_integrated = current
                    .values()
                    .filter(|row| row["state"] == "integrated")
                    .count();
                if now_integrated == current.len() {
                    return self.final_steps();
                }
                self.start_ready_tasks(scope, &send, &mut active, &current, &held)?;
                if active.is_empty() || now_integrated > integrated {
                    let latest = rows(self.store, self.id)?;
                    self.report_progress(progress(&self.plan, &latest, &held))?;
                    inbox::publish(self.store, self.id, &self.plan, true)?;
                }
                if active.is_empty() {
                    if let Some(message) = self.over_budget()? {
                        eprintln!("{message}");
                    }
                    return Ok(false);
                }
                integrated = now_integrated;
                if let Ok((key, elapsed, usage, reply)) =
                    receive.recv_timeout(std::time::Duration::from_millis(250))
                {
                    self.store.record_duration(&key, elapsed)?;
                    self.store.record_usage(&key, usage.as_ref())?;
                    let request = active.remove(&key).context("unknown completed attempt")?;
                    // Reject the attempt's result if it tampered with Git.
                    let reply = self.guard().and(reply);
                    self.complete(&request, reply)?;
                }
            }
        });
        CANCEL_ASSIGNMENTS.store(false, Ordering::Relaxed);
        let timings = receive.try_iter().try_for_each(|(key, elapsed, usage, _)| {
            self.store.record_duration(&key, elapsed)?;
            self.store.record_usage(&key, usage.as_ref())
        });
        let completed = result?;
        timings?;
        Ok(completed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_close_to_its_limit_is_slow() {
        use std::time::Duration;
        assert!(!nearly_out_of_time(Duration::from_secs(719), 900));
        assert!(nearly_out_of_time(Duration::from_secs(720), 900));
        assert!(nearly_out_of_time(Duration::from_millis(895_600), 900));
    }

    fn two_tasks() -> Plan {
        let plan = json!({"schema_version":1,"goal":"g","final_verify":[["true"]],"tasks":[
            {"id":"a","goal":"A","owns":["out/a.txt"],"depends":[],
             "acceptance":["x"],"verify":[["true"]]},
            {"id":"b","goal":"B","owns":["out/b.txt"],"depends":["a"],
             "acceptance":["x"],"verify":[["true"]]}
        ]});
        Plan::from_value(crate::contract::validate_plan(plan).unwrap()).unwrap()
    }

    fn states(a: &str, b: &str) -> BTreeMap<String, Value> {
        [("a", a), ("b", b)]
            .into_iter()
            .map(|(id, state)| (id.to_owned(), json!({"state": state})))
            .collect()
    }

    #[test]
    fn a_task_starts_only_in_the_state_asked_for_and_after_its_dependencies() {
        let plan = two_tasks();
        let (a, b) = (&plan.tasks[0], &plan.tasks[1]);
        let none = BTreeSet::new();
        let idle = BTreeMap::new();
        let pending = states("pending", "pending");
        assert!(can_start(a, "pending", &pending, &none, &idle));
        assert!(!can_start(a, "ready_review", &pending, &none, &idle));
        // b waits for a to be integrated.
        assert!(!can_start(b, "pending", &pending, &none, &idle));
        let done = states("integrated", "pending");
        assert!(can_start(b, "pending", &done, &none, &idle));
    }

    #[test]
    fn a_progress_line_names_only_a_few_tasks_of_a_large_plan() {
        let tasks: Vec<Value> = (0..200)
            .map(|index| {
                json!({"id":format!("t{index}"),"goal":"G","owns":[format!("out/t{index}.txt")],
                    "depends":[],"acceptance":["x"],"verify":[["true"]]})
            })
            .collect();
        let plan = json!({"schema_version":1,"goal":"g","final_verify":[["true"]],"tasks":tasks});
        let plan = Plan::from_value(crate::contract::validate_plan(plan).unwrap()).unwrap();
        let rows: BTreeMap<String, Value> = plan
            .tasks
            .iter()
            .map(|task| (task.id.clone(), json!({"state":"pending"})))
            .collect();
        let line = progress(&plan, &rows, &BTreeSet::new());
        assert!(
            line.starts_with("Integrated 0/200 tasks. Ready: t0, t1"),
            "{line}"
        );
        assert!(line.ends_with("and 192 more."), "{line}");
        assert!(line.len() < 200, "{line}");
    }

    #[test]
    fn a_held_task_does_not_start() {
        let plan = two_tasks();
        let held: BTreeSet<String> = ["a".to_owned()].into();
        let pending = states("pending", "pending");
        assert!(!can_start(
            &plan.tasks[0],
            "pending",
            &pending,
            &held,
            &BTreeMap::new()
        ));
    }
}
