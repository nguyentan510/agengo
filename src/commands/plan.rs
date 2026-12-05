//! `agengo plan`: turn a goal, a spec or a plan file into a validated plan.

use crate::*;

/// Exit code 2 means a `--spec` draft holds questions for the user.
pub(crate) fn plan(args: Plan, cwd: &std::path::Path) -> Result<i32> {
    let plan = match &args.file {
        Some(file) => {
            if args.context.is_some() {
                bail!("--context is only available with --goal, --from or --spec");
            }
            contract::load_plan(file)?.to_value()
        }
        None => draft_with_agent(&args, cwd)?,
    };
    warn_about_coverage(&plan, cwd)?;
    let guidance = args
        .spec
        .as_deref()
        .filter(|_| !array_or_empty(&plan["questions"]).is_empty())
        .map(|path| {
            spec_questions(
                array_or_empty(&plan["questions"]),
                path,
                args.stories.as_deref(),
            )
        });
    if args.brief {
        show_brief(&plan, &args)?;
    } else {
        print_plan(plan, &args.format)?;
    }
    if let Some(guidance) = guidance {
        eprint!("{guidance}");
        return Ok(2);
    }
    Ok(0)
}

/// What a draft made from a spec needs after the planner replies: the
/// reference to put in the plan, and where the draft is kept between rounds.
struct SpecSource {
    reference: Value,
    drafts: spec::Drafts,
    rounds: Value,
}

/// Ask the planner agent for a plan that implements a goal, a spec or an
/// existing plan.
fn draft_with_agent(args: &Plan, cwd: &std::path::Path) -> Result<Value> {
    let repo = Repo::open(cwd)?;
    let profile = contract::profile(args.roles.as_deref())?;
    let agent = adapter::select(args.agent.as_deref(), &repo.root)?;
    adapter::check_sandbox(agent.as_deref(), &repo.root)?;
    let mut request = json!({"schema_version":1,"role":"plan","context":args.context,
        "principles":spec::principles_or_note(&repo.root)?});
    if args.lane == Some(lane::Lane::Single) {
        request["lane"] = json!("single");
    }
    let from_spec = match &args.spec {
        Some(path) => Some(request_from_spec(&mut request, path, args, &repo)?),
        None => {
            request_from_goal(&mut request, args)?;
            None
        }
    };
    eprintln!(
        "agengo: drafting the plan · {} · timeout {}s",
        adapter::label(agent.as_deref(), args.auth.into()),
        args.timeout
    );
    let invocation = adapter::invoke_measured(
        agent.as_deref(),
        args.auth.into(),
        &request,
        &repo.root,
        args.timeout,
        &profile,
        &config::load(&repo.root)?,
    );
    if let Some(summary) = invocation.usage.as_ref().and_then(usage::describe_call) {
        eprintln!("agengo: plan drafting used {summary}");
    }
    let first = invocation.reply?;
    let finish = |draft: Value| -> Result<Value> {
        let plan = finish_draft(draft, from_spec.as_ref())?;
        let complete = array_or_empty(&plan["questions"]).is_empty();
        if args.lane == Some(lane::Lane::Single)
            && complete
            && array_or_empty(&plan["tasks"]).len() != 1
        {
            bail!(
                "lane single needs a plan of exactly one task, not {}",
                array_or_empty(&plan["tasks"]).len()
            );
        }
        Ok(plan)
    };
    match finish(first.clone()) {
        Ok(plan) => Ok(plan),
        Err(error) => {
            // One more try with the validator's message, as a person would
            // do, instead of throwing the whole draft away.
            eprintln!(
                "agengo: the plan did not pass validation ({error:#}); asking the planner to fix exactly that"
            );
            request["repair"] = json!({"error":format!("{error:#}"),"previous":first});
            let again = adapter::invoke_measured(
                agent.as_deref(),
                args.auth.into(),
                &request,
                &repo.root,
                args.timeout,
                &profile,
                &config::load(&repo.root)?,
            );
            if let Some(summary) = again.usage.as_ref().and_then(usage::describe_call) {
                eprintln!("agengo: the second plan draft used {summary}");
            }
            finish(again.reply?)
        }
    }
}

/// Plan from an approved spec: add the spec's stories, and any earlier draft
/// with the decisions recorded since, to the request.
fn request_from_spec(
    request: &mut Value,
    path: &std::path::Path,
    args: &Plan,
    repo: &Repo,
) -> Result<SpecSource> {
    let mut spec = spec::load(path)?;
    if let Some(code) = &args.approve_spec {
        spec::approve_shown(path, &mut spec, code)?;
    }
    if !spec::approved(&spec) {
        bail!(
            "{} is not approved or changed after approval; run agengo spec {} --approve first",
            path.display(),
            path.display()
        );
    }
    let stories = spec::select_stories(&spec, args.stories.as_deref())?;
    request["goal"] = json!(format!(
        "Implement user stories {} of the approved spec in spec.",
        stories.join(", ")
    ));
    request["spec"] = spec::planning_view(&spec, &stories);
    let stored = spec::stored_path(path, &repo.root)?;
    let drafts = spec::Drafts::new(repo, &stored, &stories);
    if let Some(previous) = drafts.previous(&spec)? {
        eprintln!("agengo: revising the previous draft with the decisions recorded since");
        request["previous_draft"] = previous;
    }
    Ok(SpecSource {
        reference: json!({"path":stored,
            "digest":spec["approved"]["digest"],"stories":stories}),
        drafts,
        rounds: spec["rounds"].clone(),
    })
}

/// Plan from an existing plan (`--from`) or a goal (`--goal`).
fn request_from_goal(request: &mut Value, args: &Plan) -> Result<()> {
    if let Some(source) = &args.source_plan {
        let existing = json!(adapter::existing_source(source)?);
        request["existing_plan"] = json!(text(&existing, "existing plan")?);
    } else {
        let goal = json!(args.goal);
        request["goal"] = json!(text(&goal, "goal")?);
    }
    Ok(())
}

/// Check the planner's reply and make it a plan. A draft that still asks is
/// kept, so the next draft revises it instead of starting over; a complete
/// one ends the exchange.
fn finish_draft(mut draft: Value, from_spec: Option<&SpecSource>) -> Result<Value> {
    contract::validate_version(&draft)?;
    contract::normalize_scope_paths(&mut draft);
    if let Some(questions) = draft.get("questions") {
        if !questions.is_array() {
            bail!("questions must be a list");
        }
        for question in array_or_empty(questions) {
            text(question, "questions")?;
        }
    }
    settle_acceptance(&mut draft, from_spec.is_some());
    let Some(source) = from_spec else {
        return finished(draft);
    };
    draft["spec"] = source.reference.clone();
    let complete = array_or_empty(&draft["questions"]).is_empty();
    let draft = finished(draft)?;
    let kept = if complete {
        source.drafts.forget()
    } else {
        source.drafts.remember(&draft, &source.rounds)
    };
    if let Err(error) = kept {
        eprintln!("agengo: warning: cannot keep the draft for the next one: {error:#}");
    }
    Ok(draft)
}

/// A complete draft is validated as a plan; one with questions is kept as is.
fn finished(draft: Value) -> Result<Value> {
    if array_or_empty(&draft["questions"]).is_empty() {
        contract::validate_plan(draft)
    } else {
        Ok(draft)
    }
}

/// Warn about spec requirements the plan does not cover.
fn warn_about_coverage(plan: &Value, cwd: &std::path::Path) -> Result<()> {
    if !array_or_empty(&plan["questions"]).is_empty() {
        return Ok(());
    }
    let typed = plan::Plan::from_value(plan.clone())?;
    let repo = Repo::open(cwd)?;
    let tracked = |path: &str| {
        std::process::Command::new("git")
            .args(["ls-files", "--error-unmatch", "--", path])
            .current_dir(&repo.root)
            .output()
            .is_ok_and(|out| out.status.success())
    };
    for warning in spec::lint_order(&typed, &tracked) {
        eprintln!("agengo: warning: {warning}");
    }
    if plan.get("spec").is_none() {
        return Ok(());
    }
    if let Some((_, warnings)) = spec::coverage(&typed, &repo.root)? {
        for warning in warnings {
            eprintln!("agengo: warning: {warning}");
        }
    }
    if let Some(reference) = &typed.spec {
        let spec = spec::load(&repo.root.join(&reference.path))?;
        if let Some(note) = unplanned_note(&spec, &reference.stories, &reference.path) {
            eprintln!("agengo: {note}");
        }
    }
    Ok(())
}

/// One line naming the spec stories this plan leaves out, and the command
/// that plans them next.
fn unplanned_note(spec: &Value, planned: &[String], path: &str) -> Option<String> {
    let rest = spec::unplanned_stories(spec, planned);
    if rest.is_empty() {
        return None;
    }
    Some(format!(
        "not in this plan: {}. Plan them after this one is delivered with: agengo plan --spec {path} --stories {}",
        rest.join(", "),
        rest.join(",")
    ))
}

/// The plan as a request for the user's approval, or as questions to answer.
fn show_brief(plan: &Value, args: &Plan) -> Result<()> {
    let questions = array_or_empty(&plan["questions"]);
    let title = plan["goal"]
        .as_str()
        .or(args.goal.as_deref())
        .map(str::to_owned)
        .or_else(|| {
            args.source_plan
                .as_ref()
                .map(|source| source.display().to_string())
        })
        .unwrap_or_else(|| "Plan".into());
    let response = if args.spec.is_some() {
        "Record each answer in the spec with agengo spec --decision, show the user what it changed, then approve that version and draft the plan again with agengo plan --spec --approve-spec <code>."
    } else {
        "Answer the questions and draft the plan again with --context."
    };
    let (kind, detail) = if questions.is_empty() {
        (
            "approval",
            json!({"situation":format!("{} with scopes and acceptance checks{}.",count(array_or_empty(&plan["tasks"]).len(),"task"),
                match notable_assumptions(plan).len() {
                    0 => String::new(),
                    n => format!("; {} to confirm", count(n, "assumption")),
                }),
            "recommendation":"Approve if the plan matches the goal and scope.",
            "reason":"agengo run executes the plan's tasks and check commands.",
            "response":"Approve by passing the YAML or JSON plan to agengo run, or edit the plan first.",
            "commands":plan::Plan::from_value(plan.clone()).map(|plan| plan.command_lines()).unwrap_or_default()}),
        )
    } else {
        (
            "information",
            json!({"situation":format!("Needs clarification: {}",questions.iter().map(string_or_empty).collect::<Vec<_>>().join(" ")),
            "response":response}),
        )
    };
    let message = json!({"kind":kind,"run_id":"PLAN","title":title,"detail":detail.to_string()});
    // This draft has no persisted request code.
    show(&message)?;
    for task in array_or_empty(&plan["tasks"])
        .iter()
        .filter(|_| questions.is_empty())
    {
        println!(
            "- {} · {}",
            string_or_empty(&task["id"]),
            task["title"]
                .as_str()
                .unwrap_or_else(|| string_or_empty(&task["goal"]))
        );
    }
    for assumption in notable_assumptions(plan) {
        println!(
            "- Assumed [{}]: {} (if wrong: {})",
            string_or_empty(&assumption["impact"]),
            string_or_empty(&assumption["text"]),
            string_or_empty(&assumption["if_wrong"])
        );
    }
    Ok(())
}

fn print_plan(plan: Value, format: &Format) -> Result<()> {
    match format {
        Format::Yaml => {
            let mut document = plan;
            document["schema_version"] = json!(1);
            print!("{}", serde_yaml_ng::to_string(&document)?);
        }
        Format::Json => println!("{}", serde_json::to_string_pretty(&plan)?),
    }
    Ok(())
}

/// What to do with the questions in a draft from a spec: the answers are
/// decisions about the product, so they go into the spec, which stays the
/// single record of what the user decided.
fn spec_questions(questions: &[Value], spec: &std::path::Path, stories: Option<&str>) -> String {
    let spec = spec.display();
    let mut text = format!(
        "agengo: the planner needs {} before this plan can run:
",
        count(questions.len(), "answer")
    );
    for (index, question) in questions.iter().enumerate() {
        text += &format!(
            "  {}. {}
",
            index + 1,
            string_or_empty(question)
        );
    }
    let stories = stories.map_or(String::new(), |stories| format!(" --stories {stories}"));
    text += &format!(
        "Next: record each answer in the spec; agengo shows what it changed and an approval code:
           agengo spec {spec} --decision \"<question and answer in one sentence>\"
         Once the user has reviewed those changes, approve that version and draft the plan again,
         which revises this draft instead of starting over:
           agengo plan --spec {spec}{stories} --approve-spec <code>
         An answer that changes nothing the user gets can instead go to this command with --context \"<answer>\".
"
    );
    text
}

/// The planner's high and medium assumptions, high first: the guesses the
/// person approving the plan should confirm.
fn notable_assumptions(plan: &Value) -> Vec<&Value> {
    ["high", "medium"]
        .iter()
        .flat_map(|impact| {
            array_or_empty(&plan["assumptions"])
                .iter()
                .filter(move |item| item["impact"] == *impact)
        })
        .collect()
}

/// The planner returns acceptance criteria as `{id, text, refs}`. Without a
/// spec, refs mean nothing, so criteria with the default ID go back to plain
/// text; with one, empty refs are dropped and the coverage gate reports them.
fn settle_acceptance(draft: &mut Value, with_spec: bool) {
    let Some(tasks) = draft["tasks"].as_array_mut() else {
        return;
    };
    for task in tasks {
        let Some(criteria) = task["acceptance"].as_array_mut() else {
            continue;
        };
        for (index, criterion) in criteria.iter_mut().enumerate() {
            let Some(fields) = criterion.as_object_mut() else {
                continue;
            };
            let empty = fields
                .get("refs")
                .and_then(Value::as_array)
                .is_none_or(Vec::is_empty);
            if !with_spec || empty {
                fields.remove("refs");
            }
            // [] means no command shows the criterion; ["manual"] is a hand check.
            match fields.get("check").and_then(Value::as_array) {
                Some(check) if check.is_empty() => {
                    fields.remove("check");
                }
                Some(check) if check.len() == 1 && check[0] == "manual" => {
                    fields.insert("check".into(), json!("manual"));
                }
                _ => {}
            }
            if !with_spec
                && fields.len() == 2
                && fields.get("id").and_then(Value::as_str) == Some(&format!("AC-{}", index + 1))
            {
                *criterion = fields.get("text").cloned().unwrap_or(Value::Null);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplanned_note_names_the_stories_left_out() {
        let spec = json!({"stories":[{"id":"US-1"},{"id":"US-2"}]});
        let note = unplanned_note(&spec, &["US-1".to_owned()], ".agengo/spec.yaml");
        assert_eq!(
            note.as_deref(),
            Some("not in this plan: US-2. Plan them after this one is delivered with: agengo plan --spec .agengo/spec.yaml --stories US-2")
        );
        assert_eq!(
            unplanned_note(&spec, &["US-1".into(), "US-2".into()], "s"),
            None
        );
    }

    #[test]
    fn the_planners_check_becomes_a_command_manual_or_nothing() {
        let mut draft = json!({"tasks":[{"acceptance":[
            {"id":"AC-1","text":"A","refs":[],"check":[]},
            {"id":"AC-2","text":"B","refs":[],"check":["manual"]},
            {"id":"AC-3","text":"C","refs":[],"check":["cargo","test"]}
        ]}]});
        settle_acceptance(&mut draft, false);
        assert_eq!(
            draft["tasks"][0]["acceptance"],
            json!([
                "A",
                {"id":"AC-2","text":"B","check":"manual"},
                {"id":"AC-3","text":"C","check":["cargo","test"]}
            ])
        );
    }

    #[test]
    fn criteria_without_a_spec_become_plain_text() {
        let mut draft = json!({"tasks":[{"acceptance":[
            {"id":"AC-1","text":"File exists","refs":[]},
            {"id":"AC-2","text":"Builds","refs":["US-1"]},
            {"id":"X","text":"Kept as an object"}
        ]}]});
        settle_acceptance(&mut draft, false);
        assert_eq!(
            draft["tasks"][0]["acceptance"],
            json!(["File exists", "Builds", {"id":"X","text":"Kept as an object"}])
        );
    }

    #[test]
    fn criteria_with_a_spec_keep_only_non_empty_refs() {
        let mut draft = json!({"tasks":[{"acceptance":[
            {"id":"AC-1","text":"File exists","refs":[]},
            {"id":"AC-2","text":"Builds","refs":["US-1"]}
        ]}]});
        settle_acceptance(&mut draft, true);
        assert_eq!(
            draft["tasks"][0]["acceptance"],
            json!([
                {"id":"AC-1","text":"File exists"},
                {"id":"AC-2","text":"Builds","refs":["US-1"]}
            ])
        );
        // A draft with no tasks is left alone (it gains a null `tasks`, which
        // validation reports).
        let mut empty = json!({"goal":"g"});
        settle_acceptance(&mut empty, true);
        assert!(empty["tasks"].is_null());
    }

    #[test]
    fn only_high_and_medium_assumptions_are_notable_and_high_comes_first() {
        let plan = json!({"assumptions":[
            {"impact":"low","text":"a"},
            {"impact":"medium","text":"b"},
            {"impact":"high","text":"c"}
        ]});
        let texts: Vec<&str> = notable_assumptions(&plan)
            .iter()
            .map(|item| string_or_empty(&item["text"]))
            .collect();
        assert_eq!(texts, ["c", "b"]);
        assert!(notable_assumptions(&json!({})).is_empty());
    }

    #[test]
    fn spec_questions_number_the_questions_and_name_the_commands() {
        let questions = [json!("Which database?"), json!("Who may export?")];
        let text = spec_questions(
            &questions,
            std::path::Path::new("spec.yaml"),
            Some("US-1,US-2"),
        );
        assert!(text.contains("needs 2 answers"), "{text}");
        assert!(text.contains("  1. Which database?"), "{text}");
        assert!(text.contains("  2. Who may export?"), "{text}");
        assert!(text.contains("agengo spec spec.yaml --decision"), "{text}");
        assert!(
            text.contains("agengo plan --spec spec.yaml --stories US-1,US-2 --approve-spec <code>"),
            "{text}"
        );
        let plain = spec_questions(&questions[..1], std::path::Path::new("spec.yaml"), None);
        assert!(plain.contains("needs 1 answer "), "{plain}");
        assert!(!plain.contains("--stories"), "{plain}");
    }
}
