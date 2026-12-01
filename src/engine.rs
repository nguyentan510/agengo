use crate::failure::{DependencyMissing, DuplicatesFound, VerifyFailed};
use crate::process::CANCEL_ASSIGNMENTS;
use crate::{
    adapter::{invoke_measured, Action},
    context,
    contract::{array_or_empty, overlaps, string_or_empty, text},
    handoff, inbox,
    integrity::Baseline,
    process::{argv, checked, run, Repo, INTERRUPTED},
    store::{code, parse, request_kind, show, Settings, Store, HANDOFFS},
};
use anyhow::{bail, Context, Result};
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

struct AssignmentOutput {
    response: Value,
    setup_artifacts: BTreeSet<String>,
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
    format!("refs/heads/af/{id}")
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
            &format!("refs/heads/af-work/{id}/"),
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
pub fn find_task<'a>(plan: &'a Value, id: &str) -> &'a Value {
    array_or_empty(&plan["tasks"])
        .iter()
        .find(|task| task["id"] == id)
        .unwrap_or(&Value::Null)
}
pub fn title(task: &Value) -> &str {
    task["title"]
        .as_str()
        .unwrap_or_else(|| string_or_empty(&task["goal"]))
}

pub fn progress(plan: &Value, rows: &BTreeMap<String, Value>, held: &BTreeSet<String>) -> String {
    let integrated = rows
        .values()
        .filter(|row| row["state"] == "integrated")
        .count();
    let mut result = format!("Integrated {integrated}/{} tasks.", rows.len());
    let mut active = Vec::new();
    let mut blocked = Vec::new();
    let mut waiting = Vec::new();
    let mut ready = Vec::new();
    for task in array_or_empty(&plan["tasks"]) {
        let key = string_or_empty(&task["id"]);
        if held.contains(key) {
            continue;
        }
        match string_or_empty(&rows[key]["state"]) {
            "building" | "verifying" | "ready_review" | "reviewing" | "passed" => active.push(key),
            "blocked" => blocked.push(key),
            "pending"
                if array_or_empty(&task["depends"])
                    .iter()
                    .any(|dep| rows[string_or_empty(dep)]["state"] != "integrated") =>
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
            result.push_str(&format!(" {label}: {}.", ids.join(", ")));
        }
    }
    result
}

pub fn verify_reply(request: &Value, reply: &Value) -> Result<()> {
    for (key, expected) in [
        ("in_reply_to", &request["attempt_id"]),
        ("attempt_id", &request["attempt_id"]),
        ("run_id", &request["run_id"]),
        ("plan_revision", &request["plan_revision"]),
        ("task_id", &request["task"]["id"]),
    ] {
        if reply.get(key).is_some_and(|value| value != expected) {
            bail!("agent reply belongs to a different assignment");
        }
    }
    Ok(())
}

/// Decision offered when an assignment fails for a technical reason such as
/// an agent crash, a timeout, or a reply that breaks the contract.
fn incident_blocker(role: &str) -> Value {
    json!({"kind":"decision",
        "recommendation":format!("Retry the {role} attempt; add guidance with --note if needed."),
        "alternative":"Approve a revised plan if the problem comes from the scope, the checks or the environment.",
        "reason":"The previous attempt failed for a technical reason (agent error, timeout or a reply that breaks the contract). See status --json for details."})
}

pub fn action_blocker(error: &anyhow::Error) -> Option<Value> {
    error.downcast_ref::<Action>().map(|action| json!({"kind":"action","recommendation":action.recommendation,"reason":action.reason}))
}

pub struct Engine<'a> {
    pub repo: &'a Repo,
    pub store: &'a Store,
    pub run: Value,
    pub settings: Settings,
    pub plan: Value,
    pub profile: Value,
    pub id: &'a str,
    mode: String,
    reference: String,
    /// Hooks, configuration and refs recorded when `execute` starts.
    integrity: OnceLock<Baseline>,
}

impl<'a> Engine<'a> {
    pub fn new(repo: &'a Repo, store: &'a Store, id: &'a str) -> Result<Self> {
        let run = store.run(id)?;
        let plan = store.plan(&run)?;
        let saved = store.one("SELECT body FROM run_role_profiles WHERE run_id=?", &[&id])?;
        let profile = match saved {
            Some(row) => parse(&row["body"])?,
            None => crate::contract::profile(None)?,
        };
        Ok(Self {
            repo,
            store,
            settings: Settings::from_row(&run)?,
            run,
            plan,
            profile,
            id,
            mode: store.handoff_mode(id)?,
            reference: reference(id),
            integrity: OnceLock::new(),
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
        match self.integrity.get() {
            Some(baseline) => baseline.check(self.repo),
            None => Ok(()),
        }
    }
    fn notice(
        &self,
        task: Option<&Value>,
        kind: &str,
        detail: Value,
        checkpoint: Option<Value>,
    ) -> Result<Value> {
        self.store.notice(
            self.id,
            task.map(|task| string_or_empty(&task["id"])),
            kind,
            task.map_or(string_or_empty(&self.plan["goal"]), title),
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
    fn acknowledge(&self, request: &Value, task: Option<&Value>, outcome: &str) -> Result<Value> {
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
        task: Option<&Value>,
        phase: &str,
        head: &Value,
        message: &str,
        blocker: Option<&Value>,
    ) -> Result<Value> {
        let blocker = blocker.unwrap_or(&Value::Null);
        let mut detail = json!({"situation":message});
        let recommendation = blocker["recommendation"]
            .as_str()
            .filter(|value| !value.trim().is_empty());
        let reason = blocker["reason"]
            .as_str()
            .filter(|value| !value.trim().is_empty());
        let kind = match string_or_empty(&blocker["kind"]) {
            "action" => {
                detail["recommendation"] =
                    json!(recommendation.unwrap_or("Resolve the condition that blocks the run."));
                detail["reason"] = json!(
                    reason.unwrap_or("The task needs this condition before it can run again.")
                );
                detail["response"] =
                    json!("Confirm when it is done and briefly note what changed.");
                "action"
            }
            "decision" => {
                let choice = if blocker["recommended_choice"] == "B" {
                    "B"
                } else {
                    "A"
                };
                let alternative = blocker["alternative"]
                    .as_str()
                    .filter(|value| !value.trim().is_empty());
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
                detail["response"] = json!("Choose A with guidance, or B with a new plan.");
                "decision"
            }
            _ => {
                detail["response"] = json!(recommendation.unwrap_or(
                    "Provide the information or constraint the task needs to continue."
                ));
                "information"
            }
        };
        let task_id = task.map(|task| string_or_empty(&task["id"]));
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
                            Some(find_task(&self.plan, task)),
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

    pub fn checks<'b>(
        &self,
        commands: impl IntoIterator<Item = &'b Value>,
        path: &Path,
        role: &str,
        task: Option<&str>,
    ) -> Result<()> {
        for command in commands {
            let key = id();
            let head = self.repo.sha_at("HEAD", path)?;
            self.attempt(
                &key,
                task,
                role,
                &json!({"command":command,"worktree":path,"head":head}),
            )?;
            let started = Instant::now();
            let result = run(&mut argv(command, path)?, None, Some(self.timeout()));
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
            if !success {
                let detail = string_or_empty(&report["stderr"]).trim();
                let detail = if detail.is_empty() {
                    string_or_empty(&report["stdout"]).trim()
                } else {
                    detail
                };
                let mut tail: Vec<_> = detail.chars().rev().take(1500).collect();
                tail.reverse();
                let message = format!(
                    "check failed ({command})\n{}",
                    tail.into_iter().collect::<String>()
                );
                if let Err(error) = result {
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
                                string_or_empty(&command[0])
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

    fn dispatch(
        &self,
        task: &Value,
        all: &BTreeMap<String, Value>,
        role: &str,
    ) -> Result<Option<Value>> {
        let task_id = string_or_empty(&task["id"]);
        let row = &all[task_id];
        let attempt = id();
        let path = self.workspace(role, &attempt);
        let tip = self.tip()?;
        let draft = if role == "build" && self.mode == "worktree" {
            let last = self.store.one(
                &format!("{HANDOFFS} AND a.task_id=? ORDER BY a.rowid DESC LIMIT 1"),
                &[&self.id, &task_id],
            )?;
            match last {
                Some(last)
                    if last["state"] == "failed"
                        && parse(&last["request"])?["plan_revision"] == self.settings.revision =>
                {
                    last["candidate"].as_str().map(str::to_owned)
                }
                _ => None,
            }
        } else {
            None
        };
        let start = draft
            .as_deref()
            .or_else(|| row["head"].as_str())
            .unwrap_or(&tip);
        let mut request = json!({"schema_version":1,"message_id":attempt,"attempt_id":attempt,"plan_revision":self.settings.revision,
            "role":role,"run_id":self.id,"task":task,"project_goal":self.plan["goal"],"feedback":row["message"],
            "integration_sha":tip,"head":start,"base":if role == "review" {row["review_base"].clone()} else {json!(tip)},
            "worktree":path});
        if role == "build" {
            request["builder_handoff"] = json!(self.mode);
            if self.mode == "worktree" {
                request["branch"] = json!(format!("af-work/{}/{task_id}/{attempt}", self.id));
                if !self.repo.ancestor(&tip, start)? {
                    request["merge_parent"] = json!(tip);
                }
            }
        }
        let applied = self.store.atomic(|| {
            if holds(self.store,self.id)?.contains(task_id) { return Ok(None); }
            request["relationships"] = context::relationships(self.repo,self.store,self.id,task,&self.plan,start,all)?;
            request["decisions"] = json!(self.store.rows("SELECT id,note FROM decisions WHERE run_id=? AND (task_id IS NULL OR task_id=?) ORDER BY id",
                &[&self.id,&task_id])?);
            request["context"] = context::packet(self.store,self.id,task)?;
            let mut applied = None;
            if let Some(pending) = self.store.pending(self.id,Some(task_id))?.filter(|row| row["state"] == "received") {
                request["human_request_id"] = pending["id"].clone();
                if matches!(string_or_empty(&pending["kind"]),"decision"|"information") {
                    applied = Some(self.acknowledge(&pending,Some(task),&format!("Applied your response to the {role} attempt of {task_id}."))?);
                }
            }
            self.attempt(&attempt,Some(task_id),role,&request)?;
            self.store.0.execute("UPDATE tasks SET state=?,attempt=? WHERE run_id=? AND id=?",
                params![if role == "build" {"building"} else {"reviewing"},attempt,self.id,task_id])?;
            Ok(Some(applied))
        })?;
        let Some(applied) = applied else {
            return Ok(None);
        };
        if let Some(applied) = applied {
            show(&applied)?;
        }
        Ok(Some(request))
    }

    /// Run setup and the task's verify commands on a builder commit in a
    /// throwaway worktree.
    fn verify_candidate(&self, task: &Value, sha: &str) -> Result<()> {
        let task_id = string_or_empty(&task["id"]);
        let path = self.workspace("build-verification", &id());
        let result = (|| -> Result<()> {
            self.repo.worktree(&path, sha, None)?;
            self.checks(
                array_or_empty(&self.plan["setup"])
                    .iter()
                    .chain(array_or_empty(&task["setup"])),
                &path,
                "build_verify_setup",
                Some(task_id),
            )?;
            self.checks(
                array_or_empty(&task["verify"]),
                &path,
                "build_verify",
                Some(task_id),
            )?;
            self.repo.snapshot(&path, sha)
        })();
        self.discard(&path);
        result.map_err(|error| {
            if error.is::<Action>() || INTERRUPTED.load(Ordering::Relaxed) {
                error
            } else {
                VerifyFailed(format!(
                    "The build did not pass the task's checks. {error:#}"
                ))
                .into()
            }
        })
    }

    fn finish_handoff(&self, record: &Value) -> Result<()> {
        let task_id = string_or_empty(&record["task_id"]);
        if holds(self.store, self.id)?.contains(task_id) {
            return Ok(());
        }
        let request = parse(&record["request"])?;
        if request["plan_revision"] != self.settings.revision {
            bail!("handoff belongs to a superseded plan revision");
        }
        let key = string_or_empty(&record["attempt_id"]);
        let task = find_task(&self.plan, task_id);
        let mut output = parse(&record["result"])?;
        let mut candidate = record["candidate"].clone();
        let path = self.workspace("build-verification", &id());
        let verified = (|| -> Result<()> {
            let sha = handoff::pin(self.repo, &request, record)?;
            candidate = json!(sha);
            if record["state"] == "verified" {
                return Ok(());
            }
            self.store.0.execute(
                "UPDATE build_handoffs SET state='pinned',candidate=? WHERE attempt_id=?",
                params![sha, key],
            )?;
            self.repo.worktree(&path, &sha, None)?;
            self.checks(
                array_or_empty(&self.plan["setup"])
                    .iter()
                    .chain(array_or_empty(&task["setup"])),
                &path,
                "build_verify_setup",
                Some(task_id),
            )?;
            self.checks(
                array_or_empty(&task["verify"]),
                &path,
                "build_verify",
                Some(task_id),
            )?;
            self.repo.snapshot(&path, &sha)?;
            if self.repo.current(&handoff::reference(&request))?.as_deref() != Some(&sha) {
                bail!("handoff candidate ref changed during verification");
            }
            self.store.0.execute(
                "UPDATE build_handoffs SET state='verified' WHERE attempt_id=?",
                params![key],
            )?;
            Ok(())
        })();
        self.discard(&path);
        output["candidate_sha"] = candidate.clone();
        if let Err(error) = verified {
            if INTERRUPTED.load(Ordering::Relaxed) {
                return Err(error);
            }
            let action = action_blocker(&error);
            let waiting = action.is_some();
            let message = format!("Could not verify the handoff of {task_id}. {error}");
            let blocker = action.unwrap_or_else(|| json!({"kind":"decision","recommendation":"Ask the Builder to fix the failing checks."}));
            output["verification_error"] = json!(error.to_string());
            let notice = self.store.atomic(|| {
                self.store.0.execute("UPDATE build_handoffs SET state=? WHERE attempt_id=?",params![if waiting {"waiting"} else {"failed"},key])?;
                self.result(key,if waiting {"handoff"} else {"error"},&output)?;
                self.store.0.execute("UPDATE tasks SET state='blocked',message=?,retry_state=?,attempt=? WHERE run_id=? AND id=?",
                    params![message,if waiting {"verifying"} else {"pending"},waiting.then_some(key),self.id,task_id])?;
                self.request(Some(task),if waiting {"build_verify"} else {"build"},if waiting {&candidate} else {&Value::Null},&message,Some(&blocker))
            })?;
            return self.notify(&notice);
        }
        output["verification"] = json!("ok");
        let applied = self.store.atomic(|| {
            self.store.0.execute("UPDATE build_handoffs SET state='accepted' WHERE attempt_id=?",params![key])?;
            self.result(key,"done",&output)?;
            self.store.0.execute("UPDATE tasks SET state='ready_review',head=?,review_base=?,message=?,attempt=NULL,retry_state=NULL WHERE run_id=? AND id=?",
                params![string_or_empty(&candidate),string_or_empty(&record["review_base"]),string_or_empty(&output["summary"]),self.id,task_id])?;
            let action = self.action(Some(task_id),"build_verify")?.or(self.action(Some(task_id),"build")?);
            action.map(|action| self.acknowledge(&action,Some(task),&format!("Unblocked {task_id}. Checks passed on {}.",string_or_empty(&candidate)))).transpose()
        })?;
        if let Some(applied) = applied {
            show(&applied)?;
        }
        Ok(())
    }

    fn complete(&self, request: &Value, reply: Result<AssignmentOutput>) -> Result<()> {
        let task = &request["task"];
        let task_id = string_or_empty(&task["id"]);
        let role = string_or_empty(&request["role"]);
        let key = string_or_empty(&request["attempt_id"]);
        let row = &rows(self.store, self.id)?[task_id];
        let worktree = PathBuf::from(string_or_empty(&request["worktree"]));
        if row["attempt"] != key {
            self.discard(&worktree);
            return Ok(());
        }
        let mut retry = if role == "build" {
            "pending"
        } else {
            "ready_review"
        };
        let action = self.action(Some(task_id), role)?;
        let mut head = row["head"].clone();
        let mut base = row["review_base"].clone();
        let mut findings = (Vec::new(), Vec::new());
        let mut blocker = None;
        let mut captured = None;
        let response = reply.and_then(
            |AssignmentOutput {
                 response: output,
                 setup_artifacts,
             }| {
                verify_reply(request, &output)?;
                let status = text(&output["status"], "agent status")?;
                let message = text(&output["summary"], "agent summary")?.to_owned();
                if status == "blocked" {
                    blocker = Some(output["blocker"].clone());
                    return Ok(("blocked", message, output));
                }
                if request["builder_handoff"] == "worktree" && matches!(status, "ready" | "done") {
                    captured = Some(handoff::capture(
                        self.repo,
                        request,
                        &output,
                        &setup_artifacts,
                    )?);
                    return Ok(("verifying", message, output));
                }
                let path = Path::new(string_or_empty(&request["worktree"]));
                let actual = self.repo.clean_head(path, &setup_artifacts)?;
                if output["head"] != actual {
                    bail!("agent result does not match worktree HEAD");
                }
                let state = if role == "review" {
                    if request["head"] != actual || !matches!(status, "pass" | "changes_requested")
                    {
                        bail!("review must target the dispatched SHA and return a review verdict");
                    }
                    findings = context::changes(request, &output)?;
                    if status == "pass" {
                        "passed"
                    } else {
                        "pending"
                    }
                } else {
                    if status != "done" {
                        bail!("builder must return done or blocked");
                    }
                    let branch = format!("af-work/{}/{task_id}/{key}", self.id);
                    if self
                        .repo
                        .git_at(&["branch", "--show-current"], path)?
                        .trim()
                        != branch
                    {
                        bail!("builder changed its assigned branch");
                    }
                    if !self
                        .repo
                        .ancestor(string_or_empty(&request["head"]), &actual)?
                    {
                        bail!("builder HEAD no longer descends from its assigned starting commit");
                    }
                    let merge_base = self.repo.git(&[
                        "merge-base",
                        string_or_empty(&request["integration_sha"]),
                        &actual,
                    ])?;
                    let paths =
                        handoff::scope(self.repo, merge_base.trim(), &actual, &task["owns"])?;
                    if let Some(path) = paths.iter().find(|path| setup_artifacts.contains(*path)) {
                        bail!("builder committed setup artifact {path:?}");
                    }
                    // Same gate as the worktree handoff: the reviewer only sees
                    // commits that pass the task's own verification.
                    self.verify_candidate(task, &actual)?;
                    head = json!(actual);
                    base = json!(merge_base.trim());
                    "ready_review"
                };
                if let Some(action) = &action {
                    if matches!(status, "pass" | "done") {
                        let proof = parse(&action["checkpoint"])?;
                        if role == "review" && !proof["head"].is_null() && proof["head"] != head {
                            bail!("action retry no longer targets the requested review commit");
                        }
                        self.checks(
                            array_or_empty(&task["verify"]),
                            path,
                            "action_verify",
                            Some(task_id),
                        )?;
                    }
                }
                Ok((state, message, output))
            },
        );
        if let Some(record) = captured {
            let (_, _, output) = response?;
            self.store.atomic(|| {
                self.store.0.execute(
                    "INSERT INTO build_handoffs VALUES (?,'captured',?,?,?,?,NULL)",
                    params![
                        key,
                        string_or_empty(&record["tree"]),
                        record["parents"].to_string(),
                        string_or_empty(&record["review_base"]),
                        record["paths"].to_string()
                    ],
                )?;
                self.result(key, "handoff", &output)?;
                self.store.0.execute(
                    "UPDATE tasks SET state='verifying' WHERE run_id=? AND id=? AND attempt=?",
                    params![self.id, task_id, key],
                )?;
                Ok(())
            })?;
            let record = self
                .store
                .one(&format!("{HANDOFFS} AND h.attempt_id=?"), &[&self.id, &key])?
                .context("missing handoff")?;
            // The tree is captured, so the builder's worktree is no longer needed.
            self.discard(&worktree);
            return self.finish_handoff(&record);
        }
        let (mut state, mut message, output) = match response {
            Ok(value) => value,
            Err(error) => {
                if INTERRUPTED.load(Ordering::Relaxed) {
                    return Err(error);
                }
                head = row["head"].clone();
                base = row["review_base"].clone();
                findings = (Vec::new(), Vec::new());
                blocker = action_blocker(&error).or_else(|| {
                    error.downcast_ref::<VerifyFailed>().map(|_| {
                        json!({"kind":"decision","recommendation":"Ask the Builder to fix the failing checks.",
                            "alternative":"Approve a revised plan if the verify commands are wrong."})
                    })
                });
                let mut output = json!({"error":format!("{error:#}")});
                if let Some(blocker) = &blocker {
                    output["blocker"] = blocker.clone();
                }
                ("blocked", format!("{error:#}"), output)
            }
        };
        let status = output["status"].as_str().unwrap_or("error");
        let mut failures = row["review_failures"].as_i64().unwrap_or(0);
        if role == "review" && status == "changes_requested" {
            failures += 1;
            if failures >= self.settings.review_limit {
                state = "blocked";
                retry = "pending";
                message = format!("review limit reached: {message}");
                blocker = Some(
                    json!({"kind":"decision","recommendation":"Give the Builder one more attempt to address the review."}),
                );
            }
        }
        let notice = self.store.atomic(|| {
            context::save(self.store,request,findings.0,findings.1)?;
            self.result(key,status,&output)?;
            self.store.0.execute("UPDATE tasks SET state=?,head=?,review_base=?,message=?,attempt=NULL,review_failures=?,retry_state=? WHERE run_id=? AND id=?",
                params![state,head.as_str(),base.as_str(),message,failures,(state=="blocked").then_some(retry),self.id,task_id])?;
            if state == "blocked" {
                let notice = if status == "blocked" || blocker.is_some() {
                    let phase = if retry == "ready_review" { "review" } else { "build" };
                    self.request(Some(task),phase,if phase=="review" {&row["head"]} else {&Value::Null},&message,blocker.as_ref())?
                } else {
                    let phase = if retry == "ready_review" { "review" } else { "build" };
                    self.request(Some(task),phase,if phase=="review" {&row["head"]} else {&Value::Null},&message,Some(&incident_blocker(role)))?
                };
                return Ok(Some(notice));
            }
            if status == "changes_requested" {
                if let Some(action) = &action {
                    self.store.transition(action,"superseded",None,Some("The Reviewer requested changes."))?;
                }
                self.notice(Some(task),"event",json!({"situation":format!("The Reviewer requested changes. The Builder will address them within the approved scope. {message}")}),None)?;
                return Ok(None);
            }
            action.as_ref().map(|action| self.acknowledge(action,Some(task),
                &format!("Unblocked {task_id}. Checks passed on {}.",string_or_empty(&head)))).transpose()
        })?;
        // Keep a blocked builder's worktree for inspection; `clean` or the
        // delivery removes it later.
        if role == "review" || state != "blocked" {
            self.discard(&worktree);
        }
        if let Some(notice) = notice {
            self.notify(&notice)?;
        }
        Ok(())
    }

    fn integrate(&self, task: &Value, row: &Value) -> Result<()> {
        let task_id = string_or_empty(&task["id"]);
        if holds(self.store, self.id)?.contains(task_id) {
            return Ok(());
        }
        let previous = self.tip()?;
        let action = self.action(Some(task_id), "integration")?;
        if self.repo.checked_out(&self.reference)? {
            bail!("switch away from {} before integrating", self.reference);
        }
        let path = self.workspace("integration", &id());
        self.repo.worktree(&path, &previous, None)?;
        let candidate = (|| -> Result<String> {
            self.repo.git_at(
                &[
                    "merge",
                    "--no-ff",
                    "-m",
                    &format!("Integrate {}/{task_id}", self.id),
                    string_or_empty(&row["head"]),
                ],
                &path,
            )?;
            let candidate = self.repo.sha_at("HEAD", &path)?;
            self.checks(
                array_or_empty(&self.plan["setup"])
                    .iter()
                    .chain(array_or_empty(&task["setup"])),
                &path,
                "integration_setup",
                Some(task_id),
            )?;
            self.checks(
                array_or_empty(&task["verify"])
                    .iter()
                    .chain(array_or_empty(&self.plan["integration_verify"])),
                &path,
                "integration",
                Some(task_id),
            )?;
            // In blocking mode, catch duplicates at the task that adds them,
            // so its Builder fixes them instead of failing the final gate.
            let policy = crate::contract::quality(&self.plan)?;
            if policy["python_duplicates"] == "block" {
                crate::quality::duplicate_audit(
                    self,
                    &previous,
                    &candidate,
                    &policy["ignore_paths"],
                    Some(task_id),
                    "integration_duplicates",
                    true,
                )?;
            }
            self.repo.snapshot(&path, &candidate)?;
            Ok(candidate)
        })();
        self.discard(&path);
        let candidate = match candidate {
            Ok(candidate) => candidate,
            Err(error) => {
                if INTERRUPTED.load(Ordering::Relaxed) {
                    return Err(error);
                }
                let blocker = action_blocker(&error);
                let prerequisite = blocker.is_some();
                let failures =
                    row["gate_failures"].as_i64().unwrap_or(0) + i64::from(!prerequisite);
                let blocked = prerequisite || failures >= self.settings.gate_limit;
                let message = format!("integration failed against {previous}: {error}");
                let notice = self.store.atomic(|| {
                    self.store.0.execute("UPDATE tasks SET state=?,gate_failures=?,message=?,retry_state=? WHERE run_id=? AND id=?",
                        params![if blocked {"blocked"} else {"pending"},failures,message,
                            blocked.then_some(if prerequisite {"passed"} else {"pending"}),self.id,task_id])?;
                    if blocked {
                        let blocker = blocker.unwrap_or_else(|| json!({"kind":"decision","recommendation":"Give the Builder one more attempt to fix the integration failure."}));
                        return Ok(Some(self.request(Some(task),if prerequisite {"integration"} else {"build"},
                            if prerequisite {&row["head"]} else {&Value::Null},&message,Some(&blocker))?));
                    }
                    if let Some(action) = &action {
                        self.store.transition(action,"superseded",None,Some("The check conditions changed."))?;
                    }
                    self.notice(Some(task),"event",json!({"situation":format!("The Builder will fix the integration failure. {message}")}),None)?;
                    Ok(None)
                })?;
                if let Some(notice) = notice {
                    self.notify(&notice)?;
                }
                return Ok(());
            }
        };
        self.store.0.execute(
            "INSERT INTO integrations VALUES (?,?,?,?)",
            params![self.id, task_id, previous, candidate],
        )?;
        self.reconcile()
    }

    fn report_progress(&self, situation: String) -> Result<()> {
        let last = self.store.one(
            "SELECT detail FROM notices WHERE run_id=? AND kind='progress' ORDER BY id DESC LIMIT 1",
            &[&self.id],
        )?;
        if let Some(last) = last {
            let detail = parse(&last["detail"])?;
            if detail["progress_key"]
                .as_str()
                .or(detail["situation"].as_str())
                == Some(&situation)
            {
                return Ok(());
            }
        }
        let notice = self.notice(
            None,
            "progress",
            json!({"situation":self.report_retries(situation.clone())?,"progress_key":situation}),
            None,
        )?;
        show(&notice)
    }

    fn report_retries(&self, mut situation: String) -> Result<String> {
        let retries: i64 = self.store.0.query_row(
            "SELECT COUNT(*) FROM notices WHERE run_id=?1 AND kind='event' AND id >
                (SELECT COALESCE(MAX(id),0) FROM notices WHERE run_id=?1 AND kind='progress')",
            params![self.id],
            |row| row.get(0),
        )?;
        if retries > 0 {
            situation.push_str(&format!(
                " {retries} rework round(s) recorded after review or integration checks."
            ));
        }
        Ok(situation)
    }

    fn delivery(&self, commit: &str) -> Result<Value> {
        let tasks: Vec<_> = array_or_empty(&self.plan["tasks"])
            .iter()
            .map(|task| string_or_empty(&task["id"]))
            .collect();
        let quality = self.store.one("SELECT request FROM attempts WHERE run_id=? AND role='quality_review' AND state='ok' ORDER BY rowid DESC LIMIT 1",
            &[&self.id])?.map(|row| parse(&row["request"])).transpose()?.unwrap_or(Value::Null);
        let quality_note =
            if quality["head"] == commit && quality["plan_revision"] == self.settings.revision {
                " Whole-branch review passed."
            } else {
                ""
            };
        let audit = self.store.one("SELECT request,result,state FROM attempts WHERE run_id=? AND role='quality_duplicates' ORDER BY rowid DESC LIMIT 1",
            &[&self.id])?;
        let duplicate_note = match audit {
            Some(row) if row["state"] == "warning" && parse(&row["request"])?["head"] == commit => {
                let result = parse(&row["result"])?;
                let groups = array_or_empty(&result["duplicates"]).len();
                if groups > 0 {
                    format!(" Warning: {groups} group(s) of duplicated Python functions (see status --json, role quality_duplicates).")
                } else {
                    format!(
                        " Warning: the Python duplicate check could not run ({}).",
                        string_or_empty(&result["error"])
                    )
                }
            }
            _ => String::new(),
        };
        let situation = self.report_retries(format!(
            "Integrated {}/{} tasks ({}). Branch af/{}, commit {commit}. Final checks passed ({}).{quality_note}{duplicate_note}",
            tasks.len(), tasks.len(), tasks.join(", "), self.id, crate::contract::count(array_or_empty(&self.plan["final_verify"]).len(), "command"),
        ))?;
        Ok(
            json!({"situation":situation,"response":"Review the result and decide whether to merge."}),
        )
    }

    fn final_steps(&self) -> Result<bool> {
        let commit = self.tip()?;
        let action = self.action(None, "final")?;
        let path = self.workspace("final", &id());
        self.repo.worktree(&path, &commit, None)?;
        let verified = (|| -> Result<()> {
            self.checks(
                array_or_empty(&self.plan["setup"]),
                &path,
                "final_setup",
                None,
            )?;
            self.checks(
                array_or_empty(&self.plan["final_verify"]),
                &path,
                "final",
                None,
            )?;
            crate::quality::verify(self, &path, &commit)?;
            self.repo.snapshot(&path, &commit)?;
            if self.repo.current(&self.reference)?.as_deref() != Some(&commit) {
                bail!("final verification no longer matches the delivery commit");
            }
            Ok(())
        })();
        self.discard(&path);
        if let Err(error) = verified {
            if INTERRUPTED.load(Ordering::Relaxed) {
                return Err(error);
            }
            let notice = self.store.atomic(|| {
                self.store.0.execute("UPDATE runs SET state='final_failed',message=? WHERE id=?",params![error.to_string(),self.id])?;
                if let Some(blocker) = action_blocker(&error) {
                    self.request(None,"final",&json!(commit),&error.to_string(),Some(&blocker))
                } else {
                    let blocker = if error.is::<DuplicatesFound>() {
                        json!({"kind":"decision","recommended_choice":"B",
                            "recommendation":"Approve a revised plan: add a task that merges the duplicates, add ignore_paths, or set quality.python_duplicates: warn.",
                            "alternative":"Re-run the final checks without changing the plan.",
                            "reason":"The Python duplicate gate blocks delivery; a re-run gives the same result."})
                    } else {
                        json!({"kind":"decision",
                            "recommendation":"Re-run the final checks after fixing the environment or tools.",
                            "alternative":"Approve a revised plan, for example with a fix-up task or changed final_verify, setup or quality settings.",
                            "reason":"Integrated tasks are kept; only the final checks failed."})
                    };
                    self.request(None,"final",&json!(commit),&format!("Final checks failed on {commit}. {error}"),Some(&blocker))
                }
            })?;
            self.notify(&notice)?;
            return Ok(false);
        }
        let (applied, notice) = self.store.atomic(|| {
            self.store.0.execute(
                "UPDATE runs SET state='done',message=NULL WHERE id=?",
                params![self.id],
            )?;
            let applied = action
                .as_ref()
                .map(|action| {
                    self.acknowledge(
                        action,
                        None,
                        &format!("Final checks unblocked on {commit}."),
                    )
                })
                .transpose()?;
            Ok((
                applied,
                self.notice(None, "delivery", self.delivery(&commit)?, None)?,
            ))
        })?;
        if let Some(applied) = applied {
            show(&applied)?;
        }
        show(&notice)?;
        match cleanup(self.repo, self.id, true) {
            Ok(summary) => println!("- Cleanup — {summary}"),
            Err(error) => eprintln!("agengo: cleanup after delivery failed: {error:#}"),
        }
        Ok(true)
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
                &json!({"kind":"delivery","run_id":self.id,"title":self.plan["goal"],"detail":self.delivery(&self.tip()?)?.to_string()}),
            )?;
            return Ok(true);
        }
        if self.run["state"] == "final_failed" {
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
            if blocked.is_some() {
                inbox::publish(self.store, self.id, &self.plan, false)?;
                return Ok(false);
            }
        }
        self.store.atomic(|| {
            self.store.0.execute("UPDATE attempts SET state='interrupted' WHERE run_id=? AND state='active'",params![self.id])?;
            self.store.0.execute("UPDATE tasks SET attempt=NULL,state=CASE state WHEN 'building' THEN 'pending' WHEN 'reviewing' THEN 'ready_review' END
                WHERE run_id=? AND state IN ('building','reviewing')",params![self.id])?;
            Ok(())
        })?;
        self.store.atomic(|| {
            for (task,row) in rows(self.store,self.id)? {
                if row["state"] != "blocked" || self.store.one(
                    "SELECT 1 FROM notices WHERE run_id=? AND task_id=? AND (state IN ('open','received') OR kind='incident')",
                    &[&self.id,&task])?.is_some() { continue; }
                let phase = if row["retry_state"] == "ready_review" {"review"} else {"build"};
                self.request(Some(find_task(&self.plan,&task)),phase,
                    if phase == "review" {&row["head"]} else {&Value::Null},
                    row["message"].as_str().unwrap_or("Task blocked."),None)?;
            }
            Ok(())
        })?;
        inbox::publish(self.store, self.id, &self.plan, false)?;
        if self.integrity.get().is_none() {
            let _ = self.integrity.set(Baseline::capture(self.repo)?);
        }
        let (send, receive) = mpsc::channel();
        let result = thread::scope(|scope| -> Result<bool> {
            let _cancel_workers = CancelAssignments;
            let mut active = BTreeMap::<String, Value>::new();
            let mut integrated = rows(self.store, self.id)?
                .values()
                .filter(|row| row["state"] == "integrated")
                .count();
            loop {
                if INTERRUPTED.load(Ordering::Relaxed) {
                    bail!("run interrupted");
                }
                for record in self.store.rows(&format!("{HANDOFFS} AND EXISTS(SELECT 1 FROM tasks t WHERE t.run_id=a.run_id
                    AND t.id=a.task_id AND t.attempt=a.id AND t.state='verifying') ORDER BY a.rowid"),&[&self.id])? {
                    self.finish_handoff(&record)?;
                }
                let held = holds(self.store, self.id)?;
                for (task_id, row) in rows(self.store, self.id)? {
                    if row["state"] == "passed" && !held.contains(&task_id) {
                        self.integrate(find_task(&self.plan, &task_id), &row)?;
                    }
                }
                let current = rows(self.store, self.id)?;
                let now_integrated = current
                    .values()
                    .filter(|row| row["state"] == "integrated")
                    .count();
                if now_integrated == current.len() {
                    return self.final_steps();
                }
                for (role, state) in [("review", "ready_review"), ("build", "pending")] {
                    for task in array_or_empty(&self.plan["tasks"]) {
                        if active.len() >= self.settings.jobs {
                            break;
                        }
                        let task_id = string_or_empty(&task["id"]);
                        if current[task_id]["state"] != state
                            || held.contains(task_id)
                            || array_or_empty(&task["depends"])
                                .iter()
                                .any(|dep| current[string_or_empty(dep)]["state"] != "integrated")
                            || active
                                .values()
                                .any(|job| overlaps(&task["owns"], &job["task"]["owns"]))
                        {
                            continue;
                        }
                        let request = match self.dispatch(task, &current, role) {
                            Ok(Some(request)) => request,
                            Ok(None) => continue,
                            Err(error) if error.is::<DependencyMissing>() => {
                                let notice = self.store.atomic(|| {
                                    self.store.0.execute("UPDATE tasks SET state='blocked',retry_state=?,message=? WHERE run_id=? AND id=?",
                                        params![state,error.to_string(),self.id,task_id])?;
                                    self.request(Some(task),role,if role == "review" {&current[task_id]["head"]} else {&Value::Null},
                                        &error.to_string(),Some(&json!({"kind":"decision","recommended_choice":"B",
                                        "recommendation":"Approve a revised plan whose dependencies match the integrated tasks.",
                                        "alternative":format!("Retry after checking branch af/{}.",self.id),
                                        "reason":"The task's starting commit lacks an integrated dependency."})))
                                })?;
                                self.notify(&notice)?;
                                continue;
                            }
                            Err(error) => return Err(error),
                        };
                        let key = string_or_empty(&request["attempt_id"]).to_owned();
                        active.insert(key.clone(), request.clone());
                        let sender = send.clone();
                        let (repo, settings, plan, profile) =
                            (self.repo, &self.settings, &self.plan, &self.profile);
                        scope.spawn(move || {
                            let started = Instant::now();
                            let (usage, reply) =
                                run_assignment(repo, settings, plan, profile, &request);
                            let _ = sender.send((key, started.elapsed(), usage, reply));
                        });
                    }
                }
                if active.is_empty() || now_integrated > integrated {
                    let latest = rows(self.store, self.id)?;
                    self.report_progress(progress(&self.plan, &latest, &held))?;
                    inbox::publish(self.store, self.id, &self.plan, true)?;
                }
                if active.is_empty() {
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

fn run_assignment(
    repo: &Repo,
    settings: &Settings,
    plan: &Value,
    profile: &Value,
    request: &Value,
) -> (Option<Value>, Result<AssignmentOutput>) {
    let mut usage = None;
    let result = prepare_and_invoke(repo, settings, plan, profile, request, &mut usage);
    (usage, result)
}

fn prepare_and_invoke(
    repo: &Repo,
    settings: &Settings,
    plan: &Value,
    profile: &Value,
    request: &Value,
    usage: &mut Option<Value>,
) -> Result<AssignmentOutput> {
    let path = Path::new(string_or_empty(&request["worktree"]));
    let start = string_or_empty(&request["head"]);
    let task = &request["task"];
    let timeout = settings.timeout;
    let is_build = request["role"] == "build";
    let worktree = request["builder_handoff"] == "worktree";
    let branch = if is_build {
        Some(format!(
            "af-work/{}/{}/{}",
            string_or_empty(&request["run_id"]),
            string_or_empty(&task["id"]),
            string_or_empty(&request["attempt_id"])
        ))
    } else {
        None
    };
    repo.worktree(path, start, branch.as_deref())?;
    for command in array_or_empty(&plan["setup"])
        .iter()
        .chain(array_or_empty(&task["setup"]))
    {
        checked(
            run(&mut argv(command, path)?, None, Some(timeout))?,
            "setup failed",
        )?;
        repo.snapshot(path, start)?;
    }
    let setup_artifacts = repo.untracked(path, false)?;
    let index = if worktree {
        handoff::prepare(repo, request, path)?;
        Some(repo.git_at(&["ls-files", "--stage", "-z"], path)?)
    } else {
        None
    };
    let invocation = invoke_measured(settings.agent.as_deref(), request, path, timeout, profile);
    *usage = invocation.usage;
    let output = invocation.reply?;
    if let Some(index) = index {
        if matches!(string_or_empty(&output["status"]), "ready" | "done")
            && repo.git_at(&["ls-files", "--stage", "-z"], path)? != index
        {
            bail!("builder changed the Git index during worktree handoff");
        }
    }
    Ok(AssignmentOutput {
        response: output,
        setup_artifacts,
    })
}
