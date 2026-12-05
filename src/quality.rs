use crate::{
    adapter::{invoke_measured, Action},
    agent::{Assignment, BlockerKind, Outcome, Role, Status},
    context,
    contract::{array_or_empty, owns, string_or_empty, text},
    engine::{id, Engine},
    failure::DuplicatesFound,
    plan::{Acceptance, DuplicateMode, Quality, Task},
    process::{git_command, run_with_limit, Repo},
    verification,
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Instant,
};
use tree_sitter::{Node, Parser};

const QUALITY_TASK: &str = "__quality__";

/// Summarize duplicate groups for people and agents.
pub fn describe(groups: &[Value]) -> String {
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
    format!(
        "Found {} new or growing group(s) of duplicated Python functions. {examples}",
        groups.len()
    )
}

/// Run the duplicate audit between two commits and record it as an attempt.
///
/// In blocking mode a finding or an unparsable changed file is recorded as
/// `failed` and returned as an error. Otherwise it is recorded as `warning`
/// and the run continues.
pub fn duplicate_audit(
    engine: &Engine,
    base: &str,
    head: &str,
    ignore: &[String],
    task: Option<&str>,
    role: &str,
    block: bool,
) -> Result<()> {
    let attempt = id();
    let request = json!({"attempt_id":attempt,"base":base,"head":head,"ignore_paths":ignore,
        "plan_revision":engine.settings.revision,"mode":if block {"block"} else {"warn"}});
    engine.attempt(&attempt, task, role, &request)?;
    let started = Instant::now();
    let outcome = duplicates(engine.repo, base, head, ignore, engine.timeout());
    engine.store.record_duration(&attempt, started.elapsed())?;
    let problem = if block { "failed" } else { "warning" };
    match outcome {
        Ok(groups) if groups.is_empty() => engine.result(&attempt, "ok", &json!({"duplicates":[]})),
        Ok(groups) => {
            let error = describe(&groups);
            engine.result(
                &attempt,
                problem,
                &json!({"duplicates":groups,"error":error}),
            )?;
            if block {
                return Err(DuplicatesFound(error).into());
            }
            Ok(())
        }
        Err(error) => {
            engine.result(
                &attempt,
                problem,
                &json!({"duplicates":[],"error":format!("{error:#}")}),
            )?;
            if block {
                return Err(error);
            }
            Ok(())
        }
    }
}

pub fn verify(engine: &Engine, path: &Path, commit: &str) -> Result<()> {
    let policy = engine.plan.quality();
    engine.verify_checks(
        &policy.checks,
        &engine.setup_key(None),
        true,
        path,
        "quality_command",
        None,
    )?;
    let base = string_or_empty(&engine.run["base"]);
    if policy.python_duplicates != DuplicateMode::Off {
        duplicate_audit(
            engine,
            base,
            commit,
            &policy.ignore_paths,
            None,
            "quality_duplicates",
            policy.python_duplicates == DuplicateMode::Block,
        )?;
    }
    let criterion = |id: &str, text: &str| Acceptance::Item {
        id: id.into(),
        text: text.into(),
        refs: Vec::new(),
        check: None,
    };
    let task = Task {
        id: QUALITY_TASK.into(),
        goal: "Review the integrated diff for reuse and quality.".into(),
        title: None,
        depends: Vec::new(),
        owns: engine.repo.changed(base, commit)?,
        acceptance: vec![
            criterion("AC-REUSE", "Reuse shared implementations and avoid duplicating behavior across the integrated changes."),
            criterion("AC-INTEGRATION", "Inspect the combined changes for behavior regressions and gaps in acceptance checks."),
        ],
        setup: Vec::new(),
        verify: Vec::new(),
        dependency_context: Vec::new(),
        related_to: Vec::new(),
    };
    let packet = context::packet(engine.store, engine.id, &task)?;
    if policy.review || !array_or_empty(&packet["open_findings"]).is_empty() {
        review(engine, commit, &policy, task, packet)?;
    }
    Ok(())
}

/// What a whole-branch review leaves behind, even when it fails.
struct ReviewRecord {
    report: Value,
    /// Findings the review added and resolved.
    changes: (Vec<Value>, Vec<Value>),
    usage: Option<Value>,
}

fn review(
    engine: &Engine,
    commit: &str,
    policy: &Quality,
    task: Task,
    packet: Value,
) -> Result<()> {
    let attempt = id();
    let path = engine.workspace("quality-review", &attempt);
    let request = review_request(engine, commit, policy, &task, packet, &attempt, &path)?;
    engine.attempt(&attempt, None, "quality_review", &request.to_value())?;
    let mut record = ReviewRecord {
        report: json!({}),
        changes: (Vec::new(), Vec::new()),
        usage: None,
    };
    let started = Instant::now();
    let outcome = run_review(engine, commit, policy, &request, &path, &mut record);
    let elapsed = started.elapsed();
    engine.discard(&path);
    if let Err(error) = &outcome {
        record.report["error"] = json!(error.to_string());
    }
    engine.store.atomic(|| {
        engine.store.record_duration(&attempt, elapsed)?;
        engine.store.record_usage(&attempt, record.usage.as_ref())?;
        context::save(engine.store, &request, record.changes.0, record.changes.1)?;
        engine.result(
            &attempt,
            if outcome.is_ok() { "ok" } else { "failed" },
            &record.report,
        )
    })?;
    outcome
}

/// The request for a review of the whole integrated branch: the decisions,
/// the checks already run and every task's scope and acceptance criteria.
fn review_request(
    engine: &Engine,
    commit: &str,
    policy: &Quality,
    task: &Task,
    mut packet: Value,
    attempt: &str,
    path: &Path,
) -> Result<Assignment> {
    packet["decisions"] = json!(context::decisions(engine.store, engine.id, None)?);
    packet["verified_commands"] = json!(engine
        .plan
        .final_verify
        .iter()
        .chain(&policy.checks)
        .collect::<Vec<_>>());
    packet["work_packages"] = json!(engine
        .plan
        .tasks
        .iter()
        .map(|task| json!({"id":task.id,"goal":task.goal,"owns":task.owns,"acceptance":task.criteria()}))
        .collect::<Vec<_>>());
    let mut request = Assignment::new(
        attempt,
        engine.settings.revision,
        Role::Review,
        engine.id,
        &engine.plan,
        task,
        commit,
        path.to_path_buf(),
    );
    request.review_scope = Some("integrated".into());
    request.base = engine.run["base"].as_str().map(str::to_owned);
    request.context = packet;
    Ok(request)
}

/// Run the review in a worktree of `commit` and check what it says. The
/// report, findings and usage are put in `record` as they become known.
fn run_review(
    engine: &Engine,
    commit: &str,
    policy: &Quality,
    request: &Assignment,
    path: &Path,
    record: &mut ReviewRecord,
) -> Result<()> {
    engine.repo.worktree(path, commit, None)?;
    let invocation = invoke_measured(
        engine.settings.agent.as_deref(),
        engine.settings.auth,
        &request.to_value(),
        path,
        engine.timeout(),
        &engine.profile,
        &engine.settings.config,
    );
    record.usage = invocation.usage;
    let result = invocation.reply?;
    record.report["review"] = result.clone();
    let verified = policy
        .verify_findings
        .then(|| {
            verification::verify(
                request,
                &result,
                path,
                engine.settings.agent.as_deref(),
                engine.settings.auth,
                engine.timeout(),
                &engine.profile,
                &engine.settings.config,
            )
        })
        .flatten()
        .map(|(spent, verdicts)| {
            record.usage = crate::usage::combine(record.usage.take(), spent);
            record.report["verification"] = verdicts.clone();
            verdicts
        });
    let outcome = Outcome::parse(&result, request)?;
    if outcome.head.as_deref() != Some(commit)
        || engine.repo.clean_head(path, &BTreeSet::new())? != commit
    {
        bail!("integrated review must attest the delivery commit in a clean worktree");
    }
    if outcome.status == Status::Blocked {
        return Err(blocked_review(&outcome)?);
    }
    if !matches!(outcome.status, Status::Pass | Status::ChangesRequested) {
        bail!("invalid integrated review verdict");
    }
    let (mut findings, resolutions) = context::changes(request, &outcome)?;
    let cleared = verified
        .as_ref()
        .map_or(0, |verdicts| verification::apply(&mut findings, verdicts));
    // A change request whose blocking findings were all refuted passes.
    let rejected = outcome.status == Status::ChangesRequested
        && (cleared == 0 || context::blocks(request, &findings, &resolutions));
    let complaint = if rejected {
        Some(changes_requested(request, &findings, &resolutions)?)
    } else {
        None
    };
    record.report["findings"] = json!(findings);
    record.report["finding_resolutions"] = json!(resolutions);
    record.changes = (findings, resolutions);
    match complaint {
        Some(error) => bail!("{error}"),
        None => Ok(()),
    }
}

/// The error for a review that could not give a verdict: an action the user
/// can take, or a plain failure.
fn blocked_review(outcome: &Outcome) -> Result<anyhow::Error> {
    let summary = outcome.summary.as_str();
    let action = outcome
        .blocker
        .as_ref()
        .filter(|blocker| blocker.kind == BlockerKind::Action);
    let Some(blocker) = action else {
        return Ok(anyhow::anyhow!(
            "The whole-branch review is blocked. {summary}"
        ));
    };
    let field = |value: &Option<String>, label: &str| -> Result<String> {
        Ok(text(&json!(value), label)?.to_owned())
    };
    Ok(Action {
        message: summary.into(),
        recommendation: field(&blocker.recommendation, "review action")?,
        reason: field(&blocker.reason, "review action reason")?,
    }
    .into())
}

/// The message for a review that asked for changes: how many findings are
/// still open or blocking, with the first few.
fn changes_requested(
    request: &Assignment,
    findings: &[Value],
    resolutions: &[Value],
) -> Result<String> {
    let remaining = array_or_empty(&request.context["open_findings"])
        .iter()
        .filter(|item| {
            !resolutions
                .iter()
                .any(|resolved| resolved["status"] == "resolved" && resolved["id"] == item["id"])
        })
        .chain(findings.iter().filter(|item| context::is_blocking(item)))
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
    Ok(format!(
        "The whole-branch review requested changes for {} finding(s). {examples}",
        remaining.len()
    ))
}

fn python_tree(repo: &Repo, commit: &str, ignore: &[String]) -> Result<BTreeMap<String, String>> {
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
    ignore: &[String],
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
    let parsed = parse_blobs(repo, names, &changed, timeout)?;
    Ok(repeated(&before, &after, &parsed))
}

/// Parse every blob in `names` (sha to path) and list its functions. Blobs that
/// do not parse are skipped, unless they changed: then the review cannot go on.
fn parse_blobs<'a>(
    repo: &Repo,
    names: BTreeMap<&'a str, &str>,
    changed: &BTreeSet<&str>,
    timeout: u64,
) -> Result<BTreeMap<&'a str, Vec<Function>>> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    let mut parsed = BTreeMap::new();
    let input = names
        .keys()
        .map(|sha| format!("{sha}\n"))
        .collect::<String>();
    let mut command = git_command();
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
    Ok(parsed)
}

/// Function bodies that appear more than once in `after`, beyond how often
/// they already appeared in `before`.
fn repeated(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
    parsed: &BTreeMap<&str, Vec<Function>>,
) -> Vec<Value> {
    let mut baseline = BTreeMap::<&str, usize>::new();
    for sha in before.values() {
        if let Some(functions) = parsed.get(sha.as_str()) {
            for function in functions {
                *baseline.entry(&function.fingerprint).or_default() += 1;
            }
        }
    }
    let mut groups = BTreeMap::<&str, Vec<Value>>::new();
    for (path, sha) in after {
        if let Some(functions) = parsed.get(sha.as_str()) {
            for function in functions {
                groups
                    .entry(&function.fingerprint)
                    .or_default()
                    .push(json!({"path":path,"line":function.line,"name":function.name}));
            }
        }
    }
    groups
        .into_iter()
        .filter_map(|(key, locations)| {
            let count = baseline.get(key).copied().unwrap_or(0);
            (locations.len() > count.max(1))
                .then(|| json!({"baseline_count":count,"locations":locations}))
        })
        .collect()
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
        let boilerplate = statements.len() == 1 && trivial(statements[0], source)
            || statements.iter().all(|statement| field_store(*statement));
        if !statements.is_empty() && !boilerplate {
            let mut fingerprint = if node.child(0).is_some_and(|first| first.kind() == "async") {
                "async".to_string()
            } else {
                "sync".into()
            };
            // Local names are numbered by first use, so renaming a parameter
            // or a local variable does not hide a copied function.
            let mut bound = BTreeSet::new();
            if let Some(parameters) = node.child_by_field_name("parameters") {
                bind_parameters(parameters, source, &mut bound);
            }
            for statement in &statements {
                bind_targets_in(*statement, source, &mut bound);
            }
            let mut renamer = Renamer {
                bound,
                order: BTreeMap::new(),
            };
            for statement in statements {
                fingerprint_node(statement, source, &mut fingerprint, &mut renamer);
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

struct Renamer {
    bound: BTreeSet<Vec<u8>>,
    order: BTreeMap<Vec<u8>, usize>,
}

fn span<'s>(node: Node<'_>, source: &'s [u8]) -> &'s [u8] {
    &source[node.byte_range()]
}

fn bind_parameters(parameters: Node<'_>, source: &[u8], bound: &mut BTreeSet<Vec<u8>>) {
    let mut cursor = parameters.walk();
    for parameter in parameters.named_children(&mut cursor) {
        let name = match parameter.kind() {
            "identifier" => Some(parameter),
            "default_parameter" | "typed_default_parameter" => {
                parameter.child_by_field_name("name")
            }
            "typed_parameter" | "list_splat_pattern" | "dictionary_splat_pattern" => {
                let mut inner = parameter.walk();
                let found = parameter
                    .named_children(&mut inner)
                    .find(|child| child.kind() == "identifier");
                found
            }
            _ => None,
        };
        if let Some(name) = name.filter(|name| name.kind() == "identifier") {
            bound.insert(span(name, source).to_vec());
        }
    }
}

/// Collect names bound by assignment-like targets, without entering nested
/// scopes.
fn bind_targets_in(node: Node<'_>, source: &[u8], bound: &mut BTreeSet<Vec<u8>>) {
    if matches!(
        node.kind(),
        "function_definition" | "class_definition" | "lambda"
    ) {
        return;
    }
    let target = match node.kind() {
        "assignment" | "augmented_assignment" | "for_statement" | "for_in_clause" => {
            node.child_by_field_name("left")
        }
        "named_expression" => node.child_by_field_name("name"),
        "as_pattern" => node.child_by_field_name("alias"),
        _ => None,
    };
    if let Some(target) = target {
        bind_pattern(target, source, bound);
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        bind_targets_in(child, source, bound);
    }
}

fn bind_pattern(node: Node<'_>, source: &[u8], bound: &mut BTreeSet<Vec<u8>>) {
    match node.kind() {
        "identifier" => {
            bound.insert(span(node, source).to_vec());
        }
        // `self.x = ...` and `items[0] = ...` bind no new local name.
        "attribute" | "subscript" => {}
        _ => {
            let mut cursor = node.walk();
            for child in node.named_children(&mut cursor) {
                bind_pattern(child, source, bound);
            }
        }
    }
}

/// `self.name = name` style statements that only copy values into fields.
fn field_store(statement: Node<'_>) -> bool {
    let Some(assignment) = statement
        .named_child(0)
        .filter(|_| statement.kind() == "expression_statement")
        .filter(|child| child.kind() == "assignment")
    else {
        return false;
    };
    let left = assignment.child_by_field_name("left");
    let right = assignment.child_by_field_name("right");
    left.is_some_and(|left| left.kind() == "attribute")
        && right.is_some_and(|right| {
            matches!(
                right.kind(),
                "identifier"
                    | "attribute"
                    | "string"
                    | "integer"
                    | "float"
                    | "true"
                    | "false"
                    | "none"
                    | "list"
                    | "dictionary"
                    | "tuple"
                    | "set"
            ) && (right.named_child_count() == 0 || matches!(right.kind(), "attribute" | "string"))
        })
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

fn fingerprint_node(node: Node<'_>, source: &[u8], output: &mut String, renamer: &mut Renamer) {
    if node.kind() == "comment" {
        return;
    }
    if node.kind() == "parenthesized_expression" && node.named_child_count() == 1 {
        if let Some(inner) = node.named_child(0) {
            fingerprint_node(inner, source, output, renamer);
            return;
        }
    }
    output.push('(');
    output.push_str(node.kind());
    if node.child_count() == 0 && node.is_named() {
        output.push(' ');
        let token = span(node, source);
        if matches!(node.kind(), "string_start" | "string_end") {
            // Quote style changes the token spelling, while prefixes and literal content carry semantics.
            let normalized: Vec<_> = token
                .iter()
                .map(|byte| if *byte == b'\'' { b'"' } else { *byte })
                .collect();
            output.push_str(&format!("{normalized:?}"));
        } else if node.kind() == "identifier" && is_local_use(node) && renamer.bound.contains(token)
        {
            let next = renamer.order.len();
            let index = *renamer.order.entry(token.to_vec()).or_insert(next);
            output.push_str(&format!("${index}"));
        } else {
            output.push_str(&format!("{token:?}"));
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        fingerprint_node(child, source, output, renamer);
    }
    output.push(')');
}

/// Field names after a dot and keyword-argument names are part of the API,
/// not local variables, even when spelled like one.
fn is_local_use(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let field = |name| parent.child_by_field_name(name) == Some(node);
    !((parent.kind() == "attribute" && field("attribute"))
        || (parent.kind() == "keyword_argument" && field("name")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn functions(source: &str) -> Vec<Function> {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_python::LANGUAGE.into())
            .unwrap();
        let tree = parser.parse(source, None).unwrap();
        let mut found = Vec::new();
        collect(tree.root_node(), source.as_bytes(), &mut found);
        found
    }

    fn same(left: &str, right: &str) -> bool {
        let (left, right) = (functions(left), functions(right));
        assert_eq!(
            (left.len(), right.len()),
            (1, 1),
            "each sample has one checked function"
        );
        left[0].fingerprint == right[0].fingerprint
    }

    #[test]
    fn renamed_locals_and_parameters_still_match() {
        assert!(same(
            "def a(value):\n    cleaned = value.strip()\n    return cleaned.lower()\n",
            "def b(text):\n    out = text.strip()\n    return out.lower()\n",
        ));
    }

    #[test]
    fn different_calls_attributes_and_keywords_differ() {
        assert!(!same(
            "def a(x):\n    return load(x)\n",
            "def b(x):\n    return save(x)\n"
        ));
        assert!(!same(
            "def a(self):\n    return self.w * 2\n",
            "def b(self):\n    return self.h * 2\n"
        ));
        assert!(!same(
            "def a(x):\n    return f(x, mode=x)\n",
            "def b(x):\n    return f(x, kind=x)\n"
        ));
    }

    #[test]
    fn field_store_boilerplate_is_ignored() {
        let source = "class A:\n    def __init__(self, name, size=1):\n        self.name = name\n        self.size = size\n        self.items = []\n";
        assert!(functions(source).is_empty());
    }

    #[test]
    fn nested_scopes_keep_their_own_names() {
        let left =
            functions("def a(x):\n    def inner(y):\n        return y + 1\n    return inner(x)\n");
        let right =
            functions("def b(x):\n    def inner(y):\n        return y + 2\n    return inner(x)\n");
        assert_eq!((left.len(), right.len()), (2, 2));
        assert_ne!(
            left[0].fingerprint, right[0].fingerprint,
            "outer bodies differ"
        );
        assert_ne!(
            left[1].fingerprint, right[1].fingerprint,
            "inner bodies differ"
        );
    }
}
