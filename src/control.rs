use crate::{
    context,
    contract::{string_or_empty, text},
    engine::{holds, progress, reference, rows},
    frame::{Frame, Mode},
    plan::{Plan, Task},
    process::Repo,
    store::{code, notice_json, parse, request_kind, show, waivable, Store, HANDOFFS, NOTICES},
};
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// `status --watch`: prints the status and the cost so far every `interval`
/// seconds while an agengo process drives the run, and stops once the run is
/// delivered or failed, a request waits for a person, nothing drives the run,
/// or Ctrl+C is pressed. It only reads the state database.
pub fn watch(repo: &Repo, id: &str, interval: u64) -> Result<()> {
    use std::{sync::atomic::Ordering, thread, time::Duration, time::Instant};
    let started = Instant::now();
    loop {
        // A fresh connection each round sees what the coordinator committed.
        let store = Store::open(&repo.data)?;
        let elapsed = started.elapsed().as_secs();
        println!(
            "--- {id} · watching for {}m{:02}s",
            elapsed / 60,
            elapsed % 60
        );
        let transaction = store.0.unchecked_transaction()?;
        status(repo, &store, id, false)?;
        let spent = store
            .one(
                "SELECT COUNT(*) AS attempts, SUM(u.cost_usd) AS cost_usd FROM attempts a
                 LEFT JOIN attempt_usage u ON u.attempt_id=a.id WHERE a.run_id=?",
                &[&id],
            )?
            .unwrap_or_default();
        let run = store.run(id)?;
        let waiting = store
            .one(
                "SELECT 1 FROM notices WHERE run_id=? AND state='open'",
                &[&id],
            )?
            .is_some();
        transaction.commit()?;
        println!(
            "- So far: {} attempts{}",
            spent["attempts"].as_i64().unwrap_or(0),
            spent["cost_usd"]
                .as_f64()
                .map_or(String::new(), |cost| format!(
                    " · {}",
                    crate::usage::dollars(cost)
                ))
        );
        let state = string_or_empty(&run["state"]);
        if matches!(state, "done" | "final_failed" | "approval_rejected") {
            println!("- Watch ends: the run is {state}.");
            return Ok(());
        }
        if waiting {
            println!("- Watch ends: a request waits for you; see agengo inbox {id}.");
            return Ok(());
        }
        // The status above already printed the resume command.
        if !crate::store::is_driven(&repo.data, id)? {
            println!("- Watch ends: no agengo process is driving this run.");
            return Ok(());
        }
        drop(store);
        for _ in 0..interval {
            if crate::process::INTERRUPTED.load(Ordering::Relaxed) {
                return Ok(());
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}

/// The command that continues run `id` when it is marked `running` but no
/// agengo process drives it, for example because its coordinator was killed.
/// `None` while a coordinator holds the run's lock or the run is not
/// `running`. It only probes the lock; nothing is written (D5: agengo reports
/// and suggests, a person resumes).
pub fn undriven(data: &std::path::Path, run: &Value, id: &str) -> Result<Option<String>> {
    if run["state"] != "running" || crate::store::is_driven(data, id)? {
        return Ok(None);
    }
    Ok(Some(format!("agengo resume {id}")))
}

/// Everything `status` reads from the state database, once.
struct Snapshot {
    run: Value,
    plan: Plan,
    tasks: BTreeMap<String, Value>,
    notices: Vec<Value>,
    held: BTreeSet<String>,
    branch: Option<String>,
    spec: Option<Value>,
    resume: Option<String>,
}

impl Snapshot {
    fn read(repo: &Repo, store: &Store, id: &str) -> Result<Self> {
        let mut run = store.run(id)?;
        let resume = undriven(&repo.data, &run, id)?;
        run["builder_handoff"] = json!(store.handoff_mode(id)?);
        Ok(Self {
            plan: store.plan(&run)?,
            tasks: rows(store, id)?,
            notices: store.rows(&format!("{NOTICES} ORDER BY n.id"), &[&id])?,
            held: holds(store, id)?,
            branch: repo.current(&reference(id))?,
            spec: store.one(
                "SELECT path, digest, stories FROM run_specs WHERE run_id=?",
                &[&id],
            )?,
            resume,
            run,
        })
    }
}

pub fn status(repo: &Repo, store: &Store, id: &str, machine: bool) -> Result<()> {
    let snapshot = Snapshot::read(repo, store, id)?;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(&status_json(store, id, snapshot)?)?
        );
        return Ok(());
    }
    print_status(store, id, &snapshot)
}

/// The run as `status --json` reports it.
fn status_json(store: &Store, id: &str, snapshot: Snapshot) -> Result<Value> {
    let Snapshot {
        run,
        plan,
        tasks,
        notices,
        held,
        branch,
        spec,
        resume,
    } = snapshot;
    let notices = notices
        .into_iter()
        .map(notice_json)
        .collect::<Result<Vec<_>>>()?;
    let handoffs = store
        .rows(&format!("{HANDOFFS} ORDER BY a.rowid"), &[&id])?
        .into_iter()
        .map(handoff_json)
        .collect::<Result<Vec<_>>>()?;
    let attempts = store
        .rows(
            "SELECT a.*, t.duration_ms, u.attempt_id AS usage_attempt, u.input_tokens, u.output_tokens,
             u.cache_read_tokens, u.cache_write_tokens, u.cost_usd, u.model
             FROM attempts a LEFT JOIN attempt_timings t ON t.attempt_id=a.id
             LEFT JOIN attempt_usage u ON u.attempt_id=a.id
             WHERE a.run_id=? ORDER BY a.rowid",
            &[&id],
        )?
        .into_iter()
        .map(attempt_json)
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"run":run,"plan":plan,"spec":spec,"tasks":plan.tasks.iter().map(|task| &tasks[task.id.as_str()]).collect::<Vec<_>>(),
        "branch_tip":branch,"notices":notices,"requests":notices.iter().filter(|row| request_kind(row)).collect::<Vec<_>>(),
        "paused_tasks":held,"findings":store.findings(id,None)?,"build_handoffs":handoffs,"attempts":attempts,
        "decisions":store.rows("SELECT * FROM decisions WHERE run_id=? ORDER BY id",&[&id])?,
        "waivers":store.rows("SELECT * FROM waivers WHERE run_id=? ORDER BY id",&[&id])?,
        "decision_log":store.rows("SELECT * FROM decision_log WHERE run_id=? ORDER BY id",&[&id])?,
        "driven":resume.is_none() && run["state"] == "running","resume_command":resume}),
    )
}

fn handoff_json(mut row: Value) -> Result<Value> {
    row["paths"] = parse(&row["paths"])?;
    row["parents"] = parse(&row["parents"])?;
    let object = row.as_object_mut().unwrap();
    object.remove("request");
    object.remove("result");
    Ok(row)
}

/// An attempt row with its JSON columns parsed and its usage columns folded
/// into one `usage` object (absent means "not reported").
fn attempt_json(mut row: Value) -> Result<Value> {
    row["request"] = parse(&row["request"])?;
    row["result"] = parse(&row["result"])?;
    if row["duration_ms"].is_null() {
        row.as_object_mut().unwrap().remove("duration_ms");
    }
    let object = row.as_object_mut().unwrap();
    let metered = !object
        .remove("usage_attempt")
        .unwrap_or(Value::Null)
        .is_null();
    let mut usage = serde_json::Map::new();
    for field in crate::usage::TOKEN_FIELDS
        .iter()
        .chain(&["cost_usd", "model"])
    {
        if let Some(value) = object.remove(*field).filter(|value| !value.is_null()) {
            usage.insert((*field).into(), value);
        }
    }
    if metered {
        object.insert("usage".into(), Value::Object(usage));
    }
    Ok(row)
}

/// The run as `status` prints it for a person.
fn print_status(store: &Store, id: &str, snapshot: &Snapshot) -> Result<()> {
    let Snapshot {
        run,
        plan,
        tasks,
        notices,
        held,
        branch,
        spec,
        resume,
    } = snapshot;
    if run["state"] == "done" && branch.as_deref() == run["tip"].as_str() {
        let persisted = notices
            .iter()
            .rev()
            .find(|notice| notice["kind"] == "delivery");
        let fallback = json!({"kind":"delivery","run_id":id,"title":plan.goal,"detail":json!({
            "situation":format!("Branch agengo/{id}, commit {}. Final checks passed.",string_or_empty(&run["tip"])),
            "response":"Review the result and decide whether to merge."}).to_string()});
        show(persisted.unwrap_or(&fallback))?;
    } else {
        let situation = if run["state"] == "awaiting_approval" {
            "Waiting for plan approval before dispatching work.".into()
        } else {
            progress(plan, tasks, held)
        };
        show(
            &json!({"kind":"progress","run_id":id,"title":plan.goal,"detail":json!({
            "situation":format!("Plan v{}. {situation}",run["revision"])}).to_string()}),
        )?;
    }
    if let Some(command) = resume {
        print_undriven(store, id, command, notices)?;
    }
    if let Some(spec) = spec {
        let stories: Vec<String> =
            serde_json::from_str(string_or_empty(&spec["stories"])).unwrap_or_default();
        println!(
            "- Spec: {} ({}) · stories {}",
            string_or_empty(&spec["path"]),
            string_or_empty(&spec["digest"]),
            stories.join(", ")
        );
    }
    if run["ref_initialized"] == 1 && branch.as_deref() != run["tip"].as_str() {
        println!(
            "- The branch differs from the recorded commit ({}).",
            branch.as_deref().unwrap_or("branch missing")
        );
    }
    if run["state"] == "approval_rejected" {
        println!("- The plan was rejected. Use amend to approve a revised plan.");
    }
    print_pending(plan, run, tasks, notices)
}

/// Tell the person that nothing drives the run, and which attempts are stalled.
fn print_undriven(store: &Store, id: &str, command: &str, notices: &[Value]) -> Result<()> {
    let waiting = notices.iter().any(|row| row["state"] == "open");
    println!(
        "- No agengo process drives this run{}. Continue it with {command}.",
        if waiting {
            "; answer the requests below first if you want them applied"
        } else {
            ", so it is not making progress"
        }
    );
    for attempt in store.rows(
        "SELECT id, task_id, role FROM attempts WHERE run_id=? AND state='active' ORDER BY rowid",
        &[&id],
    )? {
        println!(
            "- Stalled: {} attempt {} for {} is marked active, but nothing runs it.",
            string_or_empty(&attempt["role"]),
            string_or_empty(&attempt["id"]),
            attempt["task_id"].as_str().unwrap_or("the whole branch")
        );
    }
    Ok(())
}

/// The run's message, its open requests, and the blocked tasks no request covers.
fn print_pending(
    plan: &Plan,
    run: &Value,
    tasks: &BTreeMap<String, Value>,
    notices: &[Value],
) -> Result<()> {
    let pending: Vec<_> = notices
        .iter()
        .filter(|row| matches!(string_or_empty(&row["state"]), "open" | "received"))
        .collect();
    if let Some(message) = run["message"]
        .as_str()
        .filter(|_| !pending.iter().any(|row| row["task_id"].is_null()))
    {
        println!("- {message}");
    }
    for notice in &pending {
        show(notice)?;
    }
    for (task, row) in tasks.iter().filter(|(id, row)| {
        row["state"] == "blocked"
            && !pending
                .iter()
                .any(|notice| notice["task_id"] == id.as_str())
    }) {
        println!(
            "- {task} · {} — {}",
            plan.task(task)?.goal,
            string_or_empty(&row["message"])
        );
    }
    Ok(())
}

pub fn pause(store: &Store, id: &str, task: &str, pause: bool) -> Result<Value> {
    let run = store.run(id)?;
    let rows = rows(store, id)?;
    let row = rows
        .get(task)
        .filter(|row| row["state"] != "integrated")
        .with_context(|| format!("{task} is not an unfinished task in {id}"))?;
    let mut detail;
    if pause {
        store.0.execute(
            "INSERT OR IGNORE INTO task_holds VALUES (?,?)",
            params![id, task],
        )?;
        let situation = if matches!(
            string_or_empty(&row["state"]),
            "building" | "verifying" | "reviewing" | "passed"
        ) {
            "Paused before the next step. An attempt that already started may finish."
        } else {
            "Task paused."
        };
        detail = json!({"situation":situation});
    } else {
        store.0.execute(
            "DELETE FROM task_holds WHERE run_id=? AND task_id=?",
            params![id, task],
        )?;
        detail = json!({"situation":"Task unpaused. It continues once it is eligible."});
        detail["response"] = json!("Run resume if the run is stopped.");
    }
    store.notice(
        id,
        Some(task),
        "control",
        store.plan(&run)?.task(task)?.title(),
        detail,
        None,
    )
}

pub fn resolve(
    store: &Store,
    run: &Value,
    task: &str,
    note: &str,
    request: Option<i64>,
) -> Result<()> {
    let id = string_or_empty(&run["id"]);
    let row = store
        .one(
            "SELECT * FROM tasks WHERE run_id=? AND id=? AND state='blocked'",
            &[&id, &task],
        )?
        .with_context(|| format!("{task} is not a blocked task in {id}"))?;
    store.decision(
        id,
        Some(task),
        note,
        request,
        run["revision"].as_i64().unwrap_or(1),
    )?;
    // One more attempt means one: a counter that has reached its limit drops
    // to just under it, so the next failure blocks the task again.
    let (review_limit, gate_limit) = (
        run["review_limit"].as_i64().unwrap_or(3),
        run["gate_limit"].as_i64().unwrap_or(2),
    );
    store.0.execute("UPDATE tasks SET state=retry_state,retry_state=NULL,review_failures=MIN(review_failures,MAX(?,0)),gate_failures=MIN(gate_failures,MAX(?,0)),message=? WHERE run_id=? AND id=?",
        params![review_limit - 1,gate_limit - 1,format!("{}\nDecision: {note}",string_or_empty(&row["message"])),id,task])?;
    Ok(())
}

pub fn amend(
    store: &Store,
    run: &Value,
    replacement: &Plan,
    note: &str,
    answered: Option<i64>,
) -> Result<Value> {
    let id = string_or_empty(&run["id"]);
    if run["state"] == "done" {
        bail!("a delivered run cannot be amended; start a new run");
    }
    if store
        .one("SELECT 1 FROM integrations WHERE run_id=?", &[&id])?
        .is_some()
    {
        bail!("resume the interrupted integration before amending the plan");
    }
    keep_spec_link(store, id, replacement)?;
    let current = store.plan(run)?;
    let by_id = |tasks: &[Task]| {
        tasks
            .iter()
            .map(|task| (task.id.clone(), task.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let before = by_id(&current.tasks);
    let after = by_id(&replacement.tasks);
    let rows = rows(store, id)?;
    let revision = run["revision"].as_i64().unwrap_or(1) + 1;
    let previous = store.rows(
        &format!("{NOTICES} AND n.state IN ('open','received') ORDER BY n.id"),
        &[&id],
    )?;
    for (task, old) in &before {
        let next = after.get(task);
        if Some(old) == next {
            continue;
        }
        let row = &rows[task];
        if !matches!(string_or_empty(&row["state"]), "pending" | "blocked") {
            bail!("{task} already has work in progress or integrated; add a follow-up task");
        }
        context::supersede(store, id, old, next)?;
        match next {
            Some(next) => reset_task(store, run, row, old, next, revision, note)?,
            None => delete_task(store, id, task)?,
        }
    }
    for task in after.keys().filter(|task| !before.contains_key(*task)) {
        store.0.execute(
            "INSERT INTO tasks (run_id,id) VALUES (?,?)",
            params![id, task],
        )?;
    }
    store.0.execute(
        "INSERT INTO plans VALUES (?,?,?)",
        params![id, revision, replacement.to_value().to_string()],
    )?;
    let source_task = previous
        .iter()
        .find(|row| row["id"].as_i64() == answered && answered.is_some())
        .and_then(|row| row["task_id"].as_str());
    store.decision(id, source_task, note, answered, revision)?;
    store.0.execute(
        "UPDATE runs SET revision=?,state='running',message=NULL WHERE id=?",
        params![revision, id],
    )?;
    let retired = retire_handoffs(store, id)?;
    for request in previous {
        store.transition(
            &request,
            "superseded",
            None,
            Some(&format!("The plan moved to v{revision}.")),
        )?;
        if let Some(task) = request["task_id"].as_str() {
            if request["id"].as_i64() != answered
                && request["state"] == "open"
                && !retired.contains(task)
                && before.get(task) == after.get(task)
                && rows.get(task).is_some_and(|row| row["state"] == "blocked")
            {
                let mut checkpoint = parse(&request["checkpoint"])?;
                if checkpoint.is_null() {
                    checkpoint = json!({"phase":if rows[task]["retry_state"] == "ready_review" {"review"} else {"build"},"head":rows[task]["head"]});
                }
                store.notice(
                    id,
                    Some(task),
                    string_or_empty(&request["kind"]),
                    string_or_empty(&request["title"]),
                    parse(&request["detail"])?,
                    Some(checkpoint),
                )?;
            }
        }
    }
    store.notice(
        id,
        None,
        "progress",
        &replacement.goal,
        json!({
        "situation":format!("Plan v{revision} approved."),"response":"Run resume to continue."}),
        None,
    )
}

/// A run planned from a spec stays linked to it: the coverage rules C0–C2 run
/// only on a plan that names its spec, so a replacement that left the link out
/// would drop the check that every requirement still has a criterion.
fn keep_spec_link(store: &Store, id: &str, replacement: &Plan) -> Result<()> {
    if replacement.spec.is_none()
        && store
            .one("SELECT 1 FROM run_specs WHERE run_id=?", &[&id])?
            .is_some()
    {
        bail!("{id} was planned from a spec, but the replacement plan has no `spec` link; keep it so every requirement stays checked");
    }
    Ok(())
}

/// Send a changed task back to `pending`. It keeps its commit unless its
/// dependencies or owned paths changed.
fn reset_task(
    store: &Store,
    run: &Value,
    row: &Value,
    old: &Task,
    next: &Task,
    revision: i64,
    note: &str,
) -> Result<()> {
    let id = string_or_empty(&run["id"]);
    let task = next.id.as_str();
    fn set(values: &[String]) -> BTreeSet<&str> {
        values.iter().map(String::as_str).collect()
    }
    let restart = set(&old.depends) != set(&next.depends) || set(&old.owns) != set(&next.owns);
    // New checks or criteria earn a fresh budget. A rewording does not:
    // the failures so far still count against the task.
    let rechecked = old.verify != next.verify || old.acceptance != next.acceptance;
    let (review_limit, gate_limit) = (
        run["review_limit"].as_i64().unwrap_or(3),
        run["gate_limit"].as_i64().unwrap_or(2),
    );
    let (review_cap, gate_cap) = if rechecked || restart {
        (0, 0)
    } else {
        (review_limit - 1, gate_limit - 1)
    };
    store.0.execute("UPDATE tasks SET state='pending',review_failures=MIN(review_failures,MAX(?,0)),gate_failures=MIN(gate_failures,MAX(?,0)),retry_state=NULL,message=?,head=?,review_base=?
            WHERE run_id=? AND id=?",params![review_cap,gate_cap,format!("Plan v{revision} decision: {note}"),
                (!restart).then(|| row["head"].as_str()).flatten(),(!restart).then(|| row["review_base"].as_str()).flatten(),id,task])?;
    Ok(())
}

/// Remove a task the new plan no longer has.
fn delete_task(store: &Store, id: &str, task: &str) -> Result<()> {
    store.0.execute(
        "DELETE FROM tasks WHERE run_id=? AND id=?",
        params![id, task],
    )?;
    store.0.execute(
        "DELETE FROM task_holds WHERE run_id=? AND task_id=?",
        params![id, task],
    )?;
    Ok(())
}

/// Supersede the builder hand-offs that are waiting, and return the tasks
/// that go back to `pending` because of it.
fn retire_handoffs(store: &Store, id: &str) -> Result<BTreeSet<String>> {
    let mut retired = BTreeSet::new();
    for row in store.rows(
        &format!("{HANDOFFS} AND h.state IN ('captured','pinned','verified','waiting')"),
        &[&id],
    )? {
        let task = string_or_empty(&row["task_id"]);
        let attempt = string_or_empty(&row["attempt_id"]);
        store.0.execute(
            "UPDATE build_handoffs SET state='superseded' WHERE attempt_id=?",
            params![attempt],
        )?;
        store.0.execute(
            "UPDATE attempts SET state='superseded' WHERE id=?",
            params![attempt],
        )?;
        if store.0.execute("UPDATE tasks SET state='pending',retry_state=NULL,attempt=NULL WHERE run_id=? AND id=? AND attempt=?",
            params![id,task,attempt])? > 0 { retired.insert(task.to_owned()); }
    }
    Ok(retired)
}

/// Answer choice A, with `note`, to every open request that asks what to do
/// about a technical failure (an agent crash, a timeout, a reply that broke
/// the contract), and return how many were answered. Requests about the work
/// itself (a decision the Builder raised, a review limit, failing checks) are
/// left for the person; so are requests recorded before agengo marked
/// incidents.
pub fn retry_incidents(store: &Store, id: &str, note: &str) -> Result<usize> {
    store.atomic(|| {
        let open = store.rows(
            &format!("{NOTICES} AND n.kind='decision' AND n.state='open' ORDER BY n.id"),
            &[&id],
        )?;
        let mut answered = 0;
        for request in open {
            if parse(&request["detail"])?["incident"] != true {
                continue;
            }
            let code = crate::store::code(&request).context("a request without a code")?;
            respond(store, id, &code, Some("A"), Some(note), None, None)?;
            answered += 1;
        }
        Ok(answered)
    })
}

/// Answer a request. With `delegated` (the frame of a conductor answering for
/// the person, `respond --by conductor`) the answer is limited by the frame:
/// only decisions, only choice A or an amend that keeps the spec link, every
/// acceptance criterion and the files the plan already owns, within the
/// per-task amend cap. The answer is noted as the conductor's and logged in
/// `decision_log`.
pub fn respond(
    store: &Store,
    id: &str,
    request_code: &str,
    choice: Option<&str>,
    note: Option<&str>,
    replacement: Option<&Plan>,
    delegated: Option<&Frame>,
) -> Result<Value> {
    let Some(frame) = delegated else {
        return respond_as_person(store, id, request_code, choice, note, replacement);
    };
    let (_, number) = parse_request_code(request_code)?;
    let request = store
        .one(&format!("{NOTICES} AND n.id=?"), &[&id, &number])?
        .filter(request_kind)
        .with_context(|| format!("{request_code} is not a request in {id}"))?;
    guard_delegated(store, id, &request, choice, replacement, frame)?;
    let note = format!("[conductor] {}", note.unwrap_or_default());
    let reply = respond_as_person(store, id, request_code, choice, Some(&note), replacement)?;
    store.0.execute(
        "INSERT INTO decision_log (run_id, task_id, request_id, decided_by, choice, note) \
         VALUES (?,?,?,?,?,?)",
        params![
            id,
            request["task_id"].as_str(),
            number,
            "conductor",
            choice.unwrap_or(""),
            note
        ],
    )?;
    Ok(reply)
}

fn guard_delegated(
    store: &Store,
    id: &str,
    request: &Value,
    choice: Option<&str>,
    replacement: Option<&Plan>,
    frame: &Frame,
) -> Result<()> {
    if frame.mode != Mode::Delegate {
        bail!("the frame is in supervise mode: the person answers (set `mode: delegate` in .agengo/frame.yaml)");
    }
    if request["kind"] != "decision" {
        bail!("a conductor answers decisions only; approvals, actions and information are the person's");
    }
    if !matches!(choice, Some("A" | "B")) {
        bail!(
            "a conductor may choose A or B only; accepting an unmet criterion (C) is the person's"
        );
    }
    let task = request["task_id"].as_str();
    if let Some(plan) = replacement {
        let run = store.run(id)?;
        let current = store.plan(&run)?;
        if plan.spec.is_none()
            || serde_json::to_value(&plan.spec)? != serde_json::to_value(&current.spec)?
        {
            bail!("a conductor's replacement plan must keep the approved spec unchanged");
        }
        let owned: BTreeSet<&String> = current.tasks.iter().flat_map(|task| &task.owns).collect();
        for task in &plan.tasks {
            if let Some(extra) = task.owns.iter().find(|path| !owned.contains(path)) {
                bail!(
                    "a conductor may not widen file ownership: {} owns {extra}",
                    task.id
                );
            }
        }
        for old in &current.tasks {
            if let Some(new) = plan.tasks.iter().find(|task| task.id == old.id) {
                if old
                    .acceptance
                    .iter()
                    .any(|item| !new.acceptance.contains(item))
                {
                    bail!(
                        "a conductor may not drop or weaken the acceptance criteria of {}",
                        old.id
                    );
                }
            }
        }
        let used: i64 = store.0.query_row(
            "SELECT COUNT(*) FROM decision_log WHERE run_id=? AND task_id IS ? AND choice='B'",
            params![id, task],
            |row| row.get(0),
        )?;
        if used >= frame.limits.amends_per_task {
            bail!(
                "the amend cap of {} per task is used up; the person decides",
                frame.limits.amends_per_task
            );
        }
    }
    Ok(())
}

fn respond_as_person(
    store: &Store,
    id: &str,
    request_code: &str,
    choice: Option<&str>,
    note: Option<&str>,
    replacement: Option<&Plan>,
) -> Result<Value> {
    let (prefix, number) = parse_request_code(request_code)?;
    let run = store.run(id)?;
    let request = store
        .one(&format!("{NOTICES} AND n.id=?"), &[&id, &number])?
        .filter(|row| {
            request_kind(row)
                && (prefix == "Y"
                    || (prefix == "A" && row["kind"] == "action")
                    || (prefix == "D" && row["kind"] == "decision"))
        })
        .with_context(|| format!("{request_code} is not a request in {id}"))?;
    let kind = string_or_empty(&request["kind"]);
    check_choice(kind, choice, replacement.is_some(), waivable(&request))?;
    let note = answer_note(kind, choice, note)?;
    let reply = json!({"choice":choice,"note":note});
    if request["state"] != "open" {
        return repeated_answer(store, &request, &reply, replacement.is_some())
            .unwrap_or_else(|| bail!("{request_code} is no longer open in {id}"));
    }
    let revision = run["revision"].as_i64().context("missing plan revision")?;
    if request["revision"]
        .as_i64()
        .is_some_and(|old| old != revision)
    {
        bail!("{request_code} belongs to a previous plan revision");
    }
    if kind == "approval" {
        return answer_approval(store, &run, &request, choice, note, &reply);
    }
    record_checkpoint(store, id, &run, &request)?;
    if choice == Some("C") {
        return waive(store, &run, &request, note, &reply);
    }
    let task = request["task_id"].as_str();
    if let Some(plan) = replacement {
        amend(store, &run, plan, note, Some(number))?;
    }
    if let Some(task) = task {
        if replacement.is_none()
            || rows(store, id)?
                .get(task)
                .is_some_and(|row| row["state"] == "blocked")
        {
            resolve(store, &store.run(id)?, task, note, Some(number))?;
        }
    } else if replacement.is_none() {
        if run["state"] != "final_failed" {
            bail!("{request_code} no longer matches a failed final check");
        }
        store.decision(id, None, note, Some(number), revision)?;
    }
    if replacement.is_some() {
        let outcome = format!("Choice applied as plan v{}.", revision + 1);
        store.transition(&request, "resolved", Some(&reply), Some(&outcome))?;
        return response_notice(store, &request, &outcome, true);
    }
    store.transition(&request, "received", Some(&reply), None)?;
    response_notice(
        store,
        &request,
        if kind == "action" {
            "Response received. Waiting for the condition to be re-checked."
        } else {
            "Response received. Waiting to apply it to the next attempt."
        },
        true,
    )
}

/// The upper-case prefix and number of a request code such as `Y-12`.
fn parse_request_code(request_code: &str) -> Result<(String, i64)> {
    let (prefix, number) = request_code
        .split_once('-')
        .context("expected a Y- request code")?;
    let prefix = prefix.to_ascii_uppercase();
    if !matches!(prefix.as_str(), "Y" | "D" | "A")
        || number.is_empty()
        || number.len() > 18
        || !number.bytes().all(|value| value.is_ascii_digit())
    {
        bail!("expected a Y- request code");
    }
    Ok((prefix, number.parse()?))
}

/// Whether `choice` (and a replacement plan) is a valid answer to a request of
/// `kind`. `waivable` is whether the request offers choice C.
fn check_choice(
    kind: &str,
    choice: Option<&str>,
    has_replacement: bool,
    waivable: bool,
) -> Result<()> {
    match (kind, choice) {
        ("approval", Some("APPROVE" | "REJECT"))
        | ("decision", Some("A" | "B"))
        | ("action" | "information", None) => {}
        ("decision", Some("C")) if waivable => {}
        ("decision", Some("C")) => bail!("this request does not offer choice C"),
        ("approval", _) => bail!("choose approve or reject"),
        ("decision", _) if waivable => bail!("choose A, B or C"),
        ("decision", _) => bail!("choose A or B"),
        ("action", _) => bail!("confirm with --note"),
        _ => bail!("supply the answer with --note"),
    }
    if has_replacement != (choice == Some("B")) {
        bail!("choice B requires --plan; choices A and C do not take one");
    }
    Ok(())
}

/// Choice C: the person accepts the criteria the request lists as not met.
/// The reason is recorded, the open findings on those criteria are marked
/// `waived`, and the task is reviewed again with the criteria listed as
/// waived. A review still has to pass; only the waived criteria stop blocking.
fn waive(store: &Store, run: &Value, request: &Value, note: &str, reply: &Value) -> Result<Value> {
    let id = string_or_empty(&run["id"]);
    let task = request["task_id"]
        .as_str()
        .context("a waiver needs a request about a task")?;
    let number = request["id"].as_i64();
    let revision = run["revision"].as_i64().context("missing plan revision")?;
    let detail = parse(&request["detail"])?;
    let criteria: Vec<&str> = detail["criteria"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    for criterion in &criteria {
        store.0.execute(
            "INSERT INTO waivers (run_id,task_id,criterion,reason,request_id,revision) VALUES (?,?,?,?,?,?)",
            params![id, task, criterion, note, number, revision],
        )?;
        store.0.execute(
            "UPDATE review_findings SET state='waived' WHERE run_id=? AND task_id=? AND state='open' AND json_extract(detail,'$.acceptance_id')=?",
            params![id, task, criterion],
        )?;
    }
    let note = format!("Waiver of {}: {note}", criteria.join(", "));
    store.decision(id, Some(task), &note, number, revision)?;
    let review_limit = run["review_limit"].as_i64().unwrap_or(3);
    let changed = store.0.execute(
        "UPDATE tasks SET state='ready_review',retry_state=NULL,review_failures=MIN(review_failures,MAX(?,0)),message=? WHERE run_id=? AND id=? AND state='blocked'",
        params![review_limit - 1, note, id, task],
    )?;
    if changed == 0 {
        bail!("{task} is not blocked in {id}");
    }
    store.transition(request, "received", Some(reply), None)?;
    response_notice(
        store,
        request,
        "Waiver recorded. The task will be reviewed again with those criteria accepted as not met.",
        true,
    )
}

/// The note that goes with an answer; an approval may omit it.
fn answer_note<'a>(kind: &str, choice: Option<&str>, note: Option<&'a str>) -> Result<&'a str> {
    if kind == "approval" && note.is_none() {
        return Ok(if choice == Some("APPROVE") {
            "Plan approved."
        } else {
            "Plan rejected."
        });
    }
    note.filter(|note| !note.trim().is_empty())
        .context("response note must be a nonempty string")
}

/// For a request that is no longer open: the earlier answer again when this
/// one repeats it, or `None` when it differs.
fn repeated_answer(
    store: &Store,
    request: &Value,
    reply: &Value,
    has_replacement: bool,
) -> Option<Result<Value>> {
    if has_replacement
        || !matches!(string_or_empty(&request["state"]), "received" | "resolved")
        || parse(&request["reply"]).ok()? != *reply
    {
        return None;
    }
    Some(if request["state"] == "received" {
        Ok(request.clone())
    } else {
        response_notice(store, request, string_or_empty(&request["outcome"]), false)
    })
}

/// Approve or reject the plan awaiting approval.
fn answer_approval(
    store: &Store,
    run: &Value,
    request: &Value,
    choice: Option<&str>,
    note: &str,
    reply: &Value,
) -> Result<Value> {
    let id = string_or_empty(&run["id"]);
    let revision = run["revision"].as_i64().context("missing plan revision")?;
    if run["state"] != "awaiting_approval" {
        bail!("this run is not awaiting plan approval");
    }
    let accepted = choice == Some("APPROVE");
    store.0.execute(
        "UPDATE runs SET state=? WHERE id=?",
        params![
            if accepted {
                "running"
            } else {
                "approval_rejected"
            },
            id
        ],
    )?;
    store.decision(id, None, note, request["id"].as_i64(), revision)?;
    let outcome = if accepted {
        format!("Plan v{revision} approved.")
    } else {
        "Plan rejection recorded.".into()
    };
    store.transition(request, "resolved", Some(reply), Some(&outcome))?;
    response_notice(store, request, &outcome, true)
}

/// Remember which phase and commit a request was raised for, once.
fn record_checkpoint(store: &Store, id: &str, run: &Value, request: &Value) -> Result<()> {
    if !request["checkpoint"].is_null() {
        return Ok(());
    }
    let tasks = rows(store, id)?;
    let row = request["task_id"].as_str().and_then(|task| tasks.get(task));
    let phase = match row {
        Some(row) if row["retry_state"] == "ready_review" => "review",
        Some(_) => "build",
        None => "final",
    };
    let head = row.map_or(&run["tip"], |row| &row["head"]);
    store.0.execute(
        "INSERT INTO request_context VALUES (?,?,?,NULL)",
        params![
            request["id"].as_i64(),
            run["revision"].as_i64(),
            json!({"phase":phase,"head":head}).to_string()
        ],
    )?;
    Ok(())
}

fn response_notice(store: &Store, request: &Value, outcome: &str, persist: bool) -> Result<Value> {
    let detail = json!({"situation":format!("{} · {outcome}",code(request).unwrap_or_default()),"response":"Run resume if the run is stopped."});
    if persist {
        return store.notice(
            string_or_empty(&request["run_id"]),
            request["task_id"].as_str(),
            "control",
            string_or_empty(&request["title"]),
            detail,
            None,
        );
    }
    let mut notice = request.clone();
    notice["kind"] = json!("control");
    notice["state"] = json!("info");
    notice["detail"] = json!(detail.to_string());
    Ok(notice)
}

pub fn resolve_command(store: &Store, run: &Value, task: &str, note: &str) -> Result<Value> {
    let id = string_or_empty(&run["id"]);
    text(&json!(note), "decision note")?;
    if let Some(request) = store
        .pending(id, Some(task))?
        .filter(|row| row["state"] == "open")
    {
        return respond(
            store,
            id,
            &code(&request).ok_or_else(|| anyhow!("missing request code"))?,
            (request["kind"] == "decision").then_some("A"),
            Some(note),
            None,
            None,
        );
    }
    resolve(store, run, task, note, None)?;
    store.notice(
        id,
        Some(task),
        "control",
        "Task recovery",
        json!({"situation":"Guidance recorded. Run resume to continue."}),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{validate_plan, STATE_SQL};
    use rusqlite::Connection;

    fn store() -> Result<Store> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(STATE_SQL)?;
        Ok(Store(db))
    }

    fn plan(spec: bool) -> Result<Plan> {
        let mut raw = json!({"goal":"G","final_verify":[["true"]],"tasks":[
            {"id":"a","goal":"A","owns":["x"],"acceptance":["ok"],"verify":[["true"]]}]});
        if spec {
            raw["spec"] =
                json!({"path":".agengo/spec.yaml","digest":"sha256:abc","stories":["US-1"]});
        }
        Plan::from_value(validate_plan(raw)?)
    }

    #[test]
    fn an_amendment_cannot_drop_the_spec_link_of_a_planned_run() -> Result<()> {
        let store = store()?;
        store.0.execute(
            "INSERT INTO run_specs (run_id,path,digest,stories,body) VALUES ('r','s','d','[]','{}')",
            [],
        )?;
        let error = keep_spec_link(&store, "r", &plan(false)?).unwrap_err();
        assert!(format!("{error:#}").contains("no `spec` link"), "{error:#}");
        keep_spec_link(&store, "r", &plan(true)?)?;
        // A run that never had a spec may be amended without one.
        keep_spec_link(&store, "other", &plan(false)?)
    }
}
