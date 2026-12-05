//! Typed agent assignments (requests) and outcomes (replies).
//!
//! An `Assignment` is what agengo sends to a Builder or Reviewer; it is also
//! stored with each attempt and read back on resume. An `Outcome` is what the
//! agent returns. Replies come from outside agengo (a model or a custom
//! adapter), so `Outcome::parse` checks field types and values at the
//! boundary and names the field that is wrong, instead of letting a missing
//! or misspelled field travel through the engine as `null`.
//!
//! Unknown reply fields are ignored, so adapters may add their own data.

use crate::{
    contract::text,
    plan::{Plan, Task},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Build,
    Review,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Build => "build",
            Role::Review => "review",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Handoff {
    Commit,
    Worktree,
}

/// A build or review request. Field names and JSON layout follow
/// `specs/request.schema.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assignment {
    pub schema_version: u32,
    pub message_id: String,
    pub attempt_id: String,
    pub plan_revision: i64,
    pub role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_scope: Option<String>,
    pub run_id: String,
    pub task: Task,
    pub project_goal: String,
    #[serde(default)]
    pub feedback: Option<String>,
    pub integration_sha: String,
    pub head: String,
    #[serde(default)]
    pub base: Option<String>,
    pub worktree: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builder_handoff: Option<Handoff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_parent: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub relationships: Value,
    #[serde(default)]
    pub decisions: Value,
    #[serde(default)]
    pub context: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_request_id: Option<i64>,
}

impl Assignment {
    /// A request with the fields every role shares; callers fill in the rest.
    // Each argument is a required request field with no sensible default.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        attempt: &str,
        revision: i64,
        role: Role,
        run: &str,
        plan: &Plan,
        task: &Task,
        head: &str,
        worktree: PathBuf,
    ) -> Self {
        Self {
            schema_version: 1,
            message_id: attempt.into(),
            attempt_id: attempt.into(),
            plan_revision: revision,
            role,
            review_scope: None,
            run_id: run.into(),
            task: task.clone(),
            project_goal: plan.goal.clone(),
            feedback: None,
            integration_sha: head.into(),
            head: head.into(),
            base: None,
            worktree,
            builder_handoff: None,
            branch: None,
            merge_parent: None,
            relationships: Value::Null,
            decisions: Value::Array(Vec::new()),
            context: Value::Null,
            human_request_id: None,
        }
    }

    /// Read a request stored with an attempt.
    pub fn from_value(value: &Value) -> Result<Self> {
        Self::deserialize(value).context("stored assignment does not match the request format")
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("an assignment always serializes to JSON")
    }

    pub fn is_worktree_build(&self) -> bool {
        self.role == Role::Build && self.builder_handoff == Some(Handoff::Worktree)
    }

    /// Ids of the open findings and acceptance criteria sent to a Reviewer.
    pub fn context_ids(&self, key: &str) -> Vec<&str> {
        self.context[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["id"].as_str())
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ready,
    Done,
    Blocked,
    Pass,
    ChangesRequested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockerKind {
    Action,
    Decision,
    Information,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Choice {
    A,
    B,
}

/// Why a task cannot continue without a person, and what to offer them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blocker {
    pub kind: BlockerKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_choice: Option<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternative: Option<String>,
    /// Set by agengo, never read from an agent's reply: this request asks
    /// what to do about a technical failure, not about the work itself.
    #[serde(skip)]
    pub incident: bool,
    /// Set by agengo: the acceptance criteria the person may waive (accept as
    /// not met) when answering this request. Empty when none may be.
    #[serde(skip)]
    pub criteria: Vec<String>,
}

impl Blocker {
    pub fn decision(recommendation: impl Into<String>) -> Self {
        Self {
            kind: BlockerKind::Decision,
            recommendation: Some(recommendation.into()),
            reason: None,
            recommended_choice: None,
            alternative: None,
            incident: false,
            criteria: Vec::new(),
        }
    }
    pub fn action(recommendation: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            kind: BlockerKind::Action,
            recommendation: Some(recommendation.into()),
            reason: Some(reason.into()),
            recommended_choice: None,
            alternative: None,
            incident: false,
            criteria: Vec::new(),
        }
    }
    /// Offer the person a waiver of these criteria (choice C).
    pub fn waivable(mut self, criteria: Vec<String>) -> Self {
        self.criteria = criteria;
        self
    }
    pub fn alternative(mut self, alternative: impl Into<String>) -> Self {
        self.alternative = Some(alternative.into());
        self
    }
    pub fn reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }
    /// Mark this as the request for a technical failure.
    pub fn incident(mut self) -> Self {
        self.incident = true;
        self
    }
    pub fn recommend_b(mut self) -> Self {
        self.recommended_choice = Some(Choice::B);
        self
    }
}

/// How serious a review finding is. Only `Critical` and `High` block a review;
/// `Medium` and `Low` are recorded as advisory and never sent back to the
/// Builder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    /// Also assumed when an adapter omits the field, as adapters written
    /// before severities existed do; their findings blocked, as these do.
    #[default]
    High,
    Medium,
    Low,
}

impl Severity {
    pub fn is_blocking(self) -> bool {
        matches!(self, Self::Critical | Self::High)
    }
}

/// Why a blocking finding exists, as the Reviewer judges it. Only `Product`
/// is something the Builder can fix by changing the product; the others point
/// at the plan, the check or the machine, so another build attempt does not
/// address them. Assumed `Product` when an adapter omits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// The product does not meet the criterion.
    #[default]
    Product,
    /// The check does not measure what the criterion says.
    MeasureWrong,
    /// The criterion or the requirement behind it is wrong or contradicts another.
    RequirementWrong,
    /// The criterion cannot be met in the environment the run has.
    Infeasible,
    /// The machine failed (browser, network, sandbox), not the work.
    Env,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Finding {
    pub acceptance_id: String,
    #[serde(default)]
    pub severity: Severity,
    #[serde(default)]
    pub cause: Cause,
    pub location: String,
    pub evidence: String,
    pub required_outcome: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolutionStatus {
    Open,
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Resolution {
    pub id: String,
    pub status: ResolutionStatus,
    pub evidence: String,
}

/// An agent's reply, following `specs/outcome.schema.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Outcome {
    pub status: Status,
    #[serde(default)]
    pub head: Option<String>,
    pub summary: String,
    #[serde(default)]
    pub blocker: Option<Blocker>,
    /// `None` when the reply omits the field, which a Reviewer may do when
    /// it only resolves findings.
    #[serde(default)]
    pub findings: Option<Vec<Finding>>,
    #[serde(default)]
    pub finding_resolutions: Vec<Resolution>,
    #[serde(default)]
    pub resolved_conflicts: Vec<String>,
    // Optional echoes of the request; when present they must match it.
    #[serde(default)]
    in_reply_to: Option<Value>,
    #[serde(default)]
    attempt_id: Option<Value>,
    #[serde(default)]
    run_id: Option<Value>,
    #[serde(default)]
    plan_revision: Option<Value>,
    #[serde(default)]
    task_id: Option<Value>,
}

impl Outcome {
    /// Check an agent reply against the format and the request it answers.
    pub fn parse(reply: &Value, request: &Assignment) -> Result<Self> {
        let outcome = Self::deserialize(reply)
            .map_err(|error| anyhow::anyhow!("invalid agent reply: {error}"))?;
        text(&Value::String(outcome.summary.clone()), "agent summary")?;
        let attempt = Value::String(request.attempt_id.clone());
        for (echo, expected) in [
            (&outcome.in_reply_to, attempt.clone()),
            (&outcome.attempt_id, attempt),
            (&outcome.run_id, Value::String(request.run_id.clone())),
            (&outcome.plan_revision, Value::from(request.plan_revision)),
            (&outcome.task_id, Value::String(request.task.id.clone())),
        ] {
            if echo.as_ref().is_some_and(|value| *value != expected) {
                bail!("agent reply belongs to a different assignment");
            }
        }
        Ok(outcome)
    }

    pub fn findings(&self) -> &[Finding] {
        self.findings.as_deref().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::validate_plan;
    use serde_json::json;

    fn assignment() -> Result<Assignment> {
        let plan = Plan::from_value(validate_plan(json!({
            "goal": "Ship", "final_verify": [["true"]],
            "tasks": [{"id": "a", "goal": "Build A", "owns": ["a"], "acceptance": ["Done"], "verify": [["true"]]}]
        }))?)?;
        let mut request = Assignment::new(
            "att-1",
            2,
            Role::Review,
            "run",
            &plan,
            plan.task("a")?,
            "abc",
            PathBuf::from("/tmp/w"),
        );
        request.base = Some("base".into());
        Ok(request)
    }

    #[test]
    fn assignments_round_trip_through_storage() -> Result<()> {
        let request = assignment()?;
        let stored = request.to_value();
        assert_eq!(stored["role"], "review");
        assert_eq!(stored["feedback"], Value::Null);
        assert!(stored.get("builder_handoff").is_none());
        assert_eq!(Assignment::from_value(&stored)?.to_value(), stored);
        Ok(())
    }

    #[test]
    fn requests_stored_by_earlier_versions_are_read() -> Result<()> {
        // Shape written by agengo 0.3 for a worktree build.
        let stored = json!({"schema_version":1,"message_id":"m","attempt_id":"m","plan_revision":1,
            "role":"build","run_id":"demo","project_goal":"Ship","feedback":null,
            "integration_sha":"t","head":"h","base":"t","worktree":"/w/build/m",
            "builder_handoff":"worktree","branch":"agengo-work/demo/a/m","merge_parent":"t",
            "task":{"id":"a","goal":"A","depends":[],"owns":["a"],"acceptance":["Done"],"setup":[],"verify":[["true"]]},
            "relationships":{"depends_on":[]},"decisions":[{"id":1,"note":"n"}],
            "context":{"acceptance":[{"id":"AC-1","text":"Done"}],"open_findings":[]},"human_request_id":3});
        let request = Assignment::from_value(&stored)?;
        assert!(request.is_worktree_build());
        assert_eq!(request.merge_parent.as_deref(), Some("t"));
        assert_eq!(request.context_ids("acceptance"), ["AC-1"]);
        assert_eq!(request.to_value(), stored);
        Ok(())
    }

    #[test]
    fn replies_are_checked_at_the_boundary() -> Result<()> {
        let request = assignment()?;
        let outcome = Outcome::parse(
            &json!({"status":"changes_requested","head":"abc","summary":"Needs work","attempt_id":"att-1",
                "findings":[{"acceptance_id":"AC-1","location":"a","evidence":"e","required_outcome":"r"}],
                "blocker":null,"extra":"ignored"}),
            &request,
        )?;
        assert_eq!(outcome.status, Status::ChangesRequested);
        assert_eq!(outcome.findings().len(), 1);
        assert_eq!(outcome.findings()[0].severity, Severity::High);
        assert_eq!(
            outcome.findings()[0].cause,
            Cause::Product,
            "assumed when omitted"
        );
        assert!(outcome.finding_resolutions.is_empty());

        let error = |reply: Value| Outcome::parse(&reply, &request).unwrap_err().to_string();
        assert!(error(json!({"status":"finished","summary":"x"}))
            .contains("unknown variant `finished`"));
        assert!(error(json!({"status":"pass"})).contains("summary"));
        assert!(error(json!({"status":"pass","summary":"  "})).contains("agent summary"));
        assert!(error(json!({"status":"pass","summary":"x","findings":{}}))
            .contains("invalid agent reply"));
        assert!(error(
            json!({"status":"pass","summary":"x","findings":[{"acceptance_id":"AC-1",
            "severity":"blocker","location":"a","evidence":"e","required_outcome":"r"}]})
        )
        .contains("unknown variant `blocker`"));
        assert!(
            error(json!({"status":"blocked","summary":"x","blocker":{"kind":"maybe"}}))
                .contains("unknown variant")
        );
        assert!(
            error(json!({"status":"pass","summary":"x","run_id":"other"}))
                .contains("different assignment")
        );
        assert!(
            error(json!({"status":"pass","summary":"x","plan_revision":1}))
                .contains("different assignment")
        );
        Ok(())
    }
}
