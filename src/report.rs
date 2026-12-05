//! `agengo report ID`: for each acceptance criterion of the current plan, what
//! proves it. A criterion is `machine_proven` when its `check` command passed
//! as agengo ran it and the task is integrated, `manual_pending` when its
//! check is `manual`, `waived` when the person accepted it as not met, and
//! `unproven` otherwise. The decisions a conductor made are listed after.

use crate::{
    contract::string_or_empty,
    engine::rows,
    plan::Check,
    store::{parse, Store},
};
use anyhow::Result;
use serde_json::{json, Value};

pub fn build(store: &Store, id: &str) -> Result<Value> {
    let run = store.run(id)?;
    let plan = store.plan(&run)?;
    let tasks = rows(store, id)?;
    let waivers = store.rows(
        "SELECT task_id,criterion,reason FROM waivers WHERE run_id=? ORDER BY id",
        &[&id],
    )?;
    let mut report = Vec::new();
    for task in &plan.tasks {
        let integrated = tasks
            .get(&task.id)
            .is_some_and(|row| row["state"] == "integrated");
        for criterion in task.criteria() {
            let waiver = waivers.iter().find(|row| {
                row["task_id"] == task.id.as_str() && row["criterion"] == criterion.id.as_str()
            });
            let mut entry = json!({"task":task.id,"criterion":criterion.id,"text":criterion.text});
            if !criterion.refs.is_empty() {
                entry["refs"] = json!(criterion.refs);
            }
            let status = if let Some(waiver) = waiver {
                entry["reason"] = waiver["reason"].clone();
                "waived"
            } else {
                match &criterion.check {
                    Some(Check::Manual(_)) => "manual_pending",
                    Some(Check::Command(command)) => {
                        entry["check"] = json!(command);
                        match latest_run(store, id, &task.id, command)? {
                            Some(found) if found["exit"] == 0 && integrated => {
                                entry["evidence"] = found;
                                "machine_proven"
                            }
                            found => {
                                entry["evidence"] = found.unwrap_or(Value::Null);
                                "unproven"
                            }
                        }
                    }
                    None => "unproven",
                }
            };
            entry["status"] = json!(status);
            report.push(entry);
        }
    }
    let count = |status: &str| report.iter().filter(|row| row["status"] == status).count();
    Ok(json!({
        "run": id,
        "state": run["state"],
        "summary": {
            "machine_proven": count("machine_proven"),
            "manual_pending": count("manual_pending"),
            "waived": count("waived"),
            "unproven": count("unproven"),
        },
        "criteria": report,
        "decision_log": store.rows(
            "SELECT task_id,request_id,decided_by,choice,note FROM decision_log WHERE run_id=? ORDER BY id",
            &[&id],
        )?,
    }))
}

/// The latest run of `command` as agengo ran it for `task`: exit code and
/// the commit it ran on.
fn latest_run(store: &Store, run: &str, task: &str, command: &[String]) -> Result<Option<Value>> {
    let wanted = json!(command);
    let rows = store.rows(
        "SELECT request,result FROM attempts WHERE run_id=? AND task_id=?
         AND role='build_verify' AND state IN ('ok','failed') ORDER BY rowid DESC",
        &[&run, &task],
    )?;
    for row in rows {
        let request = parse(&row["request"])?;
        if request["command"] == wanted {
            let result = parse(&row["result"])?;
            return Ok(Some(json!({"exit":result["exit"],"head":request["head"]})));
        }
    }
    Ok(None)
}

pub fn show(store: &Store, id: &str, json_output: bool) -> Result<()> {
    let report = build(store, id)?;
    if json_output {
        println!("{report:#}");
        return Ok(());
    }
    let summary = &report["summary"];
    println!(
        "Run {id} ({}): {} machine-proven, {} manual pending, {} waived, {} unproven",
        string_or_empty(&report["state"]),
        summary["machine_proven"],
        summary["manual_pending"],
        summary["waived"],
        summary["unproven"]
    );
    for row in report["criteria"].as_array().into_iter().flatten() {
        println!(
            "- {} {} [{}] {}",
            string_or_empty(&row["task"]),
            string_or_empty(&row["criterion"]),
            string_or_empty(&row["status"]),
            string_or_empty(&row["text"])
        );
        if let Some(reason) = row["reason"].as_str() {
            println!("    waived: {reason}");
        }
    }
    for row in report["decision_log"].as_array().into_iter().flatten() {
        println!(
            "- decided by {}: {} {} ({})",
            string_or_empty(&row["decided_by"]),
            string_or_empty(&row["task_id"]),
            string_or_empty(&row["choice"]),
            string_or_empty(&row["note"])
        );
    }
    Ok(())
}
