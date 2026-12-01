use crate::{
    contract::{array_or_empty, criteria, identifier, owns, string_or_empty, text},
    process::Repo,
    store::Store,
};
use anyhow::{bail, Result};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub fn relationships(
    repo: &Repo,
    store: &Store,
    run: &str,
    task: &Value,
    plan: &Value,
    start: &str,
    rows: &BTreeMap<String, Value>,
) -> Result<Value> {
    let id = string_or_empty(&task["id"]);
    let integrated = store.rows(
        "SELECT task_id,sha FROM integrated_tasks WHERE run_id=?",
        &[&run],
    )?;
    let recorded: BTreeMap<_, _> = integrated
        .iter()
        .map(|row| (string_or_empty(&row["task_id"]), row["sha"].clone()))
        .collect();
    let edge = |other: &Value, key: &str| {
        array_or_empty(&other["dependency_context"])
            .iter()
            .find(|edge| edge["task_id"] == key)
            .cloned()
            .unwrap_or_else(|| json!({}))
    };
    let mut depends_on = Vec::new();
    let mut seen = HashSet::new();
    for dep in array_or_empty(&task["depends"])
        .iter()
        .map(string_or_empty)
        .filter(|dep| seen.insert(*dep))
    {
        let row = &rows[dep];
        let sha = recorded.get(dep).cloned().unwrap_or(Value::Null);
        let proof = sha.as_str().or_else(|| row["head"].as_str());
        if row["state"] != "integrated"
            || proof.is_none()
            || !repo.ancestor(proof.unwrap(), start)?
        {
            return Err(crate::failure::DependencyMissing {
                task: id.into(),
                start: start.into(),
                dependency: dep.into(),
            }
            .into());
        }
        let mut detail = edge(task, dep);
        detail["task_id"] = json!(dep);
        detail["state"] = json!("integrated");
        detail["verified_ancestor_sha"] = json!(proof);
        detail["integration_sha"] = sha;
        depends_on.push(detail);
    }
    let mut required_by = Vec::new();
    let mut conflicts_with = Vec::new();
    for other in array_or_empty(&plan["tasks"]) {
        let other_id = string_or_empty(&other["id"]);
        let row = &rows[other_id];
        if array_or_empty(&other["depends"])
            .iter()
            .any(|dep| dep == id)
        {
            let mut detail = json!({"task_id":other_id,"state":row["state"]});
            if let Some(value) = edge(other, id).get("needed_for") {
                detail["needed_for"] = value.clone();
            }
            required_by.push(detail);
        }
        if other_id == id || row["state"] == "integrated" {
            continue;
        }
        let paths: BTreeSet<_> = array_or_empty(&task["owns"])
            .iter()
            .map(string_or_empty)
            .filter(|path| owns(path, &other["owns"]))
            .chain(
                array_or_empty(&other["owns"])
                    .iter()
                    .map(string_or_empty)
                    .filter(|path| owns(path, &task["owns"])),
            )
            .collect();
        if !paths.is_empty() {
            conflicts_with.push(json!({"task_id":other_id,"paths":paths}));
        }
    }
    let related: Vec<_> = array_or_empty(&task["related_to"])
        .iter()
        .map(|edge| {
            let mut reference = edge.clone();
            let id = string_or_empty(&edge["task_id"]);
            reference["state"] = rows[id]["state"].clone();
            if reference["state"] == "integrated" {
                reference["reference_sha"] = recorded.get(id).unwrap_or(&rows[id]["head"]).clone();
            }
            reference
        })
        .collect();
    Ok(
        json!({"depends_on":depends_on,"required_by":required_by,"related_to":related,"conflicts_with":conflicts_with}),
    )
}

pub fn packet(store: &Store, run: &str, task: &Value) -> Result<Value> {
    let id = string_or_empty(&task["id"]);
    let rows = store.rows(
        "SELECT d.*,s.request_id,s.revision,n.kind FROM decisions d
        LEFT JOIN decision_sources s ON s.decision_id=d.id LEFT JOIN notices n ON n.id=s.request_id
        WHERE d.run_id=? AND (d.task_id IS NULL OR d.task_id=?) ORDER BY d.id",
        &[&run, &id],
    )?;
    let mut decisions = Vec::<Value>::new();
    for row in rows {
        if matches!(string_or_empty(&row["kind"]), "action" | "approval") {
            continue;
        }
        let key = row["request_id"].as_i64().map_or_else(
            || format!("decision-{}", row["id"]),
            |id| format!("Y-{id:02}"),
        );
        let scope = if row["task_id"].is_null() {
            json!({"run_id":run})
        } else {
            json!({"task_id":row["task_id"]})
        };
        let item =
            json!({"id":key,"text":row["note"],"plan_revision":row["revision"],"scope":scope});
        if let Some(existing) = decisions.iter_mut().find(|value| value["id"] == key) {
            *existing = item;
        } else {
            decisions.push(item);
        }
    }
    let mut open_findings = Vec::new();
    for finding in store
        .findings(run, Some(id))?
        .into_iter()
        .filter(|item| item["state"] == "open")
    {
        let mut item = json!({"plan_revision":finding["revision"]});
        for key in [
            "id",
            "acceptance_id",
            "location",
            "reviewed_sha",
            "source_attempt_id",
            "evidence",
            "required_outcome",
        ] {
            item[key] = finding[key].clone();
        }
        open_findings.push(item);
    }
    Ok(json!({"acceptance":criteria(task)?,"decisions":decisions,"open_findings":open_findings}))
}

pub fn changes(request: &Value, result: &Value) -> Result<(Vec<Value>, Vec<Value>)> {
    if request["role"] != "review"
        || !matches!(
            string_or_empty(&result["status"]),
            "pass" | "changes_requested"
        )
    {
        return Ok((Vec::new(), Vec::new()));
    }
    for key in ["findings", "finding_resolutions"] {
        if result.get(key).is_some_and(|value| !value.is_array()) {
            bail!("findings and finding_resolutions must be lists");
        }
    }
    let context = &request["context"];
    let acceptance: HashSet<_> = array_or_empty(&context["acceptance"])
        .iter()
        .map(|item| string_or_empty(&item["id"]))
        .collect();
    let open: HashSet<_> = array_or_empty(&context["open_findings"])
        .iter()
        .map(|item| string_or_empty(&item["id"]))
        .collect();
    let mut additions = Vec::new();
    for item in array_or_empty(&result["findings"]) {
        let id = text(&item["acceptance_id"], "finding acceptance id")?;
        identifier(id, "finding acceptance id")?;
        if !acceptance.contains(id) {
            bail!("review finding references unknown acceptance id {id}");
        }
        let mut detail = json!({"acceptance_id":id});
        for key in ["location", "evidence", "required_outcome"] {
            detail[key] = json!(text(&item[key], &format!("finding {key}"))?);
        }
        if additions.contains(&detail) {
            bail!("review reported the same finding twice");
        }
        additions.push(detail);
    }
    let mut seen = HashSet::new();
    let mut closed = 0;
    let mut resolutions = Vec::new();
    for item in array_or_empty(&result["finding_resolutions"]) {
        let id = text(&item["id"], "finding id")?;
        identifier(id, "finding id")?;
        if !open.contains(id) || !seen.insert(id) {
            bail!("review resolution does not identify one open finding: {id}");
        }
        let status = text(&item["status"], "finding resolution status")?;
        if !matches!(status, "resolved" | "open") {
            bail!("finding resolution status must be resolved or open");
        }
        closed += usize::from(status == "resolved");
        resolutions.push(json!({"id":id,"status":status,"evidence":text(&item["evidence"],"resolution evidence")?}));
    }
    let remaining_or_added = closed < open.len() || !additions.is_empty();
    if result["status"] == "pass" && remaining_or_added {
        bail!("review pass requires all open findings to be resolved and no new findings");
    }
    if result["status"] == "changes_requested"
        && result.get("findings").is_some()
        && !remaining_or_added
    {
        bail!("changes_requested requires new or still-open findings");
    }
    Ok((additions, resolutions))
}

pub fn save(
    store: &Store,
    request: &Value,
    additions: Vec<Value>,
    resolutions: Vec<Value>,
) -> Result<()> {
    let run = string_or_empty(&request["run_id"]);
    let task = string_or_empty(&request["task"]["id"]);
    if !additions.is_empty() {
        let mut number: i64 = store.0.query_row(
            "SELECT COUNT(*) FROM review_findings WHERE run_id=? AND task_id=?",
            params![run, task],
            |row| row.get(0),
        )?;
        for detail in additions {
            number += 1;
            store.0.execute(
                "INSERT INTO review_findings VALUES (?,?,?,'open',?,?,?,?,NULL)",
                params![
                    run,
                    task,
                    format!("F-{number:02}"),
                    detail.to_string(),
                    string_or_empty(&request["attempt_id"]),
                    string_or_empty(&request["head"]),
                    request["plan_revision"].as_i64()
                ],
            )?;
        }
    }
    for resolution in resolutions {
        let evidence = json!({"attempt_id":request["attempt_id"],"reviewed_sha":request["head"],
            "plan_revision":request["plan_revision"],"evidence":resolution["evidence"]});
        store.0.execute(
            "UPDATE review_findings SET state=?,resolution=? WHERE run_id=? AND task_id=? AND id=?",
            params![
                string_or_empty(&resolution["status"]),
                evidence.to_string(),
                run,
                task,
                string_or_empty(&resolution["id"])
            ],
        )?;
    }
    Ok(())
}

pub fn supersede(store: &Store, id: &str, before: &Value, after: Option<&Value>) -> Result<()> {
    let task = string_or_empty(&before["id"]);
    let old = criteria(before)?;
    let new = after.map(criteria).transpose()?.unwrap_or_default();
    let changed = after.is_none_or(|after| before["owns"] != after["owns"]);
    for finding in store
        .findings(id, Some(task))?
        .iter()
        .filter(|value| value["state"] == "open")
    {
        let criterion = &finding["acceptance_id"];
        if changed
            || old.iter().find(|value| &value["id"] == criterion)
                != new.iter().find(|value| &value["id"] == criterion)
        {
            store.0.execute("UPDATE review_findings SET state='superseded' WHERE run_id=? AND task_id=? AND id=?",
                params![id, task, string_or_empty(&finding["id"])])?;
        }
    }
    Ok(())
}
