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
use std::{collections::BTreeSet, sync::atomic::Ordering};

use super::{action_blocker, incident_blocker, rows, AssignmentOutput, Engine};

/// How an attempt was judged: the state the task moves to, the message to
/// record and the report.
type Judged = (&'static str, String, Value);

/// What is learned about an attempt while its reply is checked.
struct Verdict {
    head: Value,
    base: Value,
    /// Findings the review added and resolved.
    findings: (Vec<Value>, Vec<Value>),
    blocker: Option<Blocker>,
    /// The handoff record of a worktree build.
    captured: Option<Value>,
    /// The verifier refuted every blocking finding of a review.
    overturned: bool,
}

impl<'a> Engine<'a> {
    pub(super) fn complete(
        &self,
        request: &Assignment,
        reply: Result<AssignmentOutput>,
    ) -> Result<()> {
        let task_id = request.task.id.as_str();
        let key = request.attempt_id.as_str();
        let row = &rows(self.store, self.id)?[task_id];
        if row["attempt"] != key {
            self.discard(&request.worktree);
            return Ok(());
        }
        let action = self.action(Some(task_id), request.role.as_str())?;
        let mut verdict = Verdict {
            head: row["head"].clone(),
            base: row["review_base"].clone(),
            findings: (Vec::new(), Vec::new()),
            blocker: None,
            captured: None,
            overturned: false,
        };
        let response =
            reply.and_then(|output| self.judge(request, action.as_ref(), output, &mut verdict));
        if let Some(record) = verdict.captured.take() {
            return self.finish_capture(request, &record, response);
        }
        let judged = match response {
            Ok(judged) => judged,
            Err(error) => {
                if INTERRUPTED.load(Ordering::Relaxed) {
                    return Err(error);
                }
                blocked_by_error(row, &mut verdict, &error)
            }
        };
        self.record_attempt(request, row, action.as_ref(), verdict, judged)
    }

    /// Check an agent's reply against what the attempt was asked to do and
    /// say which state the task moves to.
    fn judge(
        &self,
        request: &Assignment,
        action: Option<&Value>,
        reply: AssignmentOutput,
        verdict: &mut Verdict,
    ) -> Result<Judged> {
        let AssignmentOutput {
            response: mut output,
            setup_artifacts,
            verification: report,
            prepare,
        } = reply;
        let outcome = Outcome::parse(&output, request)?;
        output["prepare"] = prepare;
        let status = outcome.status;
        let mut message = outcome.summary.clone();
        if status == Status::Blocked {
            verdict.blocker = outcome.blocker;
            return Ok(("blocked", message, output));
        }
        if request.is_worktree_build() && matches!(status, Status::Ready | Status::Done) {
            verdict.captured = Some(handoff::capture(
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
        let state = if request.role == Role::Review {
            let refuted = self.judge_review(request, &outcome, &actual, report, verdict)?;
            if let Some((report, cleared)) = refuted {
                output["verification"] = report;
                if cleared > 0 {
                    message = format!(
                        "{message} The verifier refuted {}.",
                        count(cleared, "blocking finding")
                    );
                }
            }
            if status == Status::Pass || verdict.overturned {
                "passed"
            } else {
                "pending"
            }
        } else {
            self.judge_build(request, &outcome, &actual, &setup_artifacts, verdict)?;
            "ready_review"
        };
        if let Some(action) = action {
            self.check_action(request, action, status, path, verdict)?;
        }
        Ok((state, message, output))
    }

    /// A review must target the dispatched commit and give a verdict. Its
    /// findings go into the verdict; when a verifier report refutes blocking
    /// ones the report is returned with how many it cleared.
    fn judge_review(
        &self,
        request: &Assignment,
        outcome: &Outcome,
        actual: &str,
        report: Option<Value>,
        verdict: &mut Verdict,
    ) -> Result<Option<(Value, usize)>> {
        let status = outcome.status;
        if request.head != actual || !matches!(status, Status::Pass | Status::ChangesRequested) {
            bail!("review must target the dispatched SHA and return a review verdict");
        }
        verdict.findings = context::changes(request, outcome)?;
        let Some(report) = report else {
            return Ok(None);
        };
        let cleared = verification::apply(&mut verdict.findings.0, &report);
        if cleared > 0 {
            verdict.overturned = status == Status::ChangesRequested
                && !context::blocks(request, &verdict.findings.0, &verdict.findings.1);
        }
        Ok(Some((report, cleared)))
    }

    /// A builder must have stayed on its branch, kept to its scope and left
    /// work that passes the task's own checks; its commit becomes the
    /// candidate for review.
    fn judge_build(
        &self,
        request: &Assignment,
        outcome: &Outcome,
        actual: &str,
        setup_artifacts: &BTreeSet<String>,
        verdict: &mut Verdict,
    ) -> Result<()> {
        let task = &request.task;
        if outcome.status != Status::Done {
            bail!("builder must return done or blocked");
        }
        let branch = format!("agengo-work/{}/{}/{}", self.id, task.id, request.attempt_id);
        let path = request.worktree.as_path();
        if self
            .repo
            .git_at(&["branch", "--show-current"], path)?
            .trim()
            != branch
        {
            bail!("builder changed its assigned branch");
        }
        if !self.repo.ancestor(&request.head, actual)? {
            bail!("builder HEAD no longer descends from its assigned starting commit");
        }
        let merge_base = self
            .repo
            .git(&["merge-base", &request.integration_sha, actual])?;
        let paths = handoff::scope(self.repo, merge_base.trim(), actual, &task.owns)?;
        if let Some(path) = paths.iter().find(|path| setup_artifacts.contains(*path)) {
            bail!("builder committed setup artifact {path:?}");
        }
        // Same gate as the worktree handoff: the reviewer only sees
        // commits that pass the task's own verification.
        self.verify_candidate(task, actual)?;
        verdict.head = json!(actual);
        verdict.base = json!(merge_base.trim());
        Ok(())
    }

    /// When an action asked for this retry, a passing result must still pass
    /// the task's checks, and a review must still target the commit asked for.
    fn check_action(
        &self,
        request: &Assignment,
        action: &Value,
        status: Status,
        path: &std::path::Path,
        verdict: &Verdict,
    ) -> Result<()> {
        if !(matches!(status, Status::Pass | Status::Done) || verdict.overturned) {
            return Ok(());
        }
        let proof = parse(&action["checkpoint"])?;
        if request.role == Role::Review && !proof["head"].is_null() && proof["head"] != verdict.head
        {
            bail!("action retry no longer targets the requested review commit");
        }
        self.verify_checks(
            request.task.verify.iter(),
            &self.setup_key(Some(&request.task)),
            // The person acted so that the checks can run again: run them.
            false,
            path,
            "action_verify",
            Some(request.task.id.as_str()),
        )
    }

    /// A worktree build: store its captured tree, then verify it and hand it
    /// on to review.
    fn finish_capture(
        &self,
        request: &Assignment,
        record: &Value,
        response: Result<Judged>,
    ) -> Result<()> {
        let key = request.attempt_id.as_str();
        let task_id = request.task.id.as_str();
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
        self.discard(&request.worktree);
        self.finish_handoff(&record)
    }

    /// Write down how the attempt ended, move the task, and tell the person
    /// when the task is blocked.
    /// How many reviews asked for changes on this task so far, in total and
    /// per plan revision, counted from the attempts (the task counter is
    /// clamped or reset when the task is reopened).
    fn review_history(&self, task_id: &str) -> Result<String> {
        let rows = self.store.rows(
            "SELECT json_extract(request,'$.plan_revision') AS revision, COUNT(*) AS rounds \
             FROM attempts WHERE run_id=? AND task_id=? AND role='review' AND state='changes_requested' \
             GROUP BY revision ORDER BY revision",
            &[&self.id, &task_id],
        )?;
        let total: i64 = rows
            .iter()
            .map(|row| row["rounds"].as_i64().unwrap_or(0))
            .sum();
        let per_plan: Vec<String> = rows
            .iter()
            .map(|row| format!("plan v{}: {}", row["revision"], row["rounds"]))
            .collect();
        Ok(format!(
            "{total} reviews have asked for changes in all; {}",
            per_plan.join(", ")
        ))
    }

    /// Blocking findings per acceptance criterion so far on a task (findings
    /// that were open or resolved, so a criterion that was fixed and flagged
    /// again counts twice).
    fn blocking_counts(&self, task_id: &str) -> Result<Vec<(String, i64)>> {
        Ok(self
            .store
            .rows(
                "SELECT json_extract(detail,'$.acceptance_id') AS criterion, COUNT(*) AS times \
                 FROM review_findings WHERE run_id=? AND task_id=? AND state IN ('open','resolved') \
                   AND COALESCE(json_extract(detail,'$.severity'),'high') IN ('critical','high') \
                 GROUP BY criterion",
                &[&self.id, &task_id],
            )?
            .iter()
            .map(|row| (string_or_empty(&row["criterion"]).to_owned(), row["times"].as_i64().unwrap_or(0)))
            .collect())
    }

    /// The acceptance criteria with an open blocking finding on a task: the
    /// ones a person may waive when the review is stuck.
    fn open_blocking_criteria(&self, task_id: &str) -> Result<Vec<String>> {
        Ok(self
            .store
            .rows(
                "SELECT DISTINCT json_extract(detail,'$.acceptance_id') AS criterion \
                 FROM review_findings WHERE run_id=? AND task_id=? AND state='open' \
                   AND COALESCE(json_extract(detail,'$.severity'),'high') IN ('critical','high') \
                 ORDER BY criterion",
                &[&self.id, &task_id],
            )?
            .iter()
            .map(|row| string_or_empty(&row["criterion"]).to_owned())
            .filter(|criterion| !criterion.is_empty())
            .collect())
    }

    /// A criterion that blocking findings have flagged at least twice,
    /// counting the findings of the review being recorded. The place does not
    /// matter: a finding that moves to another file is still the same
    /// criterion, and more attempts rarely settle it.
    fn repeated_criterion(
        &self,
        task_id: &str,
        additions: &[Value],
    ) -> Result<Option<(String, i64)>> {
        Ok(most_repeated(self.blocking_counts(task_id)?, additions))
    }

    /// The decision card's reason for a criterion that came back. When the
    /// task's own checks pass on the reviewed commit, it says so: the checks
    /// may not measure what the criterion says.
    fn repeated_finding(&self, task_id: &str, request: &Assignment) -> Result<Option<String>> {
        let Some((criterion, times)) = most_repeated(self.blocking_counts(task_id)?, &[]) else {
            return Ok(None);
        };
        let mut reason = format!(
            "{criterion} was flagged as blocking {times} times; another attempt is likely to repeat it, so revise the plan or how it is measured."
        );
        let checks = context::host_checks(self.store, self.id, &request.task, &request.head)?;
        if !checks.is_empty() && checks.iter().all(|check| check["exit"] == 0) {
            reason.push_str(" The task's own checks pass on this commit, so they may not measure this criterion.");
        }
        Ok(Some(reason))
    }

    fn record_attempt(
        &self,
        request: &Assignment,
        row: &Value,
        action: Option<&Value>,
        verdict: Verdict,
        judged: Judged,
    ) -> Result<()> {
        let task = &request.task;
        let task_id = task.id.as_str();
        let role = request.role;
        let key = request.attempt_id.as_str();
        let (mut state, mut message, output) = judged;
        let Verdict {
            head,
            base,
            findings,
            mut blocker,
            overturned,
            ..
        } = verdict;
        let mut retry = match role {
            Role::Build => "pending",
            Role::Review => "ready_review",
        };
        // A review whose blocking findings were all refuted counts as a pass.
        let status = if overturned {
            "pass"
        } else {
            output["status"].as_str().unwrap_or("error")
        };
        let mut failures = row["review_failures"].as_i64().unwrap_or(0);
        if role == Role::Review && status == "changes_requested" {
            // Only a defect in the product uses the review budget: when the
            // Reviewer says the check, the requirement or the machine is at
            // fault, another build attempt cannot help, so the person decides.
            let off_product = off_product_cause(&findings.0);
            if off_product.is_none() {
                failures += 1;
            }
            // The same criterion blocked a second time: stop before the limit
            // and ask, because another attempt on the same measure rarely helps.
            let repeated = self.repeated_criterion(task_id, &findings.0)?;
            if off_product.is_some() || failures >= self.settings.review_limit || repeated.is_some()
            {
                state = "blocked";
                retry = "pending";
                message = if let Some((criterion, cause)) = &off_product {
                    format!("the Reviewer judged the cause of {criterion} to be {cause}: {message}")
                } else if failures >= self.settings.review_limit {
                    format!("review limit reached: {message}")
                } else {
                    format!("the same criterion was blocked again: {message}")
                };
                let blocker_text = "Give the Builder one more attempt to address the review.";
                blocker = Some(match off_product {
                    Some((criterion, cause)) => Blocker::decision(blocker_text)
                        .recommend_b()
                        .reason(format!(
                            "{criterion}: the cause is {cause}, which another build attempt does not address; revise the plan or how it is measured."
                        )),
                    None => Blocker::decision(blocker_text),
                });
            }
        }
        let notice = self.store.atomic(|| {
            context::save(self.store,request,findings.0,findings.1)?;
            self.result(key,status,&output)?;
            // The counters only hold the rounds since the task last reopened, so
            // the card also states the whole history for the person deciding.
            let at_limit = role == Role::Review && blocker.is_some() && status == "changes_requested";
            let message = if at_limit {
                format!("{message} ({})", self.review_history(task_id)?)
            } else {
                message.clone()
            };
            // The same criterion flagged at the same place again and again
            // means more attempts will not help: point to the plan instead.
            let blocker = match (at_limit, blocker.clone()) {
                (true, Some(blocker)) => Some(match self.repeated_finding(task_id, request)? {
                    Some(repeat) => {
                        let reason = match blocker.reason.as_deref() {
                            Some(cause) => format!("{cause} {repeat}"),
                            None => repeat,
                        };
                        blocker.recommend_b().reason(reason)
                    }
                    None => blocker,
                }
                .waivable(self.open_blocking_criteria(task_id)?)),
                (_, blocker) => blocker,
            };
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
                if let Some(action) = action {
                    self.store.transition(action,"superseded",None,Some("The Reviewer requested changes."))?;
                }
                self.notice(Some(task),"event",json!({"situation":format!("The Reviewer requested changes. The Builder will address them within the approved scope. {message}")}),None)?;
                return Ok(None);
            }
            action.map(|action| self.acknowledge(action,Some(task),
                &format!("Unblocked {task_id}. Checks passed on {}.",string_or_empty(&head)))).transpose()
        })?;
        // Keep a blocked builder's worktree for inspection; `clean` or the
        // delivery removes it later.
        if role == Role::Review || state != "blocked" {
            self.discard(&request.worktree);
        }
        if let Some(notice) = notice {
            self.notify(&notice)?;
        }
        Ok(())
    }
}

/// The first blocking finding whose cause is not a defect in the product, as
/// (criterion, cause).
fn off_product_cause(additions: &[Value]) -> Option<(String, String)> {
    additions
        .iter()
        .filter(|finding| context::is_blocking(finding))
        .find_map(|finding| {
            let cause = string_or_empty(&finding["cause"]);
            (!cause.is_empty() && cause != "product").then(|| {
                (
                    string_or_empty(&finding["acceptance_id"]).to_owned(),
                    cause.to_owned(),
                )
            })
        })
}

/// The criterion with the most blocking findings, when it has at least two:
/// the counts already recorded plus the blocking findings being added.
fn most_repeated(existing: Vec<(String, i64)>, additions: &[Value]) -> Option<(String, i64)> {
    let mut counts: std::collections::BTreeMap<String, i64> = existing.into_iter().collect();
    for finding in additions
        .iter()
        .filter(|finding| context::is_blocking(finding))
    {
        *counts
            .entry(string_or_empty(&finding["acceptance_id"]).to_owned())
            .or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, times)| *times >= 2)
        .max_by_key(|(_, times)| *times)
}

/// The attempt failed a check: the task is blocked, and nothing the attempt
/// said about the commit or its findings is kept.
fn blocked_by_error(row: &Value, verdict: &mut Verdict, error: &anyhow::Error) -> Judged {
    verdict.head = row["head"].clone();
    verdict.base = row["review_base"].clone();
    verdict.findings = (Vec::new(), Vec::new());
    verdict.blocker = action_blocker(error).or_else(|| {
        error.downcast_ref::<VerifyFailed>().map(|_| {
            Blocker::decision("Ask the Builder to fix the failing checks.")
                .alternative("Approve a revised plan if the verify commands are wrong.")
        })
    });
    let mut output = json!({"error":format!("{error:#}")});
    if let Some(blocker) = &verdict.blocker {
        output["blocker"] = json!(blocker);
    }
    ("blocked", format!("{error:#}"), output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_blocking_finding_with_another_cause_stops_the_builder() {
        let finding = |severity: &str, cause: &str| json!({"acceptance_id":"AC-2","severity":severity,"cause":cause});
        assert_eq!(off_product_cause(&[finding("high", "product")]), None);
        assert_eq!(off_product_cause(&[finding("low", "measure_wrong")]), None);
        assert_eq!(
            off_product_cause(&[finding("high", "product"), finding("critical", "env")]),
            Some(("AC-2".into(), "env".into()))
        );
        // A stored finding without a cause is a product defect.
        assert_eq!(
            off_product_cause(&[json!({"acceptance_id":"AC-1","severity":"high"})]),
            None
        );
    }

    #[test]
    fn a_criterion_blocked_twice_stops_even_at_different_places() {
        let new = |place: &str| json!({"acceptance_id":"AC-1","severity":"high","location":place});
        assert_eq!(most_repeated(vec![], &[new("a.txt")]), None);
        assert_eq!(
            most_repeated(vec![("AC-1".into(), 1)], &[new("b.txt")]),
            Some(("AC-1".into(), 2))
        );
        // A low finding is advisory and a refuted one no longer blocks.
        let low = json!({"acceptance_id":"AC-1","severity":"low"});
        let refuted = json!({"acceptance_id":"AC-1","severity":"high","refuted":true});
        assert_eq!(
            most_repeated(vec![("AC-1".into(), 1)], &[low, refuted]),
            None
        );
        // Different criteria do not add up.
        assert_eq!(
            most_repeated(
                vec![("AC-1".into(), 1)],
                &[json!({"acceptance_id":"AC-2","severity":"high"})]
            ),
            None
        );
    }
}
