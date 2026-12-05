use super::*;

/// How a plan names its spec: relative to the repository root when the file
/// is inside it, so the plan works from any checkout.
pub fn stored_path(path: &Path, root: &Path) -> Result<String> {
    let absolute =
        fs::canonicalize(path).with_context(|| format!("cannot read {}", path.display()))?;
    let root = fs::canonicalize(root)?;
    Ok(match absolute.strip_prefix(&root) {
        Ok(relative) => relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => absolute.display().to_string(),
    })
}

/// Checks a plan against the spec it names (rules C0–C4) and returns the
/// spec with the warnings, or `None` for a plan without a spec. C0–C2 are
/// errors: the spec must be the approved version the plan was drafted from,
/// every reference must exist, and every requirement of the chosen stories
/// must be checked by some acceptance criterion.
pub fn coverage(plan: &Plan, root: &Path) -> Result<Option<(Value, Vec<String>)>> {
    let Some(reference) = &plan.spec else {
        return Ok(None);
    };
    // A path inside the repository is stored relative; refuse one that climbs
    // out with `..`. An absolute path is how `stored_path` names a spec that
    // lives outside the repository.
    if !Path::new(&reference.path).is_absolute() {
        crate::contract::scope_path(&reference.path)
            .with_context(|| format!("plan spec path {:?}", reference.path))?;
    }
    let path = root.join(&reference.path);
    let spec = load(&path)?;
    if !approved(&spec) {
        bail!(
            "C0: {} is not approved or changed after approval; approve it with agengo spec {} --approve and draft the plan again",
            path.display(),
            path.display()
        );
    }
    if spec["approved"]["digest"] != reference.digest.as_str() {
        bail!(
            "C0: the plan was drafted from another version of {}; draft it again with agengo plan --spec",
            path.display()
        );
    }
    let stories = chosen(&spec, "stories", "id", &reference.stories);
    if let Some(missing) = reference
        .stories
        .iter()
        .find(|id| !stories.iter().any(|story| story["id"] == id.as_str()))
    {
        bail!("C0: story {missing} is not in {}", path.display());
    }
    let known: BTreeSet<&str> = array_or_empty(&spec["requirements"])
        .iter()
        .chain(array_or_empty(&spec["success_criteria"]))
        .map(|item| string_or_empty(&item["id"]))
        .collect();
    let selected: Vec<&str> = chosen(&spec, "requirements", "story", &reference.stories)
        .into_iter()
        .map(|item| string_or_empty(&item["id"]))
        .collect();
    let mut covered = BTreeSet::new();
    let mut outside = BTreeSet::new();
    let mut unreferenced = Vec::new();
    for task in &plan.tasks {
        for criterion in task.criteria() {
            if criterion.refs.is_empty() {
                unreferenced.push(format!("{}/{}", task.id, criterion.id));
            }
            for id in criterion.refs {
                if !known.contains(id.as_str()) {
                    bail!(
                        "C1: {}/{} refers to {id}, which is not in {}",
                        task.id,
                        criterion.id,
                        path.display()
                    );
                }
                if id.starts_with("FR-") && !selected.contains(&id.as_str()) {
                    outside.insert(id.clone());
                }
                covered.insert(id);
            }
        }
    }
    let missing: Vec<&str> = selected
        .iter()
        .copied()
        .filter(|id| !covered.contains(*id))
        .collect();
    if !missing.is_empty() {
        bail!(
            "C2: no acceptance criterion checks {}; give each a criterion whose refs name it",
            missing.join(", ")
        );
    }
    let mut warnings = Vec::new();
    if !outside.is_empty() {
        warnings.push(format!(
            "C3: acceptance criteria refer to requirements outside stories {}: {}",
            reference.stories.join(", "),
            outside.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if !unreferenced.is_empty() {
        warnings.push(format!(
            "C4: acceptance criteria without spec refs: {}",
            unreferenced.join(", ")
        ));
    }
    Ok(Some((spec, warnings)))
}

/// Keeps the run's copy of the spec in step with its plan, so reviewers read
/// the version the plan was checked against even if the file changes later.
pub fn keep_with_run(store: &Store, run: &str, plan: &Plan, spec: Option<&Value>) -> Result<()> {
    match (&plan.spec, spec) {
        (Some(reference), Some(body)) => store.0.execute(
            "INSERT OR REPLACE INTO run_specs (run_id,path,digest,stories,body) VALUES (?,?,?,?,?)",
            rusqlite::params![
                run,
                reference.path,
                reference.digest,
                json!(reference.stories).to_string(),
                body.to_string()
            ],
        )?,
        _ => store
            .0
            .execute("DELETE FROM run_specs WHERE run_id=?", [run])?,
    };
    Ok(())
}

/// The spec items an assignment for `task` checks: the requirements its
/// acceptance criteria refer to (every requirement of the run's stories for
/// a task without refs, such as the whole-branch review), all success
/// criteria, and what is out of scope.
pub fn assignment_view(store: &Store, run: &str, task: &Task) -> Result<Option<Value>> {
    let Some(row) = store.one(
        "SELECT stories, body FROM run_specs WHERE run_id=?",
        &[&run],
    )?
    else {
        return Ok(None);
    };
    let stories: Vec<String> = serde_json::from_str(string_or_empty(&row["stories"]))?;
    let spec: Value = serde_json::from_str(string_or_empty(&row["body"]))?;
    let refs: BTreeSet<String> = task
        .criteria()
        .into_iter()
        .flat_map(|criterion| criterion.refs)
        .collect();
    Ok(Some(task_view(&spec, &stories, &refs)))
}

/// The spec's stories that a plan drafted from it leaves out: the plan
/// names the stories it covers, the spec may hold more (for example P2).
pub fn unplanned_stories(spec: &Value, planned: &[String]) -> Vec<String> {
    array_or_empty(&spec["stories"])
        .iter()
        .map(|story| string_or_empty(&story["id"]).to_owned())
        .filter(|id| !planned.contains(id))
        .collect()
}

/// What a builder and reviewer see of the spec: the requirements the task
/// refers to, plus the parts that bound all work.
fn task_view(spec: &Value, stories: &[String], refs: &BTreeSet<String>) -> Value {
    let requirements: Vec<&Value> = if refs.is_empty() {
        chosen(spec, "requirements", "story", stories)
    } else {
        array_or_empty(&spec["requirements"])
            .iter()
            .filter(|item| refs.contains(string_or_empty(&item["id"])))
            .collect()
    };
    json!({
        "requirements": requirements, "success_criteria": spec["success_criteria"],
        "out_of_scope": spec["out_of_scope"],
        "assumptions": spec["assumptions"], "constraints": spec["constraints"],
    })
}

/// Rule C5 (a warning): a command that uses a file which only a task it does
/// not wait for creates. `integration_verify` runs after **every** task is
/// merged, so a path owned by one task fails until that task has landed
/// unless every other task depends on it (or the file is already in the
/// repository, which `tracked` tells). A task's own `verify` has the same
/// problem with a path owned by a task it does not depend on.
pub fn lint_order(plan: &Plan, tracked: &dyn Fn(&str) -> bool) -> Vec<String> {
    let index: std::collections::BTreeMap<&str, &crate::plan::Task> = plan
        .tasks
        .iter()
        .map(|task| (task.id.as_str(), task))
        .collect();
    let ancestors = |id: &str| -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![id.to_owned()];
        while let Some(next) = stack.pop() {
            for dep in index
                .get(next.as_str())
                .map(|t| &t.depends)
                .into_iter()
                .flatten()
            {
                if seen.insert(dep.clone()) {
                    stack.push(dep.clone());
                }
            }
        }
        seen
    };
    let mut warnings = Vec::new();
    let path_of = |token: &str| -> Option<String> {
        let token = token.strip_prefix("./").unwrap_or(token);
        // Only what looks like a file: `npm test` must not match a `test` directory.
        (!token.starts_with('-')
            && !token.contains("://")
            && (token.contains('/') || token.contains('.')))
        .then(|| token.to_owned())
    };
    // Owners of a path, other than the tasks in `except`.
    let owners = |path: &str, except: &BTreeSet<String>| -> Vec<&str> {
        plan.tasks
            .iter()
            .filter(|task| !except.contains(&task.id) && crate::contract::owns(path, &task.owns))
            .map(|task| task.id.as_str())
            .collect()
    };
    for command in &plan.integration_verify {
        for token in command.iter().skip(1).filter_map(|token| path_of(token)) {
            let all: BTreeSet<String> = BTreeSet::new();
            let owning = owners(&token, &all);
            if owning.is_empty() || tracked(&token) {
                continue;
            }
            // Fine when one owner is an ancestor of every other task.
            let first_for_all = owning.iter().any(|owner| {
                plan.tasks
                    .iter()
                    .filter(|task| task.id != *owner)
                    .all(|task| ancestors(&task.id).contains(*owner))
            });
            if !first_for_all {
                warnings.push(format!(
                    "C5: integration_verify runs `{}`, which uses {token} (owned by {}); it runs after every task is merged, so it fails until then. Move it to final_verify, or make every other task depend on {}",
                    command.join(" "),
                    owning.join(", "),
                    owning.join(" or ")
                ));
            }
        }
    }
    for task in &plan.tasks {
        let mut except = ancestors(&task.id);
        except.insert(task.id.clone());
        for command in &task.verify {
            for token in command.iter().skip(1).filter_map(|token| path_of(token)) {
                let owning = owners(&token, &except);
                if !owning.is_empty()
                    && !crate::contract::owns(&token, &task.owns)
                    && !tracked(&token)
                {
                    warnings.push(format!(
                        "C5: {}'s verify runs `{}`, which uses {token} (owned by {}, which {} does not depend on)",
                        task.id,
                        command.join(" "),
                        owning.join(", "),
                        task.id
                    ));
                }
            }
        }
    }
    warnings
}

#[cfg(test)]
mod view_tests {
    use super::*;

    fn lint_plan(depends_t1: &[&str], integration: Vec<&str>) -> Plan {
        let task = |id: &str, owns: &str, depends: &[&str], verify: Vec<&str>| {
            json!({"id":id,"title":id,"goal":id,"depends":depends,"owns":[owns],
                "acceptance":["works"],"verify":[verify]})
        };
        Plan::from_value(
            crate::contract::validate_plan(json!({
                "schema_version":1,"goal":"g",
                "tasks":[
                    task("T1","bin",depends_t1,vec!["node","--test","bin"]),
                    task("T2","samples",&["T1"],vec!["node","--test","samples"]),
                ],
                "integration_verify":[integration],
                "final_verify":[["node","--test"]]
            }))
            .expect("plan"),
        )
        .expect("typed plan")
    }

    #[test]
    fn integration_verify_using_a_later_tasks_file_is_flagged() {
        // The invoice case: T1 runs after T1 merges, but the file is T2's.
        let plan = lint_plan(&[], vec!["node", "bin/invoice.js", "samples/orders.csv"]);
        let warnings = lint_order(&plan, &|_| false);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("C5:") && warnings[0].contains("samples/orders.csv"));
    }

    #[test]
    fn integration_verify_is_fine_when_the_file_is_tracked_or_belongs_to_the_first_task() {
        let plan = lint_plan(&[], vec!["node", "bin/invoice.js"]);
        assert!(lint_order(&plan, &|_| false).is_empty());
        let late = lint_plan(&[], vec!["node", "samples/orders.csv"]);
        assert!(lint_order(&late, &|path| path.starts_with("samples")).is_empty());
    }

    #[test]
    fn a_tasks_verify_using_a_file_of_a_task_it_does_not_wait_for_is_flagged() {
        let plan = Plan::from_value(
            crate::contract::validate_plan(json!({
                "schema_version":1,"goal":"g",
                "tasks":[
                    {"id":"T1","title":"a","goal":"a","owns":["lib"],"acceptance":["x"],
                     "verify":[["node","--test","tests/b.test.js"]]},
                    {"id":"T2","title":"b","goal":"b","owns":["tests"],"acceptance":["x"],
                     "verify":[["node","--test","tests"]]}],
                "final_verify":[["node","--test"]]
            }))
            .expect("plan"),
        )
        .expect("typed plan");
        let warnings = lint_order(&plan, &|_| false);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].starts_with("C5: T1"));
    }

    #[test]
    fn unplanned_stories_lists_the_rest() {
        let spec = json!({"stories":[{"id":"US-1"},{"id":"US-2"},{"id":"US-3"}]});
        let planned = vec!["US-1".to_owned()];
        assert_eq!(unplanned_stories(&spec, &planned), ["US-2", "US-3"]);
        assert!(
            unplanned_stories(&spec, &["US-1".into(), "US-2".into(), "US-3".into()]).is_empty()
        );
    }

    #[test]
    fn task_view_carries_assumptions_and_constraints() {
        let spec = json!({
            "requirements":[{"id":"FR-1","story":"US-1"},{"id":"FR-2","story":"US-2"}],
            "success_criteria":[], "out_of_scope":["x"],
            "assumptions":[{"id":"A-1","text":"Messages stay in English"}],
            "constraints":["Print to the screen"]});
        let refs = BTreeSet::from(["FR-2".to_owned()]);
        let view = task_view(&spec, &["US-1".to_owned()], &refs);
        assert_eq!(view["requirements"].as_array().map(Vec::len), Some(1));
        assert_eq!(view["assumptions"][0]["id"], "A-1");
        assert_eq!(view["constraints"][0], "Print to the screen");
    }
}
