use crate::failure::VerifyFailed;
use crate::{
    agent::{Assignment, Blocker, Outcome, Role, Status},
    context,
    contract::{count, string_or_empty},
    handoff,
    process::INTERRUPTED,
    store::{parse, HANDOFFS},
    verification,
};
use anyhow::{bail, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

use super::{action_blocker, incident_blocker, rows, AssignmentOutput, Engine};

impl<'a> Engine<'a> {
    pub(super) fn complete(
        &self,
        request: &Assignment,
        reply: Result<AssignmentOutput>,
    ) -> Result<()> {
        let task = &request.task;
        let task_id = task.id.as_str();
        let role = request.role;
        let key = request.attempt_id.as_str();
        let row = &rows(self.store, self.id)?[task_id];
        let worktree = &request.worktree;
        if row["attempt"] != key {
            self.discard(worktree);
            return Ok(());
        }
        let mut retry = match role {
            Role::Build => "pending",
            Role::Review => "ready_review",
        };
        let action = self.action(Some(task_id), role.as_str())?;
        let mut head = row["head"].clone();
        let mut base = row["review_base"].clone();
        let mut findings = (Vec::new(), Vec::new());
        let mut blocker = None;
        let mut captured = None;
        let mut overturned = false;
        let response = reply.and_then(
            |AssignmentOutput {
                 response: mut output,
                 setup_artifacts,
                 verification: report,
             }| {
                let outcome = Outcome::parse(&output, request)?;
                let status = outcome.status;
                let mut message = outcome.summary.clone();
                if status == Status::Blocked {
                    blocker = outcome.blocker;
                    return Ok(("blocked", message, output));
                }
                if request.is_worktree_build() && matches!(status, Status::Ready | Status::Done) {
                    captured = Some(handoff::capture(
                        self.repo,
                        request,
                        &outcome,
                        &setup_artifacts,
                    )?);
                    return Ok(("verifying", message, output));
                }
                let path = request.worktree.as_path();
                let actual = self.repo.clean_head(path, &setup_artifacts)?;
                if outcome.head.as_deref() != Some(actual.as_str()) {
                    bail!("agent result does not match worktree HEAD");
                }
                let state = if role == Role::Review {
                    if request.head != actual
                        || !matches!(status, Status::Pass | Status::ChangesRequested)
                    {
                        bail!("review must target the dispatched SHA and return a review verdict");
                    }
                    findings = context::changes(request, &outcome)?;
                    if let Some(report) = report {
                        let cleared = verification::apply(&mut findings.0, &report);
                        output["verification"] = report;
                        if cleared > 0 {
                            message = format!(
                                "{message} The verifier refuted {}.",
                                count(cleared, "blocking finding")
                            );
                            overturned = status == Status::ChangesRequested
                                && !context::blocks(request, &findings.0, &findings.1);
                        }
                    }
                    if status == Status::Pass || overturned {
                        "passed"
                    } else {
                        "pending"
                    }
                } else {
                    if status != Status::Done {
                        bail!("builder must return done or blocked");
                    }
                    let branch = format!("agengo-work/{}/{task_id}/{key}", self.id);
                    if self
                        .repo
                        .git_at(&["branch", "--show-current"], path)?
                        .trim()
                        != branch
                    {
                        bail!("builder changed its assigned branch");
                    }
                    if !self.repo.ancestor(&request.head, &actual)? {
                        bail!("builder HEAD no longer descends from its assigned starting commit");
                    }
                    let merge_base =
                        self.repo
                            .git(&["merge-base", &request.integration_sha, &actual])?;
                    let paths = handoff::scope(self.repo, merge_base.trim(), &actual, &task.owns)?;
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
                    if matches!(status, Status::Pass | Status::Done) || overturned {
                        let proof = parse(&action["checkpoint"])?;
                        if role == Role::Review && !proof["head"].is_null() && proof["head"] != head
                        {
                            bail!("action retry no longer targets the requested review commit");
                        }
                        self.checks(task.verify.iter(), path, "action_verify", Some(task_id))?;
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
            self.discard(worktree);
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
                        Blocker::decision("Ask the Builder to fix the failing checks.")
                            .alternative("Approve a revised plan if the verify commands are wrong.")
                    })
                });
                let mut output = json!({"error":format!("{error:#}")});
                if let Some(blocker) = &blocker {
                    output["blocker"] = json!(blocker);
                }
                ("blocked", format!("{error:#}"), output)
            }
        };
        // A review whose blocking findings were all refuted counts as a pass.
        let status = if overturned {
            "pass"
        } else {
            output["status"].as_str().unwrap_or("error")
        };
        let mut failures = row["review_failures"].as_i64().unwrap_or(0);
        if role == Role::Review && status == "changes_requested" {
            failures += 1;
            if failures >= self.settings.review_limit {
                state = "blocked";
                retry = "pending";
                message = format!("review limit reached: {message}");
                blocker = Some(Blocker::decision(
                    "Give the Builder one more attempt to address the review.",
                ));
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
        if role == Role::Review || state != "blocked" {
            self.discard(worktree);
        }
        if let Some(notice) = notice {
            self.notify(&notice)?;
        }
        Ok(())
    }
}
