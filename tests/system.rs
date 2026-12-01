mod support;

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{fs, os::unix::fs::PermissionsExt};
use support::{plan, task, RepoFixture};

type SystemCase = (&'static str, fn() -> Result<()>);

fn main() -> Result<()> {
    if support::is_adapter() {
        return support::adapter();
    }

    let cases: &[SystemCase] = &[
        ("plan_rejects_unknown_fields", plan_rejects_unknown_fields),
        ("approval_blocks_dispatch", approval_blocks_dispatch),
        (
            "delivery_records_dependency_and_review_sha",
            delivery_records_dependency_and_review_sha,
        ),
        ("builder_scope_is_enforced", builder_scope_is_enforced),
        (
            "review_must_attest_candidate_sha",
            review_must_attest_candidate_sha,
        ),
        (
            "paused_handoff_resumes_same_candidate",
            paused_handoff_resumes_same_candidate,
        ),
        (
            "duplicate_gate_prevents_delivery",
            duplicate_gate_prevents_delivery,
        ),
    ];
    for (name, verify) in cases {
        verify().with_context(|| format!("system test {name} failed"))?;
        println!("test {name} ... ok");
    }
    println!("{} system tests passed", cases.len());
    Ok(())
}

fn plan_rejects_unknown_fields() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![task("a", "out/a.txt", &[])]);
    document["integration_verfy"] = json!([["false"]]);

    let error = repo.start(&document, 1, &[])?;
    assert!(
        error.contains("unknown field") && error.contains("integration_verfy"),
        "{error}"
    );
    assert!(!repo.path("repo/.git/agent-flow/state.sqlite3").exists());
    Ok(())
}

fn approval_blocks_dispatch() -> Result<()> {
    let repo = RepoFixture::new("")?;
    repo.start(
        &plan(vec![task("a", "out/a.txt", &[])]),
        2,
        &["--await-approval"],
    )?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "awaiting_approval");
    assert_eq!(status["attempts"], json!([]));
    assert_eq!(status["branch_tip"], Value::Null);
    let inbox: Value = serde_json::from_str(&repo.cli(0, &["inbox", "demo", "--json"])?)?;
    let code = inbox["immediate"][0]["code"]
        .as_str()
        .context("approval request missing")?;
    repo.cli(0, &["respond", "demo", code, "--choice", "approve"])?;
    repo.cli(0, &["resume", "demo"])?;
    assert_eq!(repo.status()?["run"]["state"], "done");
    Ok(())
}

fn delivery_records_dependency_and_review_sha() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let base = repo.git(&["rev-parse", "main"])?;
    let mut document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &["a"]),
    ]);
    document["final_verify"] = json!([["test", "-s", "out/a.txt"], ["test", "-s", "out/b.txt"]]);
    repo.start(&document, 0, &["--jobs", "2"])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["branch_tip"], repo.git(&["rev-parse", "af/demo"])?);
    assert_eq!(repo.git(&["rev-parse", "main"])?, base);
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", "af/demo"])?,
        "out/a.txt\nout/b.txt"
    );

    let attempts = status["attempts"].as_array().context("missing attempts")?;
    let handoffs = status["build_handoffs"]
        .as_array()
        .context("missing handoffs")?;
    for handoff in handoffs {
        let review = attempts
            .iter()
            .find(|attempt| attempt["task_id"] == handoff["task_id"] && attempt["role"] == "review")
            .context("missing review")?;
        assert_eq!(review["request"]["head"], handoff["candidate"]);
        assert_eq!(handoff["state"], "accepted");
    }
    let build = attempts
        .iter()
        .find(|attempt| attempt["task_id"] == "b" && attempt["role"] == "build")
        .context("missing build for b")?;
    let dependency = &build["request"]["relationships"]["depends_on"][0];
    assert_eq!(dependency["task_id"], "a");
    assert_eq!(dependency["state"], "integrated");
    assert!(dependency["verified_ancestor_sha"].is_string());
    ensure!(
        attempts
            .iter()
            .all(|attempt| attempt["duration_ms"].is_u64()),
        "completed attempts should carry timing"
    );
    Ok(())
}

fn builder_scope_is_enforced() -> Result<()> {
    let repo = RepoFixture::new("out-of-scope")?;
    let base = repo.git(&["rev-parse", "main"])?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;

    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked");
    assert!(status["tasks"][0]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("outside owns"));
    assert_eq!(status["build_handoffs"], json!([]));
    assert_eq!(status["branch_tip"], base);
    Ok(())
}

fn review_must_attest_candidate_sha() -> Result<()> {
    let repo = RepoFixture::new("wrong-review-sha")?;
    let base = repo.git(&["rev-parse", "main"])?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;

    let status = repo.status()?;
    assert_eq!(status["build_handoffs"][0]["state"], "accepted");
    assert_eq!(status["tasks"][0]["state"], "blocked");
    assert!(status["tasks"][0]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("does not match worktree HEAD"));
    assert_eq!(status["branch_tip"], base);
    Ok(())
}

fn paused_handoff_resumes_same_candidate() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let checker = repo.path("verify-output");
    let mut item = task("a", "out/a.txt", &[]);
    item["verify"] = json!([[checker]]);
    repo.start(&plan(vec![item]), 2, &[])?;

    let before = repo.status()?;
    let candidate = &before["build_handoffs"][0]["candidate"];
    let code = before["requests"][0]["code"]
        .as_str()
        .context("missing action request")?;
    assert!(candidate.is_string());
    assert_eq!(before["requests"][0]["checkpoint"]["phase"], "build_verify");
    assert_eq!(before["requests"][0]["checkpoint"]["head"], *candidate);
    fs::write(&checker, "#!/bin/sh\ntest -s out/a.txt\n")?;
    fs::set_permissions(&checker, fs::Permissions::from_mode(0o755))?;
    repo.cli(0, &["respond", "demo", code, "--note", "Verifier ready"])?;
    repo.cli(0, &["pause", "demo", "--task", "a"])?;
    repo.cli(2, &["resume", "demo"])?;
    assert_eq!(repo.status()?["attempts"], before["attempts"]);
    repo.cli(0, &["resume", "demo", "--task", "a"])?;
    repo.cli(0, &["resume", "demo"])?;

    let after = repo.status()?;
    assert_eq!(after["run"]["state"], "done");
    assert_eq!(after["build_handoffs"][0]["candidate"], *candidate);
    assert_eq!(after["requests"][0]["state"], "resolved");
    let attempts = after["attempts"].as_array().context("missing attempts")?;
    assert_eq!(
        attempts
            .iter()
            .filter(|attempt| attempt["role"] == "build")
            .count(),
        1
    );
    Ok(())
}

fn duplicate_gate_prevents_delivery() -> Result<()> {
    let repo = RepoFixture::new("python-duplicates")?;
    repo.start(
        &plan(vec![task("a", "out/a.py", &[]), task("b", "out/b.py", &[])]),
        2,
        &[],
    )?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "final_failed");
    assert_eq!(status["tasks"][0]["state"], "integrated");
    assert_eq!(status["tasks"][1]["state"], "integrated");
    let attempts = status["attempts"].as_array().context("missing attempts")?;
    let audit = attempts
        .iter()
        .find(|attempt| attempt["role"] == "quality_duplicates")
        .context("missing duplicate audit")?;
    assert_eq!(audit["state"], "failed");
    assert_eq!(
        audit["result"]["duplicates"][0]["locations"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    Ok(())
}
