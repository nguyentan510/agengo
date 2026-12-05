//! `agengo report ID`: for each acceptance criterion of the current plan, what
//! proves it. A criterion is `machine_proven` when its `check` command passed
//! as agengo ran it and the task is integrated, `manual_pending` when its
//! check is `manual`, `waived` when the person accepted it as not met, and
//! `unproven` otherwise. The decisions a conductor made are listed after.

use crate::{
    contract::string_or_empty,
    engine::rows,
    plan::Check,
    process::Repo,
    store::{parse, Store},
};
use anyhow::Result;
use serde_json::{json, Value};

pub fn build(store: &Store, id: &str, spec: Option<&Value>) -> Result<Value> {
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
    let intent = spec.map(|spec| intent(spec, &report));
    let warnings = warnings(&report);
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
        "intent": intent,
        "warnings": warnings,
        "decision_log": store.rows(
            "SELECT task_id,request_id,decided_by,choice,note FROM decision_log WHERE run_id=? ORDER BY id",
            &[&id],
        )?,
    }))
}

/// Signs that a criterion may not be measured: no `check`, or one command
/// offered as the proof of several criteria of a task.
fn warnings(criteria: &[Value]) -> Vec<String> {
    let mut warnings = Vec::new();
    for row in criteria {
        if row["status"] == "unproven" && row.get("check").is_none() {
            warnings.push(format!(
                "{} {} has no check: nothing shows it is met",
                string_or_empty(&row["task"]),
                string_or_empty(&row["criterion"])
            ));
        }
    }
    for (index, row) in criteria.iter().enumerate() {
        let Some(check) = row.get("check") else {
            continue;
        };
        let shared: Vec<&str> = criteria[index..]
            .iter()
            .filter(|other| other["task"] == row["task"] && other.get("check") == Some(check))
            .map(|other| string_or_empty(&other["criterion"]))
            .collect();
        // Report each group once, from its first criterion.
        let first = criteria[..index]
            .iter()
            .any(|other| other["task"] == row["task"] && other.get("check") == Some(check));
        if shared.len() > 1 && !first {
            warnings.push(format!(
                "{} {} use the same check, so it cannot tell them apart",
                string_or_empty(&row["task"]),
                shared.join(", ")
            ));
        }
    }
    warnings
}

/// Each `done_when` statement of the spec with the status of the criteria
/// that check its success criteria: the weakest of them, or `unproven` when
/// no criterion refers to any.
fn intent(spec: &Value, criteria: &[Value]) -> Value {
    const ORDER: [&str; 4] = ["unproven", "manual_pending", "waived", "machine_proven"];
    let items = spec["done_when"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| {
            let success = item["success"].as_array().cloned().unwrap_or_default();
            let weakest = criteria
                .iter()
                .filter(|row| {
                    row["refs"].as_array().is_some_and(|refs| {
                        refs.iter().any(|reference| success.contains(reference))
                    })
                })
                .filter_map(|row| ORDER.iter().position(|name| row["status"] == *name))
                .min();
            json!({
                "id": item["id"], "text": item["text"], "success": success,
                "status": weakest.map_or("unproven", |index| ORDER[index]),
            })
        });
    json!(items.collect::<Vec<_>>())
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

pub fn show(repo: &Repo, store: &Store, id: &str, json_output: bool) -> Result<()> {
    let spec = store
        .one("SELECT path FROM run_specs WHERE run_id=?", &[&id])?
        .and_then(|row| row["path"].as_str().map(str::to_owned))
        .map(|path| crate::spec::load(&repo.root.join(path)))
        .transpose()
        .unwrap_or_else(|error| {
            eprintln!("agengo: the spec could not be read, so the intent is not shown: {error:#}");
            None
        });
    let report = build(store, id, spec.as_ref())?;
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
    for warning in report["warnings"].as_array().into_iter().flatten() {
        println!("! {}", string_or_empty(warning));
    }
    for row in report["intent"].as_array().into_iter().flatten() {
        println!(
            "- intent {} [{}] {}",
            string_or_empty(&row["id"]),
            string_or_empty(&row["status"]),
            string_or_empty(&row["text"])
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warnings_name_criteria_without_a_check_and_checks_shared_by_several() {
        let criteria = [
            json!({"task":"a","criterion":"AC-1","status":"machine_proven","check":["t"]}),
            json!({"task":"a","criterion":"AC-2","status":"machine_proven","check":["t"]}),
            json!({"task":"a","criterion":"AC-3","status":"unproven"}),
            json!({"task":"b","criterion":"AC-1","status":"machine_proven","check":["t"]}),
        ];
        let found = warnings(&criteria);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("a AC-3 has no check"));
        assert!(found[1].contains("a AC-1, AC-2 use the same check"));
    }

    #[test]
    fn an_intent_is_as_proven_as_its_weakest_criterion() {
        let spec = json!({"done_when":[
            {"id":"IN-1","text":"Sell fast","success":["SC-1"]},
            {"id":"IN-2","text":"Print","success":["SC-2"]},
            {"id":"IN-3","text":"Nothing checks it","success":["SC-3"]}
        ]});
        let criteria = [
            json!({"refs":["SC-1"],"status":"machine_proven"}),
            json!({"refs":["SC-1"],"status":"manual_pending"}),
            json!({"refs":["SC-2"],"status":"machine_proven"}),
        ];
        let result = intent(&spec, &criteria);
        let status = |index: usize| result[index]["status"].clone();
        assert_eq!(status(0), "manual_pending");
        assert_eq!(status(1), "machine_proven");
        assert_eq!(status(2), "unproven");
    }
}
