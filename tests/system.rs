mod support;

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{env, fs};
use support::{plan, task, RepoFixture};

type SystemCase = (&'static str, fn() -> Result<()>);

fn main() -> Result<()> {
    if support::is_adapter() {
        return support::adapter();
    }

    let cases: &[SystemCase] = &[
        (
            "undriven_run_shows_resume_hint",
            undriven_run_shows_resume_hint,
        ),
        (
            "a_verify_that_runs_out_of_time_asks_the_person_not_the_builder",
            a_verify_that_runs_out_of_time_asks_the_person_not_the_builder,
        ),
        (
            "resume_after_a_kill_during_review_reviews_the_same_commit",
            resume_after_a_kill_during_review_reviews_the_same_commit,
        ),
        ("plan_rejects_unknown_fields", plan_rejects_unknown_fields),
        #[cfg(unix)]
        (
            "resume_stops_the_agent_a_killed_coordinator_left_running",
            resume_stops_the_agent_a_killed_coordinator_left_running,
        ),
        #[cfg(windows)]
        (
            "a_killed_coordinator_takes_its_agent_with_it_on_windows",
            a_killed_coordinator_takes_its_agent_with_it_on_windows,
        ),
        #[cfg(unix)]
        (
            "terminate_and_hangup_stop_the_agent_and_the_run_resumes",
            terminate_and_hangup_stop_the_agent_and_the_run_resumes,
        ),
        (
            "whole_branch_review_is_recorded_when_asked_for",
            whole_branch_review_is_recorded_when_asked_for,
        ),
        (
            "scheduler_respects_dependencies_and_owns_with_two_jobs",
            scheduler_respects_dependencies_and_owns_with_two_jobs,
        ),
        (
            "strict_sandbox_refuses_before_any_agent_starts",
            strict_sandbox_refuses_before_any_agent_starts,
        ),
        (
            "a_check_that_passed_on_the_same_files_is_not_run_again",
            a_check_that_passed_on_the_same_files_is_not_run_again,
        ),
        (
            "setup_is_skipped_when_every_check_was_reused",
            setup_is_skipped_when_every_check_was_reused,
        ),
        (
            "a_check_runs_again_when_integration_changes_the_files",
            a_check_runs_again_when_integration_changes_the_files,
        ),
        ("approval_blocks_dispatch", approval_blocks_dispatch),
        (
            "delivery_records_dependency_and_review_sha",
            delivery_records_dependency_and_review_sha,
        ),
        ("builder_scope_is_enforced", builder_scope_is_enforced),
        (
            "a_rate_limited_agent_is_retried_without_asking_the_person",
            a_rate_limited_agent_is_retried_without_asking_the_person,
        ),
        (
            "retry_incidents_answers_only_technical_failures",
            retry_incidents_answers_only_technical_failures,
        ),
        (
            "agent_attempts_record_how_long_their_worktree_took",
            agent_attempts_record_how_long_their_worktree_took,
        ),
        #[cfg(unix)]
        (
            "a_link_that_leaves_the_repository_is_rejected",
            a_link_that_leaves_the_repository_is_rejected,
        ),
        (
            "build_artifacts_do_not_block_delivery",
            build_artifacts_do_not_block_delivery,
        ),
        ("planted_git_hook_blocks_run", planted_git_hook_blocks_run),
        (
            "legacy_build_refs_are_migrated",
            legacy_build_refs_are_migrated,
        ),
        (
            "legacy_state_directory_is_moved",
            legacy_state_directory_is_moved,
        ),
        (
            "review_must_attest_candidate_sha",
            review_must_attest_candidate_sha,
        ),
        (
            "paused_handoff_resumes_same_candidate",
            paused_handoff_resumes_same_candidate,
        ),
        (
            "duplicate_gate_warns_by_default",
            duplicate_gate_warns_by_default,
        ),
        (
            "duplicate_gate_blocks_at_integration",
            duplicate_gate_blocks_at_integration,
        ),
        (
            "commit_mode_delivers_and_cleans_up",
            commit_mode_delivers_and_cleans_up,
        ),
        (
            "commit_mode_verifies_before_review",
            commit_mode_verifies_before_review,
        ),
        ("review_findings_round_trip", review_findings_round_trip),
        (
            "reliability_metrics_count_review_rounds",
            reliability_metrics_count_review_rounds,
        ),
        (
            "refuted_findings_let_the_review_pass",
            refuted_findings_let_the_review_pass,
        ),
        (
            "one_more_attempt_grants_exactly_one_review",
            one_more_attempt_grants_exactly_one_review,
        ),
        (
            "a_waiver_accepts_a_criterion_and_the_task_is_reviewed_again",
            a_waiver_accepts_a_criterion_and_the_task_is_reviewed_again,
        ),
        (
            "a_stuck_task_does_not_stop_the_independent_ones",
            a_stuck_task_does_not_stop_the_independent_ones,
        ),
        (
            "report_ties_each_criterion_to_its_proof",
            report_ties_each_criterion_to_its_proof,
        ),
        (
            "a_conductor_answers_only_within_the_frame",
            a_conductor_answers_only_within_the_frame,
        ),
        (
            "a_cause_other_than_the_product_asks_the_person_first",
            a_cause_other_than_the_product_asks_the_person_first,
        ),
        (
            "review_request_carries_the_host_check_results",
            review_request_carries_the_host_check_results,
        ),
        (
            "unsure_verifier_keeps_findings_blocking",
            unsure_verifier_keeps_findings_blocking,
        ),
        ("decision_b_amends_plan", decision_b_amends_plan),
        (
            "retry_build_receives_last_failure",
            retry_build_receives_last_failure,
        ),
        (
            "action_verify_failure_reaches_next_build",
            action_verify_failure_reaches_next_build,
        ),
        (
            "incident_is_answerable_by_code",
            incident_is_answerable_by_code,
        ),
        (
            "invalid_reply_is_rejected_with_its_field",
            invalid_reply_is_rejected_with_its_field,
        ),
        ("clean_keeps_unfinished_refs", clean_keeps_unfinished_refs),
        (
            "usage_is_recorded_per_attempt",
            usage_is_recorded_per_attempt,
        ),
        ("metrics_all_aggregates_runs", metrics_all_aggregates_runs),
        ("init_checks_before_it_writes", init_checks_before_it_writes),
        (
            "run_stops_when_claude_is_logged_out",
            run_stops_when_claude_is_logged_out,
        ),
        (
            "init_installs_skill_and_runs_record_auth",
            init_installs_skill_and_runs_record_auth,
        ),
        (
            "spec_interview_reaches_an_approved_spec",
            spec_interview_reaches_an_approved_spec,
        ),
        (
            "go_does_the_next_step_and_stops_at_each_approval",
            go_does_the_next_step_and_stops_at_each_approval,
        ),
        ("spec_depth_sets_the_limits", spec_depth_sets_the_limits),
        (
            "a_planner_slash_is_trimmed_and_an_invalid_draft_is_repaired_once",
            a_planner_slash_is_trimmed_and_an_invalid_draft_is_repaired_once,
        ),
        (
            "a_budget_stops_new_tasks_and_resume_raises_it",
            a_budget_stops_new_tasks_and_resume_raises_it,
        ),
        (
            "estimate_uses_this_repositorys_history_and_never_guesses",
            estimate_uses_this_repositorys_history_and_never_guesses,
        ),
        (
            "lane_single_drafts_one_task_and_go_suggests_it",
            lane_single_drafts_one_task_and_go_suggests_it,
        ),
        ("plan_from_spec_is_traced", plan_from_spec_is_traced),
        ("principles_reach_the_agents", principles_reach_the_agents),
        (
            "plan_questions_go_back_to_the_spec",
            plan_questions_go_back_to_the_spec,
        ),
        ("claude_code_end_to_end", claude_code_end_to_end),
        (
            "agent_is_chosen_from_what_is_installed",
            agent_is_chosen_from_what_is_installed,
        ),
        ("jobs_auto_follows_the_plan", jobs_auto_follows_the_plan),
        (
            "host_agent_is_used_but_not_stored_by_init",
            host_agent_is_used_but_not_stored_by_init,
        ),
        (
            "resume_can_continue_with_another_agent",
            resume_can_continue_with_another_agent,
        ),
        (
            "a_plan_naming_a_program_nothing_provides_stops_before_any_agent_runs",
            a_plan_naming_a_program_nothing_provides_stops_before_any_agent_runs,
        ),
    ];
    run_cases(cases)
}

/// Run the cases on several threads. Each case works in its own temporary
/// repository and passes its settings to the processes it starts, never
/// through this process's environment, so cases do not share state.
/// `AGENGO_TEST_THREADS` sets the thread count (1 runs them in order).
fn run_cases(cases: &[SystemCase]) -> Result<()> {
    use std::{
        panic::{catch_unwind, AssertUnwindSafe},
        sync::{
            atomic::{AtomicUsize, Ordering},
            Mutex,
        },
        thread,
        time::Instant,
    };
    let threads = env::var("AGENGO_TEST_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|&count| count > 0)
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |count| count.get()))
        .min(cases.len());
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let started = Instant::now();
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(&(name, verify)) = cases.get(index) else {
                    return;
                };
                let case_started = Instant::now();
                let outcome = match catch_unwind(AssertUnwindSafe(verify)) {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(error)) => Err(format!("{error:?}")),
                    Err(panic) => Err(panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                        .unwrap_or_else(|| "panicked".into())),
                };
                let seconds = case_started.elapsed().as_secs_f32();
                match outcome {
                    Ok(()) => println!("test {name} ... ok ({seconds:.1}s)"),
                    Err(error) => {
                        println!("test {name} ... FAILED ({seconds:.1}s)");
                        failures
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .push((index, name, error));
                    }
                }
            });
        }
    });
    let mut failures = failures
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    failures.sort_by_key(|(index, ..)| *index);
    for (_, name, error) in &failures {
        eprintln!("\n---- system test {name} failed ----\n{error}");
    }
    ensure!(
        failures.is_empty(),
        "{} of {} system tests failed: {}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .map(|(_, name, _)| *name)
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "{} system tests passed in {:.1}s on {threads} threads",
        cases.len(),
        started.elapsed().as_secs_f32()
    );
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
    assert!(!repo.path("repo/.git/agengo/state.sqlite3").exists());
    Ok(())
}

/// A coordinator killed mid-build (as when the machine runs out of process
/// resources) leaves the run `running`; status and inbox say so and suggest
/// resume, without resuming or writing anything themselves.
fn undriven_run_shows_resume_hint() -> Result<()> {
    let repo = RepoFixture::new("hang-build")?;
    let marker = repo.path("build-started");
    let mut coordinator = repo.spawn(&plan(vec![task("a", "out/a.txt", &[])]), &marker)?;
    let result = (|| -> Result<()> {
        support::wait_for(&marker)?;
        let status = repo.status()?;
        assert_eq!(status["run"]["state"], "running");
        assert_eq!(status["driven"], true);
        assert_eq!(status["resume_command"], Value::Null);
        let text = repo.cli(0, &["status", "demo"])?;
        ensure!(!text.contains("No agengo process"), "{text}");

        coordinator.kill()?;
        coordinator.wait()?;
        let status = repo.status()?;
        assert_eq!(status["run"]["state"], "running");
        assert_eq!(status["driven"], false);
        assert_eq!(status["resume_command"], "agengo resume demo");
        let text = repo.cli(0, &["status", "demo"])?;
        ensure!(
            text.contains("- No agengo process drives this run")
                && text.contains("Continue it with agengo resume demo."),
            "{text}"
        );
        ensure!(
            text.contains("- Stalled: build attempt ") && text.contains(" for a is marked active"),
            "{text}"
        );
        let inbox = repo.cli(0, &["inbox", "demo"])?;
        ensure!(
            inbox.contains("No agengo process drives this run")
                && inbox.contains("agengo resume demo"),
            "{inbox}"
        );
        let inbox: Value = serde_json::from_str(&repo.cli(0, &["inbox", "demo", "--json"])?)?;
        assert_eq!(inbox["resume_command"], "agengo resume demo");
        // Reading the status twice wrote nothing: the attempt is still active.
        let active = repo.status()?["attempts"]
            .as_array()
            .context("attempts missing")?
            .iter()
            .filter(|attempt| attempt["state"] == "active")
            .count();
        assert_eq!(active, 1);
        Ok(())
    })();
    let _ = coordinator.kill();
    let _ = coordinator.wait();
    support::release(&marker)?;
    result?;

    repo.cli(0, &["resume", "demo"])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["driven"], false);
    assert_eq!(status["resume_command"], Value::Null);
    let text = repo.cli(0, &["status", "demo"])?;
    ensure!(!text.contains("No agengo process"), "{text}");
    Ok(())
}

/// A coordinator killed while the reviewer works must not cost a rebuild:
/// `resume` reviews the same commit and the run finishes, leaving the
/// interrupted review as history.
fn resume_after_a_kill_during_review_reviews_the_same_commit() -> Result<()> {
    let repo = RepoFixture::new("hang-review")?;
    let marker = repo.path("review-started");
    let mut coordinator = repo.spawn(&plan(vec![task("a", "out/a.txt", &[])]), &marker)?;
    let killed = (|| -> Result<()> {
        support::wait_for(&marker)?;
        coordinator.kill()?;
        coordinator.wait()?;
        Ok(())
    })();
    let _ = coordinator.kill();
    let _ = coordinator.wait();
    support::release(&marker)?;
    killed?;
    let before = repo.status()?;
    assert_eq!(before["run"]["state"], "running", "{before:#}");
    assert_eq!(before["driven"], false);

    repo.cli(0, &["resume", "demo"])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    assert_eq!(
        attempts(&status, "build")?.len(),
        1,
        "no rebuild: {status:#}"
    );
    let reviews = attempts(&status, "review")?;
    assert_eq!(
        reviews.len(),
        2,
        "the killed review stays as history: {status:#}"
    );
    assert_eq!(reviews[0]["request"]["head"], reviews[1]["request"]["head"]);
    assert_eq!(reviews[1]["state"], "pass");
    Ok(())
}

/// Whether process `pid` is running: a process that was stopped but has not
/// been collected by its parent yet does not count.
#[cfg(unix)]
fn running(pid: &str) -> bool {
    let alive = std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let zombie = fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        stat.rsplit(')')
            .next()
            .is_some_and(|rest| rest.trim_start().starts_with('Z'))
    });
    alive && !zombie
}

/// Whether process `pid` is running, as `tasklist` sees it.
#[cfg(windows)]
fn running(pid: &str) -> bool {
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&format!("\"{pid}\"")))
}

/// On Windows the agent runs in a Job Object that ends with its processes
/// when the last handle closes, so a coordinator that is killed outright
/// takes its agent with it and nothing is left to stop on `resume`.
#[cfg(windows)]
fn a_killed_coordinator_takes_its_agent_with_it_on_windows() -> Result<()> {
    let repo = RepoFixture::new("hang-build")?;
    let marker = repo.path("build-started");
    let mut coordinator = repo.spawn(&plan(vec![task("a", "out/a.txt", &[])]), &marker)?;
    let outcome = (|| -> Result<()> {
        support::wait_for(&marker)?;
        let agent = fs::read_to_string(&marker)?.trim().to_owned();
        ensure!(running(&agent), "the agent should be running");
        coordinator.kill()?;
        coordinator.wait()?;
        for _ in 0..50 {
            if !running(&agent) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        anyhow::bail!("the agent (pid {agent}) outlived a killed coordinator")
    })();
    let _ = coordinator.kill();
    let _ = coordinator.wait();
    let _ = fs::write(repo.path("build-started.release"), "");
    outcome
}

/// A coordinator killed outright (SIGKILL, out of memory) cannot stop its
/// agent. The next coordinator must, before it starts new work, so the old
/// agent does not keep spending tokens beside the new one.
#[cfg(unix)]
fn resume_stops_the_agent_a_killed_coordinator_left_running() -> Result<()> {
    let repo = RepoFixture::new("hang-build")?;
    let marker = repo.path("build-started");
    let mut coordinator = repo.spawn(&plan(vec![task("a", "out/a.txt", &[])]), &marker)?;
    let outcome = (|| -> Result<()> {
        support::wait_for(&marker)?;
        let agent = fs::read_to_string(&marker)?.trim().to_owned();
        coordinator.kill()?;
        coordinator.wait()?;
        ensure!(
            running(&agent),
            "the agent should outlive a killed coordinator"
        );
        // Without the marker variable the new build runs normally.
        let output = repo.cli_output(&["resume", "demo"])?;
        let text = text_of(&output);
        ensure!(output.status.success(), "{text}");
        ensure!(
            text.contains("left running"),
            "resume should say what it stopped: {text}"
        );
        ensure!(
            !running(&agent),
            "resume left the old agent (pid {agent}) running"
        );
        ensure!(repo.status()?["run"]["state"] == "done");
        Ok(())
    })();
    let _ = coordinator.kill();
    let _ = coordinator.wait();
    let _ = fs::write(repo.path("build-started.release"), "");
    outcome
}

/// Closing the terminal (SIGHUP) or stopping the service (SIGTERM) must end a
/// run the way Ctrl+C does: the agent is stopped, the exit code says the run
/// was interrupted, and `resume` finishes the run.
#[cfg(unix)]
fn terminate_and_hangup_stop_the_agent_and_the_run_resumes() -> Result<()> {
    for signal in ["TERM", "HUP"] {
        let repo = RepoFixture::new("hang-build")?;
        let marker = repo.path("build-started");
        let mut coordinator = repo.spawn(&plan(vec![task("a", "out/a.txt", &[])]), &marker)?;
        let stopped = (|| -> Result<()> {
            support::wait_for(&marker)?;
            let agent = fs::read_to_string(&marker)?.trim().to_owned();
            ensure!(
                std::process::Command::new("kill")
                    .args([&format!("-{signal}"), &coordinator.id().to_string()])
                    .status()?
                    .success(),
                "could not send SIG{signal}"
            );
            let status = coordinator.wait()?;
            ensure!(
                status.code() == Some(130),
                "SIG{signal}: expected exit code 130, got {status:?}"
            );
            // The agent is gone as soon as agengo has exited.
            ensure!(
                !std::process::Command::new("kill")
                    .args(["-0", &agent])
                    .stderr(std::process::Stdio::null())
                    .status()?
                    .success(),
                "SIG{signal}: the agent (pid {agent}) is still running"
            );
            Ok(())
        })();
        let _ = coordinator.kill();
        let _ = coordinator.wait();
        // Only an agent that survived reads this, so a failure above cannot hang.
        let _ = fs::write(repo.path("build-started.release"), "");
        stopped?;
        let before = repo.status()?;
        ensure!(
            before["run"]["state"] == "running" && before["driven"] == false,
            "SIG{signal}: {before:#}"
        );
        repo.cli(0, &["resume", "demo"])?;
        let after = repo.status()?;
        ensure!(after["run"]["state"] == "done", "SIG{signal}: {after:#}");
    }
    Ok(())
}

/// A verify command that exceeds `--timeout` is a limit of the machine or the
/// setting, not something the Builder can fix: the person is asked and no
/// second build is spent.
fn a_verify_that_runs_out_of_time_asks_the_person_not_the_builder() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut slow = task("a", "out/a.txt", &[]);
    slow["verify"] = json!([["sleep", "20"]]);
    repo.launch(&plan(vec![slow]), 2, "commit", &["--timeout", "4"])?;
    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked", "{status:#}");
    assert_eq!(
        attempts(&status, "build")?.len(),
        1,
        "no rebuild: {status:#}"
    );
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing request")?;
    assert_eq!(open["kind"], "action", "{open:#}");
    assert!(
        open.to_string().contains("Raise --timeout (now 4 seconds)"),
        "{open:#}"
    );
    Ok(())
}

/// A check passes once on a tree; the integration of a task built on the
/// current tip and the final checks hold the same files, so they point at
/// that pass instead of running the command again.
fn a_check_that_passed_on_the_same_files_is_not_run_again() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![task("a", "out/a.txt", &[])]);
    document["final_verify"] = json!([["test", "-s", "out/a.txt"]]);
    repo.start(&document, 0, &[])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    let verified = attempts(&status, "build_verify")?;
    assert_eq!(verified.len(), 1, "{status:#}");
    assert_eq!(verified[0]["state"], "ok");
    for role in ["integration", "final"] {
        let later = attempts(&status, role)?;
        assert_eq!(later.len(), 1, "{role}: {status:#}");
        assert_eq!(later[0]["state"], "reused", "{role}: {status:#}");
        assert_eq!(later[0]["result"]["reused_from"], verified[0]["id"]);
    }
    Ok(())
}

/// Setup prepares a worktree for checks. When every check of a step was
/// reused there is nothing to prepare, so the step runs no setup.
fn setup_is_skipped_when_every_check_was_reused() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![task("a", "out/a.txt", &[])]);
    document["setup"] = json!([["true"]]);
    document["final_verify"] = json!([["test", "-s", "out/a.txt"]]);
    repo.start(&document, 0, &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    assert_eq!(attempts(&status, "build_verify_setup")?.len(), 1);
    assert_eq!(
        attempts(&status, "integration_setup")?.len(),
        0,
        "{status:#}"
    );
    assert_eq!(attempts(&status, "final_setup")?.len(), 0, "{status:#}");
    assert_eq!(attempts(&status, "integration")?[0]["state"], "reused");

    // Two independent tasks: the second integrates onto new files, so its
    // checks and its setup run, and so do the final checks nobody ran yet.
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &[]),
    ]);
    document["setup"] = json!([["true"]]);
    repo.start(&document, 0, &["--jobs", "2"])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    assert_eq!(
        attempts(&status, "integration_setup")?.len(),
        1,
        "{status:#}"
    );
    assert_eq!(attempts(&status, "final_setup")?.len(), 1, "{status:#}");
    Ok(())
}

/// Two independent tasks both build from the base; the second to integrate
/// is merged onto the first, so its files are new and its check must run.
fn a_check_runs_again_when_integration_changes_the_files() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &[]),
    ]);
    repo.start(&document, 0, &["--jobs", "2"])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    let mut states: Vec<&str> = attempts(&status, "integration")?
        .iter()
        .filter_map(|attempt| attempt["state"].as_str())
        .collect();
    states.sort_unstable();
    assert_eq!(states, ["ok", "reused"], "{status:#}");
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
    // Stopped for approval on purpose: not driven, and no resume hint.
    assert_eq!(status["driven"], false);
    assert_eq!(status["resume_command"], Value::Null);
    assert_eq!(status["attempts"], json!([]));
    assert_eq!(status["branch_tip"], Value::Null);
    let inbox: Value = serde_json::from_str(&repo.cli(0, &["inbox", "demo", "--json"])?)?;
    let code = inbox["immediate"][0]["code"]
        .as_str()
        .context("approval request missing")?;
    // `--next` shows only the request to answer first.
    let next: Value = serde_json::from_str(&repo.cli(0, &["inbox", "demo", "--next", "--json"])?)?;
    assert_eq!(next["next"]["code"], code);
    let text = repo.cli(0, &["inbox", "demo", "--next"])?;
    assert!(
        text.contains("Next request") && text.contains(code),
        "{text}"
    );
    repo.cli(0, &["respond", "demo", code, "--choice", "approve"])?;
    repo.cli(0, &["resume", "demo"])?;
    assert_eq!(repo.status()?["run"]["state"], "done");
    let none = repo.cli(0, &["inbox", "demo", "--next"])?;
    assert!(none.contains("No pending requests."), "{none}");
    Ok(())
}

/// Pins what the scheduler promises, so that restructuring `Engine::execute`
/// can be checked against it: a task starts only after its dependencies are
/// integrated, tasks whose `owns` overlap (`c` and `d`) still all integrate,
/// and every task ends with one build and one review. It does not observe
/// timing, so it cannot show that overlapping tasks never run side by side.
fn scheduler_respects_dependencies_and_owns_with_two_jobs() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut shared = task("c", "out/shared.txt", &["a"]);
    shared["owns"] = json!(["out/shared.txt", "out/c.txt"]);
    let mut also_shared = task("d", "out/shared.txt", &["a"]);
    also_shared["owns"] = json!(["out/shared.txt"]);
    let document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &["a"]),
        shared,
        also_shared,
        task("e", "out/e.txt", &["b", "c", "d"]),
    ]);
    repo.start(&document, 0, &["--jobs", "2"])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let tasks = status["tasks"].as_array().context("missing tasks")?;
    assert_eq!(tasks.len(), 5);
    assert!(
        tasks.iter().all(|task| task["state"] == "integrated"),
        "{tasks:#?}"
    );
    let attempts = status["attempts"].as_array().context("missing attempts")?;
    let builds: Vec<&str> = attempts
        .iter()
        .filter(|attempt| attempt["role"] == "build")
        .filter_map(|attempt| attempt["task_id"].as_str())
        .collect();
    for id in ["a", "b", "c", "d", "e"] {
        let built = builds.iter().filter(|task| **task == id).count();
        let reviewed = attempts
            .iter()
            .filter(|attempt| attempt["role"] == "review" && attempt["task_id"] == id)
            .count();
        assert_eq!((built, reviewed), (1, 1), "task {id}");
    }
    let position = |id: &str| builds.iter().position(|task| *task == id).unwrap();
    for (task, after) in [
        ("b", "a"),
        ("c", "a"),
        ("d", "a"),
        ("e", "b"),
        ("e", "c"),
        ("e", "d"),
    ] {
        assert!(
            position(after) < position(task),
            "{after} before {task}: {builds:?}"
        );
    }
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
    assert_eq!(
        status["branch_tip"],
        repo.git(&["rev-parse", "agengo/demo"])?
    );
    assert_eq!(repo.git(&["rev-parse", "main"])?, base);
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", "agengo/demo"])?,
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

/// A rate limit that passes by itself must not reach the person: the Builder
/// is tried again, the run is delivered, and the attempt's record shows the
/// two retries.
fn a_rate_limited_agent_is_retried_without_asking_the_person() -> Result<()> {
    let repo = RepoFixture::new("flaky-429")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 0, &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    let builds = attempts(&status, "build")?;
    assert_eq!(
        builds.len(),
        1,
        "one attempt, retried inside it: {status:#}"
    );
    assert_eq!(
        builds[0]["result"]["agengo_retries"]
            .as_array()
            .map(Vec::len),
        Some(2),
        "{status:#}"
    );
    assert_eq!(status["requests"], json!([]), "{status:#}");
    Ok(())
}

/// After the cause of several crashes is gone, one `resume --retry-incidents`
/// answers all of them; a decision the Builder itself raised stays open.
fn retry_incidents_answers_only_technical_failures() -> Result<()> {
    let repo = RepoFixture::new("crash-once")?;
    repo.start(
        &plan(vec![
            task("a", "out/a.txt", &[]),
            task("b", "out/b.txt", &[]),
        ]),
        2,
        &["--jobs", "2"],
    )?;
    let before = repo.status()?;
    let open = |status: &Value| {
        status["requests"].as_array().map_or(0, |requests| {
            requests
                .iter()
                .filter(|item| item["state"] == "open")
                .count()
        })
    };
    assert_eq!(open(&before), 2, "{before:#}");
    let output = repo.cli_output(&["resume", "demo", "--retry-incidents"])?;
    let text = text_of(&output);
    assert!(output.status.success(), "{text}");
    assert!(
        text.contains("answered A (try again) to 2 request(s)"),
        "{text}"
    );
    assert_eq!(repo.status()?["run"]["state"], "done", "{text}");

    let repo = RepoFixture::new("decide-first")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;
    let output = repo.cli_output(&["resume", "demo", "--retry-incidents"])?;
    let text = text_of(&output);
    assert!(text.contains("to 0 request(s)"), "{text}");
    assert_eq!(
        open(&repo.status()?),
        1,
        "a request about the work stays open"
    );
    Ok(())
}

/// A cost limit stops new work at a task boundary and `resume --budget`
/// raises it. The fixture agent reports $0.25 for every build (its reviews
/// report no cost).
fn a_budget_stops_new_tasks_and_resume_raises_it() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let chain = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &["a"]),
        task("c", "out/c.txt", &["b"]),
    ]);
    // Task a costs $0.25; task b's build brings the total to $0.50, which is
    // the limit, so b is never reviewed and c never starts.
    let plan_path = repo.write_plan("plan.json", &chain)?;
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let output = repo.cli_output(&[
        "run",
        &plan_path,
        "--id",
        "demo",
        "--agent",
        agent,
        "--builder-handoff",
        "worktree",
        "--budget",
        "0.5",
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let text = text_of(&output);
    assert!(text.contains("cost limit $0.5000 reached"), "{text}");
    assert!(text.contains("Not started: b, c"), "{text}");
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "running", "{status:#}");
    assert_eq!(attempts(&status, "build")?.len(), 2, "{status:#}");
    let text = text_of(&repo.cli_output(&["resume", "demo", "--budget", "50"])?);
    assert!(text.contains("cost limit of $50.0000"), "{text}");
    assert_eq!(repo.status()?["run"]["state"], "done", "{text}");
    // A limit that is not an amount is refused.
    repo.cli(2, &["resume", "demo", "--budget", "0"])?;
    Ok(())
}

/// `--estimate` prints a range from earlier runs and starts nothing.
fn estimate_uses_this_repositorys_history_and_never_guesses() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let one = plan(vec![task("a", "out/a.txt", &[])]);
    let path = repo.path("one.json");
    fs::write(&path, serde_json::to_string(&one)?)?;
    let file = path.to_str().context("path is not UTF-8")?;
    let text = repo.cli(0, &["run", file, "--estimate"])?;
    assert!(
        text.contains("No cost history in this repository yet") && !text.contains('$'),
        "{text}"
    );
    repo.start(&one, 0, &[])?;
    let two = plan(vec![
        task("x", "out/x.txt", &[]),
        task("y", "out/y.txt", &[]),
    ]);
    fs::write(&path, serde_json::to_string(&two)?)?;
    let text = repo.cli(0, &["run", file, "--estimate"])?;
    // One earlier task cost $0.25 (the fixture's build; its review reports
    // no cost), so two tasks cost about $0.50.
    assert!(
        text.contains("2 tasks") && text.contains("$0.5000"),
        "{text}"
    );
    assert!(
        text.contains("1 integrated tasks from 1 earlier run(s)"),
        "{text}"
    );
    Ok(())
}

/// The time a worktree and its `setup` took is kept in each agent attempt's
/// result, so a slow repository or a slow install shows in `status --json`.
fn agent_attempts_record_how_long_their_worktree_took() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut with_setup = plan(vec![task("a", "out/a.txt", &[])]);
    with_setup["setup"] = json!([["true"]]);
    repo.start(&with_setup, 0, &[])?;
    let status = repo.status()?;
    for role in ["build", "review"] {
        let attempt = attempts(&status, role)?;
        let prepare = &attempt[0]["result"]["prepare"];
        assert!(
            prepare["worktree_ms"].is_u64() && prepare["setup_ms"].is_u64(),
            "{role}: {status:#}"
        );
    }
    Ok(())
}

/// A Builder that turns its file into a link to `/etc/passwd` is stopped
/// (a check that follows the link would pass), while a link to a file inside
/// the repository is fine.
#[cfg(unix)]
fn a_link_that_leaves_the_repository_is_rejected() -> Result<()> {
    let repo = RepoFixture::new("symlink-out")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;
    let status = repo.status()?;
    let message = status["tasks"][0]["message"].as_str().unwrap_or_default();
    ensure!(
        status["tasks"][0]["state"] == "blocked"
            && message.contains("a symbolic link to")
            && message.contains("leaves the repository"),
        "{status:#}"
    );

    let repo = RepoFixture::new("symlink-in")?;
    repo.start(
        &plan(vec![json!({
            "id":"a", "goal":"Create out/a.txt", "owns":["out/a.txt","out/target.txt"],
            "depends":[], "acceptance":["File is present"],
            "verify":[["test","-s","out/a.txt"]]
        })]),
        0,
        &[],
    )?;
    ensure!(repo.status()?["run"]["state"] == "done");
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

fn build_artifacts_do_not_block_delivery() -> Result<()> {
    // No .gitignore: builders and reviewers both leave __pycache__/x.pyc.
    let repo = RepoFixture::new("build-artifacts")?;
    repo.start(
        &plan(vec![
            task("a", "out/a.txt", &[]),
            // Owning an artifact path by name still commits it.
            task("b", "keep/__pycache__/kept.pyc", &[]),
        ]),
        0,
        &["--jobs", "2"],
    )?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    assert_eq!(
        repo.git(&["ls-tree", "-r", "--name-only", "agengo/demo"])?,
        "keep/__pycache__/kept.pyc\nout/a.txt"
    );
    Ok(())
}

fn planted_git_hook_blocks_run() -> Result<()> {
    let repo = RepoFixture::new("plant-hook")?;
    let base = repo.git(&["rev-parse", "main"])?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;

    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked");
    assert!(status["tasks"][0]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("Git hooks or configuration changed"));
    assert_eq!(status["build_handoffs"], json!([]));
    assert_eq!(status["branch_tip"], base);
    let request = &status["requests"][0];
    assert_eq!(request["kind"], "action");
    let code = request["code"].as_str().context("missing action request")?;

    // Once a person accepts the hook, resuming records it as the new
    // baseline. The run then creates and merges worktrees, which would run a
    // post-checkout hook if agengo did not disable hooks for its own commands.
    repo.cli(0, &["respond", "demo", code, "--note", "Hook inspected"])?;
    repo.cli(0, &["resume", "demo"])?;
    assert_eq!(repo.status()?["run"]["state"], "done");
    ensure!(
        !repo.path("repo/.git/hook-ran").exists(),
        "agengo ran a planted hook"
    );
    Ok(())
}

/// A run paused by a version that pinned candidates under refs/agent-flow
/// resumes with the same candidate under refs/agengo.
fn legacy_build_refs_are_migrated() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let checker = repo.path("verify-output");
    let mut item = task("a", "out/a.txt", &[]);
    item["verify"] = json!([[checker]]);
    repo.start(&plan(vec![item]), 2, &[])?;

    let before = repo.status()?;
    let candidate = before["build_handoffs"][0]["candidate"]
        .as_str()
        .context("missing candidate")?
        .to_owned();
    let attempt = before["build_handoffs"][0]["attempt_id"]
        .as_str()
        .context("missing attempt id")?
        .to_owned();
    let current = format!("refs/agengo/builds/demo/{attempt}");
    let legacy = format!("refs/agent-flow/builds/demo/{attempt}");
    assert_eq!(repo.git(&["rev-parse", &current])?, candidate);
    // Simulate the layout left by agengo 0.3.
    repo.git(&["update-ref", &legacy, &candidate])?;
    repo.git(&["update-ref", "-d", &current])?;

    let code = before["requests"][0]["code"]
        .as_str()
        .context("missing action request")?;
    write_output_checker(&checker)?;
    repo.cli(0, &["respond", "demo", code, "--note", "Verifier ready"])?;
    assert_eq!(repo.refs("refs/agent-flow/")?, 0);
    assert_eq!(repo.git(&["rev-parse", &current])?, candidate);
    repo.cli(0, &["resume", "demo"])?;

    let after = repo.status()?;
    assert_eq!(after["run"]["state"], "done");
    assert_eq!(after["build_handoffs"][0]["candidate"], candidate.as_str());
    // Delivery removes the run's temporary refs from the new namespace.
    assert_eq!(repo.refs("refs/agengo/")?, 0);
    Ok(())
}

/// State kept by an older version in `.git/agent-flow` is moved to
/// `.git/agengo` the next time agengo opens the repository.
fn legacy_state_directory_is_moved() -> Result<()> {
    let repo = RepoFixture::new("")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 0, &[])?;
    let current = repo.path("repo/.git/agengo");
    let legacy = repo.path("repo/.git/agent-flow");
    assert!(current.join("state.sqlite3").exists());
    std::fs::rename(&current, &legacy)?;
    let status = repo.status()?;
    assert_eq!(status["run"]["id"], "demo");
    assert!(current.join("state.sqlite3").exists());
    assert!(!legacy.exists());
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
    write_output_checker(&checker)?;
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

fn duplicate_audits(status: &Value) -> Vec<Value> {
    status["attempts"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|attempt| {
                    attempt["role"]
                        .as_str()
                        .is_some_and(|role| role.ends_with("_duplicates"))
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn duplicate_gate_warns_by_default() -> Result<()> {
    let repo = RepoFixture::new("python-duplicates")?;
    let output = repo.start(
        &plan(vec![task("a", "out/a.py", &[]), task("b", "out/b.py", &[])]),
        0,
        &[],
    )?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let audits = duplicate_audits(&status);
    assert_eq!(audits.len(), 1, "{audits:?}");
    assert_eq!(audits[0]["role"], "quality_duplicates");
    assert_eq!(audits[0]["state"], "warning");
    assert_eq!(
        audits[0]["result"]["duplicates"][0]["locations"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    assert!(
        output.contains("Warning: 1 group(s) of duplicated Python functions"),
        "{output}"
    );
    Ok(())
}

fn duplicate_gate_blocks_at_integration() -> Result<()> {
    let repo = RepoFixture::new("python-duplicates")?;
    let mut document = plan(vec![
        task("a", "out/a.py", &[]),
        task("b", "out/b.py", &["a"]),
    ]);
    document["quality"] = json!({"python_duplicates":"block"});
    repo.start(&document, 2, &[])?;
    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "integrated");
    assert_eq!(status["tasks"][1]["state"], "blocked");
    assert!(status["tasks"][1]["message"]
        .as_str()
        .unwrap_or_default()
        .contains("duplicated Python functions"));
    let audits = duplicate_audits(&status);
    assert!(audits
        .iter()
        .all(|audit| audit["role"] == "integration_duplicates"));
    assert_eq!(
        audits
            .iter()
            .filter(|audit| audit["state"] == "failed")
            .count(),
        2,
        "gate_limit 2 gives the Builder one retry"
    );
    assert_eq!(status["requests"][0]["kind"], "decision");
    Ok(())
}

/// `--jobs auto` takes the number from the plan and the machine, and without
/// `--jobs` a plan that allows parallel work says so.
fn jobs_auto_follows_the_plan() -> Result<()> {
    let mut document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &[]),
    ]);
    document["final_verify"] = json!([["test", "-s", "out/a.txt"], ["test", "-s", "out/b.txt"]]);
    let adapter = std::env::current_exe()?;
    let adapter = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let run = |extra: &[&str]| -> Result<String> {
        let repo = RepoFixture::new("")?;
        let path = repo.write_plan("plan.json", &document)?;
        let mut args = vec![
            "run",
            &path,
            "--id",
            "demo",
            "--agent",
            adapter,
            "--builder-handoff",
            "commit",
        ];
        args.extend_from_slice(extra);
        let output = repo.cli_output(&args)?;
        assert!(output.status.success(), "{}", text_of(&output));
        Ok(text_of(&output))
    };
    let shown = run(&["--jobs", "auto"])?;
    assert!(shown.contains("--jobs auto:"), "{shown}");
    assert!(shown.contains("the plan allows 2 in parallel"), "{shown}");
    let shown = run(&[])?;
    assert!(
        shown.contains("the plan allows up to 2 tasks in parallel") && shown.contains("jobs 1"),
        "{shown}"
    );
    Ok(())
}

fn commit_mode_delivers_and_cleans_up() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &["a"]),
    ]);
    document["final_verify"] = json!([["test", "-s", "out/a.txt"], ["test", "-s", "out/b.txt"]]);
    let output = repo.launch(&document, 0, "commit", &["--jobs", "2"])?;
    assert!(output.contains("Cleanup"), "{output}");

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["run"]["builder_handoff"], "commit");
    let roles: Vec<_> = status["attempts"]
        .as_array()
        .context("missing attempts")?
        .iter()
        .filter(|attempt| attempt["task_id"] == "a")
        .map(|attempt| attempt["role"].as_str().unwrap_or_default().to_owned())
        .collect();
    let verify = roles.iter().position(|role| role == "build_verify");
    let review = roles.iter().position(|role| role == "review");
    assert!(verify.is_some() && verify < review, "{roles:?}");

    assert_eq!(repo.extra_worktrees()?, 0);
    assert_eq!(repo.refs("refs/heads/agengo-work/")?, 0);
    assert_eq!(repo.refs("refs/heads/agengo/demo")?, 1);
    let leftovers = fs::read_dir(repo.worktrees())?
        .flatten()
        .flat_map(|entry| fs::read_dir(entry.path()).into_iter().flatten())
        .count();
    assert_eq!(leftovers, 0, "run worktree directories should be gone");
    Ok(())
}

fn commit_mode_verifies_before_review() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut item = task("a", "out/a.txt", &[]);
    item["verify"] = json!([["grep", "-q", "never-written", "out/a.txt"]]);
    repo.launch(&plan(vec![item]), 2, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked");
    let attempts = status["attempts"].as_array().context("missing attempts")?;
    assert!(attempts.iter().all(|attempt| attempt["role"] != "review"));
    assert!(attempts
        .iter()
        .any(|attempt| attempt["role"] == "build_verify" && attempt["state"] == "failed"));
    assert_eq!(status["requests"][0]["kind"], "decision");
    assert_eq!(status["requests"][0]["checkpoint"]["phase"], "build");
    Ok(())
}

/// The reviewer is told what the host's own verify run found for the very
/// commit under review, so it need not rerun the checks in its environment.
fn review_request_carries_the_host_check_results() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut item = task("a", "out/a.txt", &[]);
    item["verify"] = json!([["test", "-f", "out/a.txt"]]);
    repo.launch(&plan(vec![item]), 0, "commit", &[])?;
    let status = repo.status()?;
    let reviews = attempts(&status, "review")?;
    assert_eq!(reviews.len(), 1, "{status:#}");
    let checks = &reviews[0]["request"]["context"]["host_checks"];
    assert_eq!(checks[0]["command"], json!(["test", "-f", "out/a.txt"]));
    assert_eq!(checks[0]["exit"], 0, "{status:#}");
    assert!(
        checks[0]["duration_ms"].is_u64(),
        "the check's run time is recorded: {status:#}"
    );
    assert_eq!(checks.as_array().map(Vec::len), Some(1), "{status:#}");
    let stats = &reviews[0]["request"]["context"]["diff_stats"];
    assert_eq!(stats["files"], 1, "{status:#}");
    assert_eq!(stats["removed"], 0, "{status:#}");
    assert_eq!(stats["deleted"], json!([]), "{status:#}");
    Ok(())
}

fn review_findings_round_trip() -> Result<()> {
    let repo = RepoFixture::new("review-cycle")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 0, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let findings = status["findings"].as_array().context("missing findings")?;
    let states: Vec<_> = findings
        .iter()
        .map(|item| {
            (
                item["id"].clone(),
                item["state"].clone(),
                item["severity"].clone(),
            )
        })
        .collect();
    assert_eq!(
        states,
        [
            (json!("F-01"), json!("resolved"), json!("high")),
            (json!("F-02"), json!("advisory"), json!("low")),
            (json!("F-03"), json!("advisory"), json!("medium")),
        ],
        "a finding without severity blocks as high; medium and low are advisory, even on a pass"
    );
    let builds: Vec<_> = status["attempts"]
        .as_array()
        .context("missing attempts")?
        .iter()
        .filter(|attempt| attempt["role"] == "build")
        .collect();
    assert_eq!(builds.len(), 2);
    assert_eq!(
        builds[1]["request"]["context"]["open_findings"],
        json!([builds[1]["request"]["context"]["open_findings"][0].clone()]),
        "the second Builder receives only the blocking finding"
    );
    assert_eq!(
        builds[1]["request"]["context"]["open_findings"][0]["id"],
        "F-01"
    );
    assert_eq!(
        builds[1]["request"]["context"]["open_findings"][0]["severity"],
        "high"
    );

    let metrics: Value = serde_json::from_str(&repo.cli(0, &["metrics", "demo", "--json"])?)?;
    assert_eq!(metrics["additional_task_attempts"], 2);
    let review = metrics["roles"]
        .as_array()
        .context("missing roles")?
        .iter()
        .find(|row| row["role"] == "review")
        .context("missing review metrics")?;
    assert_eq!(review["attempt_count"], 2);
    assert_eq!(review["timed_count"], 2);
    assert!(repo
        .cli(0, &["metrics", "demo"])?
        .contains("[METRICS] demo"));
    Ok(())
}

fn reliability_metrics_count_review_rounds() -> Result<()> {
    let repo = RepoFixture::new("review-cycle")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 0, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let metrics: Value = serde_json::from_str(&repo.cli(0, &["metrics", "demo", "--json"])?)?;
    for key in [
        "run_id",
        "roles",
        "tasks",
        "usage_total",
        "additional_task_attempts",
    ] {
        assert!(metrics.get(key).is_some(), "existing key {key} is kept");
    }
    let reliability = &metrics["reliability"];
    assert_eq!(reliability["tasks_reviewed"], 1);
    let rate = reliability["first_review_pass_rate"]
        .as_f64()
        .context("missing first_review_pass_rate")?;
    assert!(rate < 1.0, "the first review requested changes: {rate}");
    assert!(reliability["review_rounds"]["max"].as_i64() >= Some(2));
    assert_eq!(reliability["review_failures"], 1);
    assert_eq!(reliability["build_attempts_per_integrated_task"], 2.0);

    let findings = status["findings"].as_array().context("missing findings")?;
    let mut by_state = serde_json::Map::new();
    let mut by_severity = serde_json::Map::new();
    for finding in findings {
        for (counts, key) in [(&mut by_state, "state"), (&mut by_severity, "severity")] {
            let name = finding[key].as_str().context("finding field")?.to_owned();
            let count = counts.get(&name).and_then(Value::as_i64).unwrap_or(0);
            counts.insert(name, json!(count + 1));
        }
    }
    assert_eq!(reliability["findings"]["total"], findings.len());
    assert_eq!(reliability["findings"]["by_state"], Value::Object(by_state));
    assert_eq!(
        reliability["findings"]["by_severity"],
        Value::Object(by_severity)
    );

    let model = &reliability["by_model"][0];
    assert_eq!(model["model"], "fixture-model");
    assert_eq!(model["attempts"], 2);
    assert_eq!(model["first_review_pass_rate"], 0.0);

    let text = repo.cli(0, &["metrics", "demo"])?;
    assert!(text.contains("[RELIABILITY]"), "{text}");
    assert!(
        text.contains("- First-review pass · 0/1 tasks (0%)"),
        "{text}"
    );
    Ok(())
}

/// `quality.review` asks for a review of the whole integrated branch after
/// the final checks; it runs as its own attempt and is recorded as such.
fn whole_branch_review_is_recorded_when_asked_for() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![task("a", "out/a.txt", &[])]);
    document["quality"] = json!({"review": true});
    repo.start(&document, 0, &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let reviews = attempts(&status, "quality_review")?;
    assert_eq!(reviews.len(), 1, "{status:#}");
    assert_eq!(reviews[0]["state"], "ok");
    assert_eq!(reviews[0]["request"]["review_scope"], "integrated");
    assert!(reviews[0]["result"]["review"]["status"] == "pass");
    Ok(())
}

fn verified_plan() -> Value {
    let mut plan = plan(vec![task("a", "out/a.txt", &[])]);
    plan["quality"] = json!({"verify_findings": true});
    plan
}

fn attempts<'a>(status: &'a Value, role: &str) -> Result<Vec<&'a Value>> {
    Ok(status["attempts"]
        .as_array()
        .context("missing attempts")?
        .iter()
        .filter(|attempt| attempt["role"] == role)
        .collect())
}

fn refuted_findings_let_the_review_pass() -> Result<()> {
    let repo = RepoFixture::new("verify-refutes")?;
    repo.launch(&verified_plan(), 0, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let findings: Vec<_> = status["findings"]
        .as_array()
        .context("missing findings")?
        .iter()
        .map(|item| {
            (
                item["id"].clone(),
                item["state"].clone(),
                item["refuted"]["confidence"].clone(),
            )
        })
        .collect();
    assert_eq!(
        findings,
        [
            (json!("F-01"), json!("advisory"), json!(0.9)),
            (json!("F-02"), json!("advisory"), Value::Null),
        ],
        "the refuted finding is advisory; the low one was never sent to the verifier"
    );
    assert_eq!(attempts(&status, "build")?.len(), 1, "no second build");
    let reviews = attempts(&status, "review")?;
    assert_eq!(reviews.len(), 1);
    assert_eq!(reviews[0]["state"], "pass");
    assert_eq!(
        reviews[0]["result"]["verification"]["verdicts"][0]["finding"],
        0
    );
    assert_eq!(
        reviews[0]["usage"],
        json!({"input_tokens":7, "cost_usd":0.5}),
        "the verifier's usage is billed to the review attempt"
    );
    Ok(())
}

/// A criterion that blocks a second time stops the task before the review
/// limit. Choosing "one more attempt" then gives the builder one more review,
/// not a whole new allowance: the next failed review blocks again.
fn one_more_attempt_grants_exactly_one_review() -> Result<()> {
    let repo = RepoFixture::new("review-never-passes")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(
        attempts(&status, "review")?.len(),
        2,
        "the second blocking finding on AC-1 stops the task before the limit of 3: {status:#}"
    );
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing decision")?;
    assert!(
        open.to_string()
            .contains("2 reviews have asked for changes in all; plan v1: 2"),
        "the card states the whole history: {open:#}"
    );
    assert!(
        open.to_string()
            .contains("AC-1 was flagged as blocking 2 times")
            && open
                .to_string()
                .contains("The task's own checks pass on this commit")
            && open.to_string().contains("\"recommended_choice\":\"B\""),
        "a finding that keeps coming back points to the plan: {open:#}"
    );
    let code = open["code"].as_str().context("missing code")?;
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "A",
            "--note",
            "Once more",
        ],
    )?;
    repo.cli(2, &["resume", "demo"])?;
    let status = repo.status()?;
    assert_eq!(attempts(&status, "review")?.len(), 3, "{status:#}");
    assert_eq!(status["tasks"][0]["state"], "blocked", "{status:#}");
    let again = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing second decision")?;
    assert!(
        again
            .to_string()
            .contains("3 reviews have asked for changes in all; plan v1: 3"),
        "the count keeps growing after the counter is clamped: {again:#}"
    );
    Ok(())
}

/// A Reviewer that blames the check, not the product, stops the task for a
/// decision on the first review and does not spend the review budget: another
/// build attempt would only chase a measure that is wrong.
fn a_cause_other_than_the_product_asks_the_person_first() -> Result<()> {
    let repo = RepoFixture::new("review-measure-wrong")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(attempts(&status, "review")?.len(), 1, "{status:#}");
    assert_eq!(status["tasks"][0]["state"], "blocked", "{status:#}");
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing decision")?;
    let card = open.to_string();
    assert!(
        card.contains("the cause is measure_wrong")
            && card.contains("\"recommended_choice\":\"B\""),
        "the card names the cause and points to the plan: {open:#}"
    );
    assert_eq!(
        status["findings"][0]["cause"], "measure_wrong",
        "the cause is kept with the finding: {status:#}"
    );
    Ok(())
}

/// Choice C accepts the criteria a stuck review names as not met: the reason
/// is stored, the findings become `waived`, and the task is reviewed again,
/// this time with the criteria listed as waived. Only a card that names
/// criteria offers it.
fn a_waiver_accepts_a_criterion_and_the_task_is_reviewed_again() -> Result<()> {
    let repo = RepoFixture::new("review-waiver")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(attempts(&status, "review")?.len(), 2, "{status:#}");
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing decision")?;
    assert_eq!(open["detail"]["criteria"], json!(["AC-1"]), "{open:#}");
    assert!(
        open["respond_command"]
            .as_str()
            .unwrap_or_default()
            .contains("--choice C"),
        "the command offers C: {open:#}"
    );
    let code = open["code"].as_str().context("missing code")?;
    let revised = repo.write_plan("same.json", &plan(vec![task("a", "out/a.txt", &[])]))?;
    let error = repo.cli(
        1,
        &[
            "respond", "demo", code, "--choice", "c", "--note", "x", "--plan", &revised,
        ],
    )?;
    assert!(error.contains("do not take one"), "{error}");
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "c",
            "--note",
            "The demo may ship without it",
        ],
    )?;
    repo.cli(0, &["resume", "demo"])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    assert_eq!(status["waivers"][0]["criterion"], "AC-1");
    assert_eq!(
        status["waivers"][0]["reason"],
        "The demo may ship without it"
    );
    assert!(
        status["findings"]
            .as_array()
            .context("missing findings")?
            .iter()
            .all(|finding| finding["state"] == "waived"),
        "{status:#}"
    );
    // A request that names no criteria does not offer C.
    let repo = RepoFixture::new("decide-first")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing decision")?;
    let code = open["code"].as_str().context("missing code")?;
    let error = repo.cli(
        1,
        &["respond", "demo", code, "--choice", "c", "--note", "x"],
    )?;
    assert!(error.contains("does not offer choice C"), "{error}");
    Ok(())
}

/// A task whose review stops for a decision is isolated: the tasks that do
/// not depend on it are still built, reviewed and integrated.
fn a_stuck_task_does_not_stop_the_independent_ones() -> Result<()> {
    let repo = RepoFixture::new("review-one-stuck")?;
    let plan = plan(vec![
        task("a", "out/a.txt", &[]),
        task("b", "out/b.txt", &[]),
        task("c", "out/c.txt", &[]),
    ]);
    repo.launch(&plan, 2, "commit", &["--jobs", "2"])?;
    let status = repo.status()?;
    let state = |id: &str| {
        status["tasks"]
            .as_array()
            .and_then(|tasks| tasks.iter().find(|task| task["id"] == id))
            .map(|task| task["state"].clone())
    };
    assert_eq!(state("a"), Some(json!("integrated")), "{status:#}");
    assert_eq!(state("b"), Some(json!("integrated")), "{status:#}");
    assert_ne!(state("c"), Some(json!("integrated")), "{status:#}");
    assert!(
        status["requests"]
            .as_array()
            .context("missing requests")?
            .iter()
            .any(|request| request["state"] == "open" && request["task_id"] == "c"),
        "{status:#}"
    );
    Ok(())
}

/// `report` says what proves each criterion: a `check` that is one of the
/// task's verify commands is machine-proven once it passed and the task is
/// integrated, `manual` waits for a person, and a criterion without a check
/// is unproven. A check that is not a verify command is refused.
fn report_ties_each_criterion_to_its_proof() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut checked = task("a", "out/a.txt", &[]);
    checked["acceptance"] = json!([
        {"id":"AC-1","text":"File is present","check":["test","-s","out/a.txt"]},
        {"id":"AC-2","text":"Looks right to a person","check":"manual"},
        "Nothing proves this one"
    ]);
    let mut wrong = checked.clone();
    wrong["acceptance"][0]["check"] = json!(["true"]);
    let path = repo.write_plan("wrong.json", &plan(vec![wrong]))?;
    let error = repo.cli(1, &["run", &path, "--id", "demo"])?;
    assert!(error.contains("verify commands"), "{error}");
    repo.launch(&plan(vec![checked]), 0, "commit", &[])?;
    let report: Value = serde_json::from_str(&repo.cli(0, &["report", "demo", "--json"])?)?;
    let status_of = |id: &str| {
        report["criteria"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["criterion"] == id))
            .map(|row| row["status"].clone())
    };
    assert_eq!(
        status_of("AC-1"),
        Some(json!("machine_proven")),
        "{report:#}"
    );
    assert_eq!(
        status_of("AC-2"),
        Some(json!("manual_pending")),
        "{report:#}"
    );
    assert_eq!(status_of("AC-3"), Some(json!("unproven")), "{report:#}");
    assert_eq!(report["summary"]["machine_proven"], 1);
    Ok(())
}

/// `respond --by conductor` needs `mode: delegate` in the frame, answers
/// decisions with A or B only, notes the answer as the conductor's and logs it.
fn a_conductor_answers_only_within_the_frame() -> Result<()> {
    let repo = RepoFixture::new("review-waiver")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing decision")?;
    let code = open["code"].as_str().context("missing code")?.to_string();
    let by = [
        "respond",
        "demo",
        &code,
        "--by",
        "conductor",
        "--note",
        "retry",
    ];
    // No frame file: nothing is delegated.
    let error = repo.cli(1, &[&by[..], &["--choice", "A"]].concat())?;
    assert!(error.contains("supervise mode"), "{error}");
    let frame = repo.path("repo/.agengo");
    std::fs::create_dir_all(&frame)?;
    std::fs::write(frame.join("frame.yaml"), "mode: delegate\n")?;
    let error = repo.cli(1, &[&by[..], &["--choice", "C"]].concat())?;
    assert!(error.contains("A or B only"), "{error}");
    repo.cli(0, &[&by[..], &["--choice", "A"]].concat())?;
    let status = repo.status()?;
    assert_eq!(status["decision_log"][0]["decided_by"], "conductor");
    assert_eq!(status["decision_log"][0]["choice"], "A");
    assert!(
        status["decision_log"][0]["note"]
            .as_str()
            .unwrap_or_default()
            .starts_with("[conductor] "),
        "{status:#}"
    );
    Ok(())
}

fn unsure_verifier_keeps_findings_blocking() -> Result<()> {
    let repo = RepoFixture::new("verify-unsure")?;
    repo.launch(&verified_plan(), 0, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["findings"][0]["state"], "resolved");
    assert!(status["findings"][0]["refuted"].is_null());
    assert_eq!(attempts(&status, "build")?.len(), 2);
    let reviews = attempts(&status, "review")?;
    assert_eq!(reviews[0]["state"], "changes_requested");
    assert_eq!(
        reviews[0]["result"]["verification"]["verdicts"][0]["confidence"],
        0.5
    );
    assert!(
        reviews[1]["result"].get("verification").is_none(),
        "a passing review is not verified"
    );
    Ok(())
}

fn decision_b_amends_plan() -> Result<()> {
    let repo = RepoFixture::new("decide-first")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let inbox: Value = serde_json::from_str(&repo.cli(0, &["inbox", "demo", "--json"])?)?;
    let entry = inbox["at_milestone"][0].clone();
    assert_eq!(entry["kind"], "decision");
    let code = entry["code"].as_str().context("missing code")?;
    assert!(entry["command"]
        .as_str()
        .unwrap_or_default()
        .contains(&format!("respond demo {code}")));

    let mut revised = plan(vec![task("a", "out/a.txt", &[])]);
    revised["tasks"][0]["goal"] = json!("Create out/a.txt with the revised layout");
    let path = repo.write_plan("revised.json", &revised)?;
    let error = repo.cli(
        1,
        &["respond", "demo", code, "--choice", "b", "--note", "x"],
    )?;
    assert!(error.contains("requires --plan"), "{error}");
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "b",
            "--note",
            "Use the new layout",
            "--plan",
            &path,
        ],
    )?;
    repo.cli(0, &["resume", "demo"])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["run"]["revision"], 2);
    assert_eq!(
        status["plan"]["tasks"][0]["goal"],
        revised["tasks"][0]["goal"]
    );
    assert_eq!(status["decisions"][0]["note"], "Use the new layout");
    Ok(())
}

fn retry_build_receives_last_failure() -> Result<()> {
    let repo = RepoFixture::new("empty-first-build")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;
    let status = repo.status()?;
    let failed = attempts(&status, "build_verify")?;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["state"], "failed");
    let candidate = status["build_handoffs"][0]["candidate"].clone();
    let code = status["requests"][0]["code"]
        .as_str()
        .context("missing decision request")?;
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "A",
            "--note",
            "Write the output",
        ],
    )?;
    repo.cli(0, &["resume", "demo"])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    let builds = attempts(&status, "build")?;
    assert_eq!(builds.len(), 2);
    assert!(builds[0]["request"]["context"]
        .get("last_failure")
        .is_none());
    let last = &builds[1]["request"]["context"]["last_failure"];
    assert_eq!(last["phase"], "build_verify");
    assert_eq!(last["command"], json!(["test", "-s", "out/a.txt"]));
    assert_eq!(last["exit"], 1);
    assert!(last["output_tail"].is_string());
    assert_eq!(last["head"], candidate);
    for review in attempts(&status, "review")? {
        assert!(review["request"]["context"].get("last_failure").is_none());
    }
    Ok(())
}

/// A failed `action_verify` check (the task verify run after an action
/// answer) is the last failure the next build request receives.
fn action_verify_failure_reaches_next_build() -> Result<()> {
    let repo = RepoFixture::new("action-then-verify")?;
    let checker = repo.path("verify-check");
    write_flaky_checker(
        &checker,
        &repo.path("verify-first"),
        &repo.path("verify-second"),
    )?;
    let mut item = task("a", "out/a.txt", &[]);
    item["verify"] = json!([[checker]]);
    repo.launch(&plan(vec![item]), 2, "commit", &[])?;

    let status = repo.status()?;
    let request = &status["requests"][0];
    assert_eq!(request["kind"], "action");
    let code = request["code"].as_str().context("missing action request")?;
    repo.cli(0, &["respond", "demo", code, "--note", "Verifier ready"])?;
    repo.cli(2, &["resume", "demo"])?;

    // The first check passes, the task verify rerun after the answer fails.
    let status = repo.status()?;
    let failed = attempts(&status, "action_verify")?;
    assert_eq!(failed.len(), 1, "{status:#}");
    assert_eq!(failed[0]["state"], "failed");
    let open = status["requests"]
        .as_array()
        .context("missing requests")?
        .iter()
        .find(|request| request["state"] == "open")
        .context("missing incident request")?;
    assert_eq!(open["kind"], "decision");
    let code = open["code"].as_str().context("missing incident code")?;
    repo.cli(
        0,
        &["respond", "demo", code, "--choice", "A", "--note", "Retry"],
    )?;
    repo.cli(0, &["resume", "demo"])?;

    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done", "{status:#}");
    let builds = attempts(&status, "build")?;
    assert_eq!(builds.len(), 3, "{status:#}");
    assert!(builds[0]["request"]["context"]
        .get("last_failure")
        .is_none());
    assert!(builds[1]["request"]["context"]
        .get("last_failure")
        .is_none());
    let last = &builds[2]["request"]["context"]["last_failure"];
    assert_eq!(last["phase"], "action_verify");
    assert_eq!(last["command"], json!([checker]));
    assert_eq!(last["exit"], 1);
    assert!(last["output_tail"].is_string());
    assert_eq!(last["head"], failed[0]["request"]["head"]);
    assert_eq!(last["head"].as_str().map(str::len), Some(40));
    for review in attempts(&status, "review")? {
        assert!(review["request"]["context"].get("last_failure").is_none());
    }
    Ok(())
}

fn incident_is_answerable_by_code() -> Result<()> {
    let repo = RepoFixture::new("crash-once")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked");
    let request = &status["requests"][0];
    assert_eq!(request["kind"], "decision");
    assert_eq!(request["state"], "open");
    assert!(request["respond_command"].is_string());
    let code = request["code"].as_str().context("missing code")?;
    let text = repo.cli(0, &["inbox", "demo"])?;
    assert!(text.contains(code) && text.contains("Command:"), "{text}");

    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "A",
            "--note",
            "Agent restarted",
        ],
    )?;
    repo.cli(0, &["resume", "demo"])?;
    assert_eq!(repo.status()?["run"]["state"], "done");
    Ok(())
}

fn invalid_reply_is_rejected_with_its_field() -> Result<()> {
    let repo = RepoFixture::new("invalid-reply")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 2, &[])?;
    let status = repo.status()?;
    assert_eq!(status["tasks"][0]["state"], "blocked");
    let message = status["tasks"][0]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("invalid agent reply") && message.contains("finished"),
        "{message}"
    );
    let request = &status["requests"][0];
    assert_eq!(request["kind"], "decision");
    let code = request["code"].as_str().context("missing code")?;
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            code,
            "--choice",
            "A",
            "--note",
            "Adapter fixed",
        ],
    )?;
    repo.cli(0, &["resume", "demo"])?;
    assert_eq!(repo.status()?["run"]["state"], "done");
    Ok(())
}

fn clean_keeps_unfinished_refs() -> Result<()> {
    let repo = RepoFixture::new("out-of-scope")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    assert_eq!(
        repo.extra_worktrees()?,
        1,
        "a blocked build keeps its worktree"
    );
    assert_eq!(repo.refs("refs/heads/agengo-work/")?, 1);
    let output = repo.cli(0, &["clean", "demo"])?;
    assert!(output.contains("Removed 1 worktree(s)"), "{output}");
    assert_eq!(repo.extra_worktrees()?, 0);
    assert_eq!(
        repo.refs("refs/heads/agengo-work/")?,
        1,
        "unfinished runs keep their commits"
    );
    Ok(())
}

fn init_checks_before_it_writes() -> Result<()> {
    let bin = env!("CARGO_BIN_EXE_agengo");
    let run = |dir: &std::path::Path, path: Option<&str>, args: &[&str]| {
        let mut command = std::process::Command::new(bin);
        command.current_dir(dir).arg("init").args(args);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        command.output()
    };
    // Outside a repository with no terminal: nothing is written, and the
    // message names the fix.
    let dir = tempfile::tempdir()?;
    let out = run(dir.path(), None, &[])?;
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("git init") && text.contains("--git-init"),
        "{text}"
    );
    assert!(!dir.path().join(".agengo").exists());
    // `--json` answers with one object, never a question.
    let out = run(dir.path(), None, &["--json"])?;
    assert_eq!(out.status.code(), Some(1));
    let reply: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(reply["ok"], false);
    assert!(
        reply["findings"]
            .as_array()
            .is_some_and(|all| all.iter().any(|f| f["code"] == "not-a-repository")),
        "{reply}"
    );
    // Your home folder is not a project: the message says so instead of
    // suggesting a repository there.
    let out = std::process::Command::new(bin)
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .arg("init")
        .output()?;
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("home folder"), "{text}");
    // `--git-init` creates the repository, installs, and warns about the missing commit.
    let out = run(dir.path(), None, &["--git-init"])?;
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Initial commit"), "{text}");
    assert!(dir.path().join(".agengo/plans/.gitkeep").is_file());
    let out = run(dir.path(), None, &["--json"])?;
    let reply: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(reply["changes"].as_array().is_some_and(|c| !c.is_empty()));
    // Without git on PATH init stops, even with --skip-checks.
    let empty = tempfile::tempdir()?;
    let out = run(empty.path(), Some(""), &["--skip-checks"])?;
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("git is not installed"), "{text}");
    Ok(())
}

fn init_installs_skill_and_runs_record_auth() -> Result<()> {
    let repo = RepoFixture::new("")?;
    fs::write(repo.path("repo/AGENTS.md"), "# Rules\n")?;
    let first = repo.cli(0, &["init", "--verbose"])?;
    assert!(
        first.contains(".claude/skills/agengo/SKILL.md: created"),
        "{first}"
    );
    assert!(first.contains("AGENTS.md: updated"), "{first}");
    let skill = fs::read_to_string(repo.path("repo/.agents/skills/agengo/SKILL.md"))?;
    assert!(skill.starts_with("---\nname: agengo\n"));
    let agents = fs::read_to_string(repo.path("repo/AGENTS.md"))?;
    assert!(
        agents.starts_with("# Rules\n\n<!-- agengo:begin -->"),
        "{agents}"
    );
    let again = repo.cli(0, &["init", "--verbose"])?;
    assert_eq!(again.matches(": unchanged").count(), 5, "{again}");
    assert!(repo.path("repo/.agengo/plans").is_dir());

    // Runs default to the subscription login, and resume reads the stored mode.
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 0, &[])?;
    assert_eq!(repo.status()?["run"]["auth"], "subscription");

    // Without --id a plan in .agengo/plans names the run, and the command
    // says which agent and limits it uses before any agent starts.
    let named = repo.write_plan(
        "repo/.agengo/plans/p1-greet.json",
        &plan(vec![task("b", "out/b.txt", &[])]),
    )?;
    let adapter = env::current_exe()?;
    let adapter = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let args = [
        "run",
        &named,
        "--agent",
        adapter,
        "--builder-handoff",
        "worktree",
    ];
    let output = repo.cli_output(&args)?;
    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("agengo: run p1-greet · agent "), "{stderr}");
    assert!(stderr.contains("(subscription login) · handoff worktree · jobs 1 · review limit 3 · gate limit 2 · timeout 900s per attempt"), "{stderr}");
    let status: Value = serde_json::from_str(&repo.cli(0, &["status", "p1-greet", "--json"])?)?;
    assert_eq!(status["run"]["state"], "done");
    // Watching a finished run prints it once with the cost so far and stops.
    let watched = repo.cli(0, &["status", "p1-greet", "--watch", "--interval", "1"])?;
    assert!(
        watched.contains("--- p1-greet · watching for 0m"),
        "{watched}"
    );
    assert!(watched.contains("- So far: "), "{watched}");
    assert!(
        watched.contains("- Watch ends: the run is done."),
        "{watched}"
    );
    repo.cli(2, &["status", "p1-greet", "--watch", "--json"])?;
    repo.cli(2, &["status", "p1-greet", "--interval", "1"])?;
    let error = repo.cli(1, &args)?;
    assert!(
        error.contains("run already exists: p1-greet (named after the plan file)"),
        "{error}"
    );
    Ok(())
}

fn usage_is_recorded_per_attempt() -> Result<()> {
    let repo = RepoFixture::new("")?;
    repo.start(
        &plan(vec![
            task("a", "out/a.txt", &[]),
            task("b", "out/b.txt", &[]),
        ]),
        0,
        &["--jobs", "2"],
    )?;
    let status = repo.status()?;
    let attempts = status["attempts"].as_array().context("missing attempts")?;
    let build = attempts
        .iter()
        .find(|attempt| attempt["role"] == "build")
        .context("missing build")?;
    assert_eq!(
        build["usage"],
        json!({"input_tokens":100,"output_tokens":20,"cache_read_tokens":5,
            "cost_usd":0.25,"model":"fixture-model"})
    );
    assert!(
        build["result"].get("usage").is_none(),
        "usage is kept out of the result"
    );
    let review = attempts
        .iter()
        .find(|attempt| attempt["role"] == "review")
        .context("missing review")?;
    assert!(
        review.get("usage").is_none(),
        "unreported usage stays absent"
    );

    let metrics: Value = serde_json::from_str(&repo.cli(0, &["metrics", "demo", "--json"])?)?;
    let role = |name: &str| {
        metrics["roles"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["role"] == name).cloned())
            .unwrap_or_default()
    };
    assert_eq!(role("build")["input_tokens"], 200);
    assert_eq!(role("build")["metered_count"], 2);
    assert_eq!(role("review")["metered_count"], 0);
    assert!(role("review").get("input_tokens").is_none());
    assert_eq!(metrics["usage_total"]["output_tokens"], 40);
    assert_eq!(metrics["usage_total"]["cost_usd"], 0.5);
    assert_eq!(metrics["tasks"][0]["input_tokens"], 100);
    let text = repo.cli(0, &["metrics", "demo"])?;
    assert!(
        text.contains("- Total · tokens in 200, out 40, cache read 10 · $0.5000"),
        "{text}"
    );
    Ok(())
}

fn metrics_all_aggregates_runs() -> Result<()> {
    let repo = RepoFixture::new("")?;
    repo.start(&plan(vec![task("a", "out/a.txt", &[])]), 0, &[])?;
    let second = repo.write_plan(
        "second.json",
        &plan(vec![
            task("a", "out/a.txt", &[]),
            task("b", "out/b.txt", &[]),
        ]),
    )?;
    let adapter = env::current_exe()?;
    let adapter = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    repo.cli(
        0,
        &[
            "run",
            &second,
            "--id",
            "other",
            "--agent",
            adapter,
            "--builder-handoff",
            "worktree",
        ],
    )?;

    let per_run = |id: &str| -> Result<Value> {
        Ok(serde_json::from_str(
            &repo.cli(0, &["metrics", id, "--json"])?,
        )?)
    };
    let (demo, other) = (per_run("demo")?, per_run("other")?);
    let all: Value = serde_json::from_str(&repo.cli(0, &["metrics", "--all", "--json"])?)?;
    let runs = all["runs"].as_array().context("missing runs")?;
    assert_eq!(runs.len(), 2);
    let mut attempts = 0;
    let mut cost = 0.0;
    for (row, (single, tasks)) in runs.iter().zip([(&demo, 1), (&other, 2)]) {
        assert_eq!(row["run_id"], single["run_id"]);
        assert_eq!(row["state"], "done");
        assert_eq!(row["tasks"], tasks);
        let expected: i64 = single["tasks"]
            .as_array()
            .context("missing tasks")?
            .iter()
            .filter_map(|task| task["agent_attempts"].as_i64())
            .sum();
        assert_eq!(row["agent_attempts"], expected);
        assert_eq!(row["agent_attempts"], 2 * tasks);
        assert_eq!(row["cost_usd"], single["usage_total"]["cost_usd"]);
        assert_eq!(
            row["first_review_pass_rate"],
            single["reliability"]["first_review_pass_rate"]
        );
        assert_eq!(row["gate_failures"], single["reliability"]["gate_failures"]);
        attempts += expected;
        cost += row["cost_usd"].as_f64().context("missing cost")?;
    }
    let combined = &all["combined"];
    assert_eq!(combined["runs"], 2);
    assert_eq!(combined["tasks"], 3);
    assert_eq!(combined["agent_attempts"], attempts);
    assert_eq!(combined["agent_attempts"], 6);
    assert_eq!(combined["cost_usd"], cost);
    assert_eq!(combined["cost_usd"], 0.75);
    assert_eq!(combined["first_review_pass_rate"], 1.0);
    let model = &all["by_model"][0];
    assert_eq!(model["model"], "fixture-model");
    assert_eq!(model["runs"], 2);
    assert_eq!(model["attempts"], 3);
    assert_eq!(model["tasks_first_built"], 3);

    let text = repo.cli(0, &["metrics", "--all"])?;
    assert!(text.contains("[METRICS] all runs"), "{text}");
    assert!(text.contains("- Run other (done) · 2 tasks"), "{text}");
    assert!(
        text.contains("- Combined · 2 runs · 3 tasks · 6 agent attempts"),
        "{text}"
    );
    // Clap reports a usage error with exit code 2.
    for args in [&["metrics"][..], &["metrics", "demo", "--all"]] {
        repo.cli(2, args)?;
    }
    Ok(())
}

/// Runs only with AGENGO_CLAUDE_E2E=1 because it calls the Claude API.
fn spec_interview_reaches_an_approved_spec() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let spec_path = repo.path("repo/.agengo/spec.yaml");
    let read =
        || -> Result<Value> { Ok(serde_yaml_ng::from_str(&fs::read_to_string(&spec_path)?)?) };
    let ids = |spec: &Value| -> Vec<String> {
        spec["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|q| {
                format!(
                    "{}:{}",
                    q["id"].as_str().unwrap_or(""),
                    q["category"].as_str().unwrap_or("")
                )
            })
            .collect()
    };

    // Round 1: invalid questions are dropped and the five most important kept.
    let output = repo.cli(2, &["spec", "--idea", "Shop sales app", "--agent", agent])?;
    assert!(
        output.contains("Q-1 [scope · high] Who records sales?"),
        "{output}"
    );
    assert!(output.contains("★ recommended"), "{output}");
    let spec = read()?;
    assert_eq!(
        ids(&spec),
        [
            "Q-1:scope",
            "Q-2:actors",
            "Q-3:quality",
            "Q-4:flow",
            "Q-5:data"
        ]
    );
    assert_eq!(spec["rounds"], 1);
    assert_eq!(spec["approved"], Value::Null);
    assert!(
        fs::read_to_string(&spec_path)?.starts_with("schema_version: 1\nidea: Shop sales app\n")
    );

    let error = repo.cli(1, &["spec", "--idea", "Shop sales app", "--agent", agent])?;
    assert!(error.contains("already exists"), "{error}");
    let error = repo.cli(
        1,
        &[
            "spec",
            ".agengo/spec.yaml",
            "--answer",
            "Q-9=A",
            "--agent",
            agent,
        ],
    )?;
    assert!(error.contains("Q-9 is not an open question"), "{error}");
    let error = repo.cli(1, &["spec", ".agengo/spec.yaml", "--approve"])?;
    assert!(
        error.contains("R1: answer the high-impact questions Q-1, Q-2, Q-3"),
        "{error}"
    );

    // Round 2: answers are recorded with their source; new IDs keep counting.
    repo.cli(
        2,
        &[
            "spec",
            ".agengo/spec.yaml",
            "--answer",
            "Q-1=B",
            "--answer",
            "Q-2=yes",
            "--answer",
            "Q-3=Only during opening hours",
            "--agent",
            agent,
        ],
    )?;
    let spec = read()?;
    assert_eq!(ids(&spec), ["Q-6:scope", "Q-7:integration"]);
    let sources: Vec<_> = spec["clarifications"]
        .as_array()
        .context("clarifications")?
        .iter()
        .map(|item| {
            format!(
                "{}:{}",
                item["id"].as_str().unwrap_or(""),
                item["source"].as_str().unwrap_or("")
            )
        })
        .collect();
    assert_eq!(sources, ["Q-1:option", "Q-2:recommended", "Q-3:free"]);
    assert_eq!(spec["actors"], json!(["shop owner", "staff"]));

    // Without answers nothing is sent to the agent.
    let shown = repo.cli(2, &["spec", ".agengo/spec.yaml", "--json"])?;
    let summary: Value = serde_json::from_str(&shown)?;
    assert_eq!(summary["round"], 2);
    assert_eq!(summary["readiness"]["ready"], false);

    // Round 3: --proceed takes the recommendations and finalizes.
    let output = repo.cli(
        0,
        &["spec", ".agengo/spec.yaml", "--proceed", "--agent", agent],
    )?;
    assert!(output.contains("ready to approve"), "{output}");
    assert!(output.contains("Assumed A-1"), "{output}");
    let spec = read()?;
    assert_eq!(spec["questions"], json!([]));
    assert_eq!(spec["rounds"], 3);
    assert_eq!(spec["clarifications"].as_array().map(Vec::len), Some(5));

    let output = repo.cli(0, &["spec", ".agengo/spec.yaml", "--approve"])?;
    assert!(output.contains("approved"), "{output}");
    let spec = read()?;
    assert!(spec["approved"]["digest"]
        .as_str()
        .is_some_and(|digest| digest.starts_with("sha256:")));
    let summary: Value =
        serde_json::from_str(&repo.cli(0, &["spec", ".agengo/spec.yaml", "--json"])?)?;
    assert_eq!(summary["approved"], true);

    // A hand edit after approval invalidates it.
    let edited = fs::read_to_string(&spec_path)?.replace("under 30 seconds", "under 10 seconds");
    fs::write(&spec_path, edited)?;
    let summary: Value =
        serde_json::from_str(&repo.cli(0, &["spec", ".agengo/spec.yaml", "--json"])?)?;
    assert_eq!(summary["approved"], false);
    assert_eq!(summary["readiness"]["ready"], true);

    // Roles files written before `specify` existed still load.
    let roles = repo.path("roles");
    fs::create_dir(&roles)?;
    let builtin = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/specs/roles.yaml"))?;
    let start = builtin.find("  specify:").context("specify role")?;
    let end = builtin.find("  verify:").context("verify role")?;
    fs::write(
        roles.join("roles.yaml"),
        format!("{}{}", &builtin[..start], &builtin[end..]),
    )?;
    for prompt in [
        "plan",
        "build",
        "build-worktree",
        "build-commit",
        "review",
        "review-integrated",
        "verify",
    ] {
        fs::create_dir_all(roles.join("prompts"))?;
        fs::copy(
            format!("{}/specs/prompts/{prompt}.md", env!("CARGO_MANIFEST_DIR")),
            roles.join(format!("prompts/{prompt}.md")),
        )?;
    }
    let listed = repo.cli(
        0,
        &[
            "roles",
            "--file",
            roles.join("roles.yaml").to_str().context("utf-8")?,
        ],
    )?;
    assert!(listed.contains("specify:"), "{listed}");
    Ok(())
}

fn spec_depth_sets_the_limits() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let summary = |output: &str| -> Result<Value> { Ok(serde_json::from_str(output)?) };

    // deep keeps every valid question of round 1 (six of eight).
    let deep = summary(&repo.cli(
        2,
        &[
            "spec",
            "--idea",
            "Shop sales app",
            "--depth",
            "deep",
            "-o",
            "deep.yaml",
            "--json",
            "--agent",
            agent,
        ],
    )?)?;
    assert_eq!(deep["depth"], "deep");
    assert_eq!(deep["questions"].as_array().map(Vec::len), Some(6));

    // quick keeps three and finishes in round 2.
    let quick = summary(&repo.cli(
        2,
        &[
            "spec",
            "--idea",
            "Shop sales app",
            "--depth",
            "quick",
            "--json",
            "--agent",
            agent,
        ],
    )?)?;
    assert_eq!(quick["questions"].as_array().map(Vec::len), Some(3));
    let output = repo.cli(
        0,
        &[
            "spec",
            ".agengo/spec.yaml",
            "--answer",
            "Q-1=B",
            "--answer",
            "Q-2=yes",
            "--answer",
            "Q-3=Only during opening hours",
            "--agent",
            agent,
        ],
    )?;
    assert!(output.contains("round 2 of 2 (quick depth)"), "{output}");
    let spec: Value =
        serde_yaml_ng::from_str(&fs::read_to_string(repo.path("repo/.agengo/spec.yaml"))?)?;
    assert_eq!(spec["questions"], json!([]));
    assert_eq!(spec["depth"], "quick");

    // Changing the depth of an existing spec is saved without calling the agent.
    let changed = summary(&repo.cli(
        0,
        &["spec", ".agengo/spec.yaml", "--depth", "deep", "--json"],
    )?)?;
    assert_eq!(changed["depth"], "deep");
    Ok(())
}

/// An approved spec written by hand: US-1 (P1) has FR-1 and FR-2, US-2 (P2)
/// has FR-3.
fn approved_spec(repo: &RepoFixture) -> Result<()> {
    let spec = json!({
        "schema_version":1, "idea":"Shop sales app", "problem":"Sales are lost",
        "actors":["shop owner"],
        "stories":[
            {"id":"US-1","priority":"P1","title":"Record a sale","scenarios":["Given stock, When I sell, Then stock drops"]},
            {"id":"US-2","priority":"P2","title":"Daily report","scenarios":["Given sales, When I open the report, Then I see totals"]}],
        "requirements":[
            {"id":"FR-1","story":"US-1","text":"Record a sale"},
            {"id":"FR-2","story":"US-1","text":"Lower the stock"},
            {"id":"FR-3","story":"US-2","text":"Show daily totals"}],
        "success_criteria":[{"id":"SC-1","text":"A sale takes under 30 seconds"}],
        "out_of_scope":["Online payment"], "constraints":[], "assumptions":[], "feasibility":[],
        "questions":[], "clarifications":[], "depth":"standard", "rounds":1,
        "questions_issued":0, "approved":null,
    });
    fs::write(
        repo.path("repo/spec.yaml"),
        serde_json::to_vec_pretty(&spec)?,
    )?;
    repo.cli(0, &["spec", "spec.yaml", "--approve"])?;
    Ok(())
}

fn a_planner_slash_is_trimmed_and_an_invalid_draft_is_repaired_once() -> Result<()> {
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    // `out/` is accepted as `out` without a second planner call.
    let slash = RepoFixture::new("slash")?;
    approved_spec(&slash)?;
    let draft: Value =
        serde_json::from_str(&slash.cli(0, &["plan", "--spec", "spec.yaml", "--agent", agent])?)?;
    assert_eq!(draft["tasks"][0]["owns"], json!(["out"]));
    // An invalid first draft is sent back with the error and fixed.
    let repair = RepoFixture::new("repair")?;
    approved_spec(&repair)?;
    let draft: Value =
        serde_json::from_str(&repair.cli(0, &["plan", "--spec", "spec.yaml", "--agent", agent])?)?;
    assert_eq!(draft["tasks"][0]["owns"], json!(["out/a.txt"]));
    Ok(())
}

fn plan_from_spec_is_traced() -> Result<()> {
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;

    // A plan that leaves a P1 requirement unchecked is rejected.
    let gap = RepoFixture::new("spec-gap")?;
    approved_spec(&gap)?;
    let error = gap.cli(1, &["plan", "--spec", "spec.yaml", "--agent", agent])?;
    assert!(
        error.contains("C2: no acceptance criterion checks FR-2"),
        "{error}"
    );

    let repo = RepoFixture::new("spec")?;
    approved_spec(&repo)?;
    let draft: Value =
        serde_json::from_str(&repo.cli(0, &["plan", "--spec", "spec.yaml", "--agent", agent])?)?;
    assert_eq!(draft["spec"]["path"], "spec.yaml");
    assert_eq!(draft["spec"]["stories"], json!(["US-1"]));
    assert!(draft["spec"]["digest"]
        .as_str()
        .is_some_and(|digest| digest.starts_with("sha256:")));
    let acceptance = &draft["tasks"][0]["acceptance"];
    assert_eq!(acceptance[1]["refs"], json!(["FR-2"]));
    // Empty refs are dropped; the criterion keeps its ID.
    assert_eq!(acceptance[2], json!({"id":"AC-3","text":"File is present"}));

    // A story selection that matches nothing is an error.
    let error = repo.cli(
        1,
        &[
            "plan",
            "--spec",
            "spec.yaml",
            "--stories",
            "P3",
            "--agent",
            agent,
        ],
    )?;
    assert!(error.contains("no story in the spec matches P3"), "{error}");

    // The run keeps the spec, and the reviewer receives the requirements.
    repo.start(&draft, 0, &[])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["spec"]["path"], "spec.yaml");
    let text = repo.cli(0, &["status", "demo"])?;
    assert!(text.contains("- Spec: spec.yaml (sha256:"), "{text}");
    assert!(text.contains("stories US-1"), "{text}");

    // Editing the spec after approval invalidates plans drafted from it.
    let plan_path = repo.write_plan("traced.json", &draft)?;
    // The approver sees the planner's medium and high assumptions.
    assert_eq!(draft["assumptions"].as_array().map(Vec::len), Some(2));
    let brief = repo.cli(0, &["plan", "--file", &plan_path, "--brief"])?;
    assert!(brief.contains("1 assumption to confirm"), "{brief}");
    assert!(
        brief.contains("- Assumed [medium]: Sales are kept in a local file (if wrong: Storage moves to a database)"),
        "{brief}"
    );
    assert!(!brief.contains("lower case"), "{brief}");
    let edited =
        fs::read_to_string(repo.path("repo/spec.yaml"))?.replace("Lower the stock", "Lower stock");
    fs::write(repo.path("repo/spec.yaml"), edited)?;
    let error = repo.cli(1, &["plan", "--file", &plan_path])?;
    assert!(error.contains("C0:"), "{error}");

    // Refs without a spec are rejected.
    let mut loose = draft.clone();
    loose.as_object_mut().context("plan object")?.remove("spec");
    let loose_path = repo.write_plan("loose.json", &loose)?;
    let error = repo.cli(1, &["plan", "--file", &loose_path])?;
    assert!(
        error.contains("acceptance refs need the plan's spec field"),
        "{error}"
    );
    Ok(())
}

/// A planner question about a spec is answered in the spec, not in the plan.
fn plan_questions_go_back_to_the_spec() -> Result<()> {
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let repo = RepoFixture::new("spec-question")?;
    approved_spec(&repo)?;
    let plan = ["plan", "--spec", "spec.yaml", "--agent", agent];

    // The draft still prints, but exit code 2 says it cannot run yet, and
    // the questions come with the commands that answer them.
    let draft: Value = serde_json::from_str(&repo.cli(2, &plan)?)?;
    assert_eq!(
        draft["questions"],
        json!(["Must every sale print a receipt?"])
    );
    let output = repo.cli_output(&plan)?;
    assert_eq!(output.status.code(), Some(2));
    let guidance = String::from_utf8(output.stderr)?;
    for expected in [
        "the planner needs 1 answer before this plan can run",
        "1. Must every sale print a receipt?",
        "agengo spec spec.yaml --decision",
        "agengo plan --spec spec.yaml --approve-spec <code>",
        "revises this draft instead of starting over",
        "--context",
    ] {
        assert!(guidance.contains(expected), "{guidance}");
    }
    let brief = repo.cli(
        2,
        &["plan", "--spec", "spec.yaml", "--agent", agent, "--brief"],
    )?;
    assert!(brief.contains("agengo spec --decision"), "{brief}");

    // The decision revises the spec, which needs approving again.
    let decision = [
        "spec",
        "spec.yaml",
        "--decision",
        "Receipts are not printed",
        "--agent",
        agent,
    ];
    // It shows what the decision changed and the code that approves exactly
    // this version.
    let shown = repo.cli(0, &decision)?;
    assert!(shown.contains("Changed this round:"), "{shown}");
    assert!(
        shown.contains("+ out_of_scope: Printed receipts"),
        "{shown}"
    );
    let code = shown
        .split_once("--approve-spec ")
        .map(|(_, rest)| rest[..8].to_owned())
        .context("approval code missing")?;
    let spec: Value = serde_yaml_ng::from_str(&fs::read_to_string(repo.path("repo/spec.yaml"))?)?;
    assert_eq!(spec["approved"], Value::Null);
    assert_eq!(spec["questions_issued"], 1);
    assert_eq!(
        spec["clarifications"],
        json!([{"round":2, "id":"Q-1", "question":"Decision made after the interview",
            "answer":"Receipts are not printed", "source":"free"}])
    );
    let error = repo.cli(1, &plan)?;
    assert!(error.contains("is not approved"), "{error}");
    let error = repo.cli(
        1,
        &["spec", "spec.yaml", "--decision", " ", "--agent", agent],
    )?;
    assert!(
        error.contains("decision must be a nonempty string"),
        "{error}"
    );

    // A code for another version approves nothing.
    let mut approve = plan.to_vec();
    approve.extend(["--approve-spec", "000000"]);
    let error = repo.cli(1, &approve)?;
    assert!(
        error.contains("changed since approval code 000000"),
        "{error}"
    );
    approve[6] = "00";
    let error = repo.cli(1, &approve)?;
    assert!(error.contains("is not valid"), "{error}");

    // The right code approves the spec and drafts again in one step; the
    // planner revises its kept draft with the decision (the adapter checks).
    approve[6] = &code;
    let draft: Value = serde_json::from_str(&repo.cli(0, &approve)?)?;
    assert!(draft.get("questions").is_none(), "{draft}");
    assert_eq!(draft["spec"]["stories"], json!(["US-1"]));
    let spec: Value = serde_yaml_ng::from_str(&fs::read_to_string(repo.path("repo/spec.yaml"))?)?;
    assert!(spec["approved"]["digest"]
        .as_str()
        .is_some_and(|digest| digest.starts_with(&format!("sha256:{code}"))));
    // The complete plan ends the exchange, so no draft is kept.
    let drafts = repo.path("repo/.git/agengo/drafts");
    assert_eq!(fs::read_dir(drafts)?.count(), 0);
    Ok(())
}

fn principles_reach_the_agents() -> Result<()> {
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let repo = RepoFixture::new("principles")?;
    let first = repo.cli(0, &["init", "--verbose"])?;
    assert!(first.contains(".agengo/principles.md: created"), "{first}");
    let path = repo.path("repo/.agengo/principles.md");
    let template = fs::read_to_string(&path)?;
    assert!(template.contains("## Commands"), "{template}");

    fs::write(
        &path,
        // Line endings depend on the checkout, so match the heading alone.
        template.replacen(
            "## Commands",
            "## Commands\n\nRun the tests with python3 -m unittest.\n",
            1,
        ),
    )?;
    let again = repo.cli(0, &["init", "--verbose"])?;
    assert!(
        again.contains(".agengo/principles.md: unchanged"),
        "{again}"
    );
    assert!(fs::read_to_string(&path)?.contains("python3 -m unittest"));

    // The fixture adapter checks that both agents receive the principles.
    repo.cli(2, &["spec", "--idea", "Shop sales app", "--agent", agent])?;
    approved_spec(&repo)?;
    repo.cli(0, &["plan", "--spec", "spec.yaml", "--agent", agent])?;
    Ok(())
}

/// Scripts named like the agents, so that they count as installed. They are
/// never run: every command here stops before starting an agent.
/// Put a program that prints its version in `directory` for each name: a shell
/// script on Unix, a `.cmd` file on Windows (found through `PATHEXT`).
fn install_agents(directory: &std::path::Path, names: &[&str]) -> Result<()> {
    fs::create_dir_all(directory)?;
    for name in names {
        #[cfg(unix)]
        {
            let path = directory.join(name);
            fs::write(&path, "#!/bin/sh\necho \"$0 1.0\"\n")?;
            fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        }
        #[cfg(windows)]
        fs::write(
            directory.join(format!("{name}.cmd")),
            "@echo off\r\necho %~f0 1.0\r\n",
        )?;
    }
    Ok(())
}

/// A Claude Code that says it is logged out stops `run` before any step,
/// with the command that fixes it.
#[cfg(unix)]
fn run_stops_when_claude_is_logged_out() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let bin = repo.path("bin");
    fs::create_dir_all(&bin)?;
    let claude = bin.join("claude");
    fs::write(&claude, "#!/bin/sh\necho '{\"loggedIn\": false}'\n")?;
    fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    let plan = repo.write_plan("plan.json", &plan(vec![task("a", "out/a.txt", &[])]))?;
    let refused = repo.cli_with_agents(&bin, &["run", &plan, "--id", "demo"])?;
    let message = text_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert!(
        message.contains("not logged in") && message.contains("/login"),
        "{message}"
    );
    assert!(repo.status().is_err(), "no run was created");
    Ok(())
}

#[cfg(not(unix))]
fn run_stops_when_claude_is_logged_out() -> Result<()> {
    Ok(())
}

/// `--sandbox strict` with an agent whose sandbox cannot be enforced stops
/// `plan` and `run` before they do any work or start the agent.
#[cfg(unix)]
fn strict_sandbox_refuses_before_any_agent_starts() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let marker = repo.path("started");
    let agent = repo.path("custom-agent");
    fs::write(
        &agent,
        format!(
            "#!/bin/sh\ncase \"$1\" in --version) echo \"$0 1.0\";; *) touch '{}';; esac\n",
            marker.display()
        ),
    )?;
    fs::set_permissions(&agent, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    let agent = agent.to_str().context("path is not UTF-8")?;
    let plan_file = repo.write_plan("plan.json", &plan(vec![task("a", "out/a.txt", &[])]))?;
    let bin = repo.path("bin");
    fs::create_dir_all(&bin)?;
    for args in [
        vec![
            "--sandbox",
            "strict",
            "run",
            &plan_file,
            "--id",
            "demo",
            "--agent",
            agent,
        ],
        vec![
            "--sandbox",
            "strict",
            "plan",
            "--goal",
            "build a thing",
            "--agent",
            agent,
        ],
    ] {
        let refused = repo.cli_with_agents(&bin, &args)?;
        let message = text_of(&refused);
        assert_eq!(refused.status.code(), Some(1), "{message}");
        assert!(message.contains("--sandbox strict needs"), "{message}");
    }
    assert!(!marker.exists(), "the agent was started");
    assert!(repo.status().is_err(), "no run was created");
    Ok(())
}

#[cfg(not(unix))]
fn strict_sandbox_refuses_before_any_agent_starts() -> Result<()> {
    Ok(())
}

fn text_of(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// With one agent installed it is used; with several, agengo stops and says
/// how to choose; `agent use` keeps the choice for the repository.
fn agent_is_chosen_from_what_is_installed() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let bin = repo.path("bin");

    install_agents(&bin, &["codex"])?;
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(
        shown.contains("- codex: found") && shown.contains("- claude: not found"),
        "{shown}"
    );
    assert!(
        shown.contains("Commands will use: codex (the only agent installed)"),
        "{shown}"
    );

    install_agents(&bin, &["claude"])?;
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(
        shown.contains("Several are installed (claude, codex)"),
        "{shown}"
    );
    let plan = repo.write_plan("plan.json", &plan(vec![task("a", "out/a.txt", &[])]))?;
    let refused = repo.cli_with_agents(&bin, &["run", &plan, "--id", "demo"])?;
    let message = text_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert!(
        message.contains("several agents are installed (claude, codex)")
            && message.contains("`agengo agent use claude`"),
        "{message}"
    );
    assert!(repo.status().is_err(), "no run was created");

    let chosen = text_of(&repo.cli_with_agents(&bin, &["agent", "use", "codex"])?);
    assert!(chosen.contains("now uses codex"), "{chosen}");
    assert_eq!(
        fs::read_to_string(repo.path("repo/.agengo/config.yaml"))?,
        "agent: codex\n"
    );
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(
        shown.contains("Commands will use: codex (.agengo/config.yaml)"),
        "{shown}"
    );

    let set = repo.cli_with_agents(&bin, &["config", "set", "think.effort", "high"])?;
    assert!(set.status.success(), "{}", text_of(&set));
    let bad = repo.cli_with_agents(&bin, &["config", "set", "think.effort", "extreme"])?;
    assert_eq!(bad.status.code(), Some(1), "{}", text_of(&bad));
    let shown = text_of(&repo.cli_with_agents(&bin, &["config"])?);
    assert!(
        shown.contains("agent: codex") && shown.contains("think: model (agent's own), effort high"),
        "{shown}"
    );

    // A name that is neither known nor an executable is refused, and `auto`
    // undoes the choice.
    let unknown = repo.cli_with_agents(&bin, &["agent", "use", "nope"])?;
    assert!(!unknown.status.success());
    assert!(text_of(&unknown).contains("agent executable not found: nope"));
    repo.cli_with_agents(&bin, &["agent", "use", "auto"])?;
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(shown.contains("Several are installed"), "{shown}");
    Ok(())
}

/// Inside Claude Code or Codex the agent running the command is the default
/// when several are installed, `init` names it without storing it, and
/// anything the user chose beats it.
fn host_agent_is_used_but_not_stored_by_init() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let bin = repo.path("bin");
    install_agents(&bin, &["claude", "codex"])?;

    let shown =
        text_of(&repo.cli_with_agents_in(&bin, &["agent"], &[("CODEX_THREAD_ID", "t-1")])?);
    assert!(
        shown.contains("Commands will use: codex (the agent running this command)"),
        "{shown}"
    );
    let shown = text_of(&repo.cli_with_agents_in(&bin, &["agent"], &[("CLAUDECODE", "1")])?);
    assert!(
        shown.contains("Commands will use: claude (the agent"),
        "{shown}"
    );
    // Two agents at once are not guessed.
    let shown = text_of(&repo.cli_with_agents_in(
        &bin,
        &["agent"],
        &[("CLAUDECODE", "1"), ("CODEX_CI", "1")],
    )?);
    assert!(shown.contains("Several are installed"), "{shown}");

    // `init` says which agent commands will use but writes nothing about it:
    // the config file is committed and shared, so one person's host must not
    // choose for everyone.
    let init = repo.cli_with_agents_in(
        &bin,
        &["init", "--skip-checks"],
        &[("CODEX_THREAD_ID", "t-1")],
    )?;
    assert!(init.status.success(), "{}", text_of(&init));
    assert!(
        text_of(&init).contains("Agent      codex"),
        "{}",
        text_of(&init)
    );
    assert!(!repo.path("repo/.agengo/config.yaml").exists());
    // Without a host and without a terminal, init asks nothing and prints
    // the one command that fixes it.
    let init = repo.cli_with_agents(&bin, &["init", "--skip-checks"])?;
    assert!(
        text_of(&init).contains("Agent      run `agengo agent use claude`"),
        "{}",
        text_of(&init)
    );
    assert!(!repo.path("repo/.agengo/config.yaml").exists());
    // Later, from a plain terminal with two agents installed, nothing is
    // chosen for the person.
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(shown.contains("Several are installed"), "{shown}");
    // A choice kept for this clone (in the Git folder, never committed) is
    // used, AGENGO_AGENT beats it, and `agent use` replaces it.
    fs::create_dir_all(repo.path("repo/.git/agengo"))?;
    fs::write(repo.path("repo/.git/agengo/agent"), "codex\n")?;
    let shown = text_of(&repo.cli_with_agents(&bin, &["agent"])?);
    assert!(
        shown.contains("Commands will use: codex (this clone"),
        "{shown}"
    );
    let shown =
        text_of(&repo.cli_with_agents_in(&bin, &["agent"], &[("AGENGO_AGENT", "claude")])?);
    assert!(
        shown.contains("Commands will use: claude (AGENGO_AGENT)"),
        "{shown}"
    );
    repo.cli_with_agents(&bin, &["agent", "use", "claude"])?;
    assert!(!repo.path("repo/.git/agengo/agent").exists());
    Ok(())
}

/// A run that stopped can continue with another agent: `resume --agent`
/// stores the new one, and it is the one that finishes the run.
fn resume_can_continue_with_another_agent() -> Result<()> {
    let repo = RepoFixture::new("crash-once")?;
    repo.launch(&plan(vec![task("a", "out/a.txt", &[])]), 2, "commit", &[])?;
    let started_with = repo.status()?["run"]["agent"].as_str().map(str::to_owned);
    let status = repo.status()?;
    let code = status["requests"][0]["code"]
        .as_str()
        .context("missing code")?
        .to_owned();
    repo.cli(
        0,
        &[
            "respond",
            "demo",
            &code,
            "--choice",
            "A",
            "--note",
            "Switch agent",
        ],
    )?;

    // The same adapter under another name stands for another agent.
    #[cfg(unix)]
    let other = {
        let other = repo.path("other-agent");
        std::os::unix::fs::symlink(env::current_exe()?, &other)?;
        other
    };
    #[cfg(windows)]
    let other = {
        // Creating symbolic links needs a privilege on Windows: copy instead.
        let other = repo.path("other-agent.exe");
        fs::copy(env::current_exe()?, &other)?;
        other
    };
    let other = other.to_str().context("path is not UTF-8")?;
    repo.cli(0, &["resume", "demo", "--agent", other])?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(status["run"]["agent"], other);
    assert_ne!(started_with.as_deref(), Some(other));

    // The flag cannot be combined with --task.
    let refused = repo.cli_output(&["resume", "demo", "--agent", other, "--task", "a"])?;
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("cannot be used with"));
    Ok(())
}

fn a_plan_naming_a_program_nothing_provides_stops_before_any_agent_runs() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let mut missing = task("a", "out/a.txt", &[]);
    missing["verify"] = json!([["agengo-no-such-program", "--check"]]);
    let path = repo.write_plan("plan.json", &plan(vec![missing]))?;
    let adapter = env::current_exe()?;
    let adapter = adapter.to_str().context("path is not UTF-8")?;
    let output = repo.cli_output(&["run", &path, "--id", "demo", "--agent", adapter])?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the plan cannot run here") && stderr.contains("`agengo-no-such-program`"),
        "{stderr}"
    );
    // No run was created.
    let status = repo.cli_output(&["status", "demo"])?;
    assert!(!status.status.success());
    Ok(())
}

fn claude_code_end_to_end() -> Result<()> {
    if env::var("AGENGO_CLAUDE_E2E").as_deref() != Ok("1") {
        println!("(skipped: set AGENGO_CLAUDE_E2E=1 to call Claude Code)");
        return Ok(());
    }
    let repo = RepoFixture::new("")?;
    let mut document = plan(vec![json!({
        "id":"hello", "goal":"Create hello.txt containing exactly the line \"hello world\".",
        "owns":["hello.txt"], "acceptance":["hello.txt contains the line hello world"],
        "verify":[["grep","-qx","hello world","hello.txt"]]
    })]);
    document["final_verify"] = json!([["grep", "-qx", "hello world", "hello.txt"]]);
    document["quality"] = json!({"python_duplicates":"off"});
    let path = repo.write_plan("plan.json", &document)?;
    repo.cli_without_fixture(
        0,
        &[
            "run",
            &path,
            "--id",
            "demo",
            "--timeout",
            "600",
            "--agent",
            "claude",
        ],
    )?;
    let status = repo.status()?;
    assert_eq!(status["run"]["state"], "done");
    assert_eq!(repo.git(&["show", "agengo/demo:hello.txt"])?, "hello world");
    let metered = status["attempts"]
        .as_array()
        .context("missing attempts")?
        .iter()
        .filter(|attempt| matches!(attempt["role"].as_str(), Some("build" | "review")))
        .all(|attempt| {
            attempt["usage"]["output_tokens"]
                .as_u64()
                .is_some_and(|tokens| tokens > 0)
                && attempt["usage"]["cost_usd"].is_number()
        });
    assert!(metered, "Claude Code attempts report tokens and cost");
    assert_eq!(repo.extra_worktrees()?, 0);
    Ok(())
}

/// A verify command that passes once the builder wrote out/a.txt.
/// Passes on its first call, fails on the second, passes afterwards.
fn write_flaky_checker(
    path: &std::path::Path,
    first: &std::path::Path,
    second: &std::path::Path,
) -> Result<()> {
    let (first, second) = (first.display(), second.display());
    if cfg!(windows) {
        let mut script = path.as_os_str().to_owned();
        script.push(".cmd");
        fs::write(
            script,
            format!(
                "@if exist \"{second}\" exit /b 0\r\n\
                 @if exist \"{first}\" (\r\n@type nul > \"{second}\"\r\n@exit /b 1\r\n)\r\n\
                 @type nul > \"{first}\"\r\n@exit /b 0\r\n"
            ),
        )?;
        return Ok(());
    }
    fs::write(
        path,
        format!(
            "#!/bin/sh\nif [ -e \"{second}\" ]; then exit 0; fi\n\
             if [ -e \"{first}\" ]; then : > \"{second}\"; exit 1; fi\n: > \"{first}\"\n"
        ),
    )?;
    #[cfg(unix)]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

fn write_output_checker(path: &std::path::Path) -> Result<()> {
    if cfg!(windows) {
        // Plans name the command without an extension; agengo finds the
        // .cmd through PATHEXT.
        let mut script = path.as_os_str().to_owned();
        script.push(".cmd");
        fs::write(
            script,
            "@for %%F in (out\\a.txt) do @if %%~zF GTR 0 exit /b 0\r\n@exit /b 1\r\n",
        )?;
        return Ok(());
    }
    fs::write(path, "#!/bin/sh\ntest -s out/a.txt\n")?;
    #[cfg(unix)]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

/// Lane S: the planner is told the lane, a plan of several tasks is refused,
/// and `go` suggests the lane for a small spec.
fn lane_single_drafts_one_task_and_go_suggests_it() -> Result<()> {
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let repo = RepoFixture::new("lane")?;
    approved_spec(&repo)?;
    let draft: Value = serde_json::from_str(&repo.cli(
        0,
        &[
            "plan",
            "--spec",
            "spec.yaml",
            "--lane",
            "single",
            "--agent",
            agent,
        ],
    )?)?;
    assert_eq!(draft["tasks"].as_array().map(Vec::len), Some(1));
    let many = RepoFixture::new("two-tasks")?;
    approved_spec(&many)?;
    // Even a second try returns two tasks, so lane single refuses the plan.
    let error = many.cli(
        1,
        &[
            "plan",
            "--spec",
            "spec.yaml",
            "--lane",
            "single",
            "--agent",
            agent,
        ],
    )?;
    assert!(
        error.contains("lane single needs a plan of exactly one task"),
        "{error}"
    );
    // Without --lane the same answer is a normal plan.
    many.cli(0, &["plan", "--spec", "spec.yaml", "--agent", agent])?;
    // `go` on an approved small spec with no plan suggests lane S.
    let go = RepoFixture::new("")?;
    approved_spec(&go)?;
    fs::create_dir_all(go.path("repo/.agengo"))?;
    fs::copy(go.path("repo/spec.yaml"), go.path("repo/.agengo/spec.yaml"))?;
    let report: Value = serde_json::from_str(&go.cli(0, &["go", "--json"])?)?;
    assert_eq!(report["stage"], "no_plan", "{report:#}");
    assert_eq!(report["lane"], "single", "{report:#}");
    assert_eq!(
        report["lane_reason"], "1 story and 2 requirements",
        "{report:#}"
    );
    assert!(
        report["commands"][0]
            .as_str()
            .is_some_and(|command| command.contains("--lane single")),
        "{report:#}"
    );
    Ok(())
}

fn go_does_the_next_step_and_stops_at_each_approval() -> Result<()> {
    let repo = RepoFixture::new("")?;
    let adapter = env::current_exe()?;
    let agent = adapter
        .to_str()
        .context("test executable path is not UTF-8")?;
    let report: Value = serde_json::from_str(&repo.cli(0, &["go", "--json"])?)?;
    assert_eq!(report["stage"], "no_spec");
    assert_eq!(report["phase"], "scope");
    let text = repo.cli(0, &["go"])?;
    assert!(
        text.contains("[GO] Step 1 of 2") && text.contains("agengo go \""),
        "{text}"
    );
    let text = repo.cli(2, &["go", "Shop sales app", "--agent", agent])?;
    assert!(text.contains("Q-1"), "{text}");
    assert!(repo.path("repo/.agengo/spec.yaml").exists());
    // The spec is not approved yet: go shows it again instead of moving on.
    let text = repo.cli(2, &["go"])?;
    assert!(text.contains("not approved yet"), "{text}");
    // An idea never replaces an existing spec.
    let error = repo.cli(1, &["go", "Another idea", "--agent", agent])?;
    assert!(error.contains("already exists"), "{error}");
    Ok(())
}
