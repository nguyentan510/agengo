use crate::{
    adapter::{invoke, Action},
    context,
    contract::{array_or_empty, criteria, owns, quality, string_or_empty, text},
    engine::{id, verify_reply, Engine},
    process::{run_with_limit, Repo},
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
    time::Instant,
};
use tree_sitter::{Node, Parser};

const QUALITY_TASK: &str = "__quality__";

pub fn verify(engine: &Engine, path: &Path, commit: &str) -> Result<()> {
    let policy = quality(&engine.plan)?;
    engine.checks(
        array_or_empty(&policy["checks"]),
        path,
        "quality_command",
        None,
    )?;
    let base = string_or_empty(&engine.run["base"]);
    if policy["python_duplicates"] == true {
        let attempt = id();
        let request = json!({"attempt_id":attempt,"base":base,"head":commit,"ignore_paths":policy["ignore_paths"]});
        engine.attempt(&attempt, None, "quality_duplicates", &request)?;
        let started = Instant::now();
        let outcome = duplicates(
            engine.repo,
            base,
            commit,
            &policy["ignore_paths"],
            engine.timeout(),
        );
        engine.store.record_duration(&attempt, started.elapsed())?;
        let report = match outcome {
            Ok(groups) if groups.is_empty() => json!({"duplicates":[]}),
            Ok(groups) => {
                let examples = groups
                    .iter()
                    .take(3)
                    .map(|group| {
                        array_or_empty(&group["locations"])
                            .iter()
                            .take(4)
                            .map(|item| {
                                format!(
                                    "{}:{} ({})",
                                    string_or_empty(&item["path"]),
                                    item["line"],
                                    string_or_empty(&item["name"])
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(" = ")
                    })
                    .collect::<Vec<_>>()
                    .join(". ");
                let error = format!(
                    "Phát hiện {} nhóm hàm Python trùng mới hoặc tăng bản sao. {examples}",
                    groups.len()
                );
                engine.result(
                    &attempt,
                    "failed",
                    &json!({"duplicates":groups,"error":error}),
                )?;
                bail!("{error}");
            }
            Err(error) => {
                engine.result(&attempt, "failed", &json!({"error":error.to_string()}))?;
                return Err(error);
            }
        };
        engine.result(&attempt, "ok", &report)?;
    }
    let task = json!({"id":QUALITY_TASK,"goal":"Review the integrated diff for reuse and quality.",
    "owns":engine.repo.changed(base,commit)?,"verify":[],"acceptance":[
        {"id":"AC-REUSE","text":"Reuse shared implementations and avoid duplicating behavior across the integrated changes."},
        {"id":"AC-INTEGRATION","text":"Inspect the combined changes for behavior regressions and gaps in acceptance checks."}
    ]});
    let packet = context::packet(engine.store, engine.id, &task)?;
    if policy["review"] == true || !array_or_empty(&packet["open_findings"]).is_empty() {
        review(engine, commit, &policy, task, packet)?;
    }
    Ok(())
}

fn review(
    engine: &Engine,
    commit: &str,
    policy: &Value,
    task: Value,
    mut packet: Value,
) -> Result<()> {
    let attempt = id();
    let path = engine.workspace("quality-review", &attempt);
    packet["decisions"] =
        context::packet(engine.store, engine.id, &json!({"id":null,"acceptance":[]}))?["decisions"]
            .clone();
    packet["verified_commands"] = json!(array_or_empty(&engine.plan["final_verify"])
        .iter()
        .chain(array_or_empty(&policy["checks"]))
        .collect::<Vec<_>>());
    packet["work_packages"] = json!(array_or_empty(&engine.plan["tasks"]).iter().map(|task|
        Ok(json!({"id":task["id"],"goal":task["goal"],"owns":task["owns"],"acceptance":criteria(task)?})))
        .collect::<Result<Vec<Value>>>()?);
    let request = json!({"schema_version":1,"message_id":attempt,"attempt_id":attempt,"run_id":engine.id,
        "plan_revision":engine.run["revision"],"role":"review","review_scope":"integrated",
        "project_goal":engine.plan["goal"],"base":engine.run["base"],"head":commit,"integration_sha":commit,
        "worktree":path,"feedback":null,"decisions":[],"task":task,"context":packet});
    engine.attempt(&attempt, None, "quality_review", &request)?;
    let mut report = json!({});
    let mut changes = (Vec::new(), Vec::new());
    let started = Instant::now();
    let outcome = (|| -> Result<()> {
        engine.repo.worktree(&path, commit, None)?;
        let result = invoke(
            engine.run["agent"].as_str(),
            &request,
            &path,
            engine.timeout(),
            &engine.profile,
        )?;
        report["review"] = result.clone();
        verify_reply(&request, &result)?;
        let status = text(&result["status"], "integrated review status")?;
        let summary = text(&result["summary"], "integrated review summary")?;
        if result["head"] != commit || engine.repo.clean_head(&path, &BTreeSet::new())? != commit {
            bail!("integrated review must attest the delivery commit in a clean worktree");
        }
        if status == "blocked" {
            if result["blocker"]["kind"] == "action" {
                return Err(Action {
                    message: summary.into(),
                    recommendation: text(&result["blocker"]["recommendation"], "review action")?
                        .into(),
                    reason: text(&result["blocker"]["reason"], "review action reason")?.into(),
                }
                .into());
            }
            bail!("Review toàn nhánh bị chặn. {summary}");
        }
        if !matches!(status, "pass" | "changes_requested") {
            bail!("invalid integrated review verdict");
        }
        let (findings, resolutions) = context::changes(&request, &result)?;
        if status == "changes_requested" {
            let remaining = array_or_empty(&request["context"]["open_findings"])
                .iter()
                .filter(|item| {
                    !resolutions.iter().any(|resolved| {
                        resolved["status"] == "resolved" && resolved["id"] == item["id"]
                    })
                })
                .chain(&findings)
                .collect::<Vec<_>>();
            if remaining.is_empty() {
                bail!("integrated review changes_requested requires concrete findings");
            }
            let examples = remaining
                .iter()
                .take(3)
                .map(|item| {
                    format!(
                        "{} — {}",
                        string_or_empty(&item["location"]),
                        string_or_empty(&item["required_outcome"])
                    )
                })
                .collect::<Vec<_>>()
                .join(". ");
            let error = format!(
                "Review toàn nhánh yêu cầu sửa {} finding. {examples}",
                remaining.len()
            );
            report["findings"] = json!(findings);
            report["finding_resolutions"] = json!(resolutions);
            changes = (findings, resolutions);
            bail!("{error}");
        }
        report["findings"] = json!(findings);
        report["finding_resolutions"] = json!(resolutions);
        changes = (findings, resolutions);
        Ok(())
    })();
    let elapsed = started.elapsed();
    engine.discard(&path);
    if let Err(error) = &outcome {
        report["error"] = json!(error.to_string());
    }
    engine.store.atomic(|| {
        engine.store.record_duration(&attempt, elapsed)?;
        context::save(engine.store, &request, changes.0, changes.1)?;
        engine.result(
            &attempt,
            if outcome.is_ok() { "ok" } else { "failed" },
            &report,
        )
    })?;
    outcome
}

fn python_tree(repo: &Repo, commit: &str, ignore: &Value) -> Result<BTreeMap<String, String>> {
    let output = repo.git(&["ls-tree", "-rz", commit])?;
    Ok(output
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            let mut meta = meta.split(' ');
            let mode = meta.next()?;
            let kind = meta.next()?;
            let sha = meta.next()?;
            (kind == "blob"
                && matches!(mode, "100644" | "100755")
                && path.ends_with(".py")
                && !owns(path, ignore))
            .then(|| (path.to_owned(), sha.to_owned()))
        })
        .collect())
}

#[derive(Clone)]
struct Function {
    fingerprint: String,
    name: String,
    line: usize,
}

fn duplicates(
    repo: &Repo,
    base: &str,
    head: &str,
    ignore: &Value,
    timeout: u64,
) -> Result<Vec<Value>> {
    let before = python_tree(repo, base, ignore)?;
    let after = python_tree(repo, head, ignore)?;
    if before == after {
        return Ok(Vec::new());
    }
    let names: BTreeMap<_, _> = before
        .iter()
        .chain(&after)
        .map(|(path, sha)| (sha.as_str(), path.as_str()))
        .collect();
    let changed: BTreeSet<_> = after
        .iter()
        .filter(|(path, sha)| before.get(*path) != Some(*sha))
        .map(|(_, sha)| sha.as_str())
        .collect();
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    let mut parsed = BTreeMap::new();
    let input = names
        .keys()
        .map(|sha| format!("{sha}\n"))
        .collect::<String>();
    let mut command = Command::new("git");
    command
        .current_dir(&repo.root)
        .args(["cat-file", "--batch"]);
    // Blob data needs a larger allowance than terminal output.
    let output = run_with_limit(
        &mut command,
        Some(input.as_bytes()),
        Some(timeout),
        128 * 1024 * 1024,
    )?;
    if !output.status.success() {
        bail!("cannot load Git blobs for duplicate review");
    }
    let mut data = output.stdout.as_slice();
    for (sha, path) in names {
        let end = data
            .iter()
            .position(|byte| *byte == b'\n')
            .context("truncated Git blob header")?;
        let header: Vec<_> = std::str::from_utf8(&data[..end])?.split(' ').collect();
        if header.len() != 3 || header[0] != sha || header[1] != "blob" {
            bail!("unexpected Git blob response for {sha}");
        }
        let len = header[2].parse::<usize>()?;
        data = &data[end + 1..];
        let source = data.get(..len).context("truncated Git blob response")?;
        if data.get(len) != Some(&b'\n') {
            bail!("truncated Git blob response for {sha}");
        }
        let tree = parser
            .parse(source, None)
            .context("could not parse Python source")?;
        if tree.root_node().has_error() {
            if changed.contains(sha) {
                bail!("could not parse {path} for Python duplicate review");
            }
        } else {
            let mut functions = Vec::new();
            collect(tree.root_node(), source, &mut functions);
            parsed.insert(sha, functions);
        }
        data = &data[len + 1..];
    }
    let mut baseline = BTreeMap::<&str, usize>::new();
    for sha in before.values() {
        if let Some(functions) = parsed.get(sha.as_str()) {
            for function in functions {
                *baseline.entry(&function.fingerprint).or_default() += 1;
            }
        }
    }
    let mut groups = BTreeMap::<&str, Vec<Value>>::new();
    for (path, sha) in &after {
        if let Some(functions) = parsed.get(sha.as_str()) {
            for function in functions {
                groups
                    .entry(&function.fingerprint)
                    .or_default()
                    .push(json!({"path":path,"line":function.line,"name":function.name}));
            }
        }
    }
    Ok(groups
        .into_iter()
        .filter_map(|(key, locations)| {
            let count = baseline.get(key).copied().unwrap_or(0);
            (locations.len() > count.max(1))
                .then(|| json!({"baseline_count":count,"locations":locations}))
        })
        .collect())
}

fn collect(node: Node<'_>, source: &[u8], found: &mut Vec<Function>) {
    if let ("function_definition", Some(name), Some(body)) = (
        node.kind(),
        node.child_by_field_name("name"),
        node.child_by_field_name("body"),
    ) {
        let mut cursor = body.walk();
        let mut statements: Vec<_> = body
            .named_children(&mut cursor)
            .filter(|node| node.kind() != "comment")
            .collect();
        if statements.first().is_some_and(|node| {
            node.kind() == "expression_statement"
                && node
                    .named_child(0)
                    .is_some_and(|child| matches!(child.kind(), "string" | "concatenated_string"))
        }) {
            statements.remove(0);
        }
        if !statements.is_empty() && !(statements.len() == 1 && trivial(statements[0], source)) {
            let mut fingerprint = if node.child(0).is_some_and(|first| first.kind() == "async") {
                "async".to_string()
            } else {
                "sync".into()
            };
            for statement in statements {
                fingerprint_node(statement, source, &mut fingerprint);
            }
            found.push(Function {
                fingerprint,
                name: String::from_utf8_lossy(&source[name.byte_range()]).into(),
                line: node.start_position().row + 1,
            });
        }
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect(child, source, found);
    }
}

fn trivial(node: Node<'_>, source: &[u8]) -> bool {
    let simple = |value: Node<'_>| {
        matches!(
            value.kind(),
            "string"
                | "concatenated_string"
                | "integer"
                | "float"
                | "true"
                | "false"
                | "none"
                | "ellipsis"
        )
    };
    match node.kind() {
        "pass_statement" => true,
        "expression_statement" => node.named_child(0).is_some_and(simple),
        "return_statement" => node.named_child(0).is_none_or(|value| {
            simple(value) || matches!(value.kind(), "identifier" | "attribute")
        }),
        "raise_statement" => node.named_child(0).is_some_and(|value| {
            let exception = value.child_by_field_name("function").unwrap_or(value);
            &source[exception.byte_range()] == b"NotImplementedError"
        }),
        _ => false,
    }
}

fn fingerprint_node(node: Node<'_>, source: &[u8], output: &mut String) {
    if node.kind() == "comment" {
        return;
    }
    if node.kind() == "parenthesized_expression" && node.named_child_count() == 1 {
        if let Some(inner) = node.named_child(0) {
            fingerprint_node(inner, source, output);
            return;
        }
    }
    output.push('(');
    output.push_str(node.kind());
    if node.child_count() == 0 && node.is_named() {
        output.push(' ');
        let token = &source[node.byte_range()];
        if matches!(node.kind(), "string_start" | "string_end") {
            // Quote style changes the token spelling, while prefixes and literal content carry semantics.
            let normalized: Vec<_> = token
                .iter()
                .map(|byte| if *byte == b'\'' { b'"' } else { *byte })
                .collect();
            output.push_str(&format!("{normalized:?}"));
        } else {
            output.push_str(&format!("{token:?}"));
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        fingerprint_node(child, source, output);
    }
    output.push(')');
}
