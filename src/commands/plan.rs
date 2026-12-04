//! `agengo plan`: turn a goal, a spec or a plan file into a validated plan.

use crate::*;

/// Exit code 2 means a `--spec` draft holds questions for the user.
pub(crate) fn plan(args: Plan, cwd: &std::path::Path) -> Result<i32> {
    let plan = if let Some(file) = args.file {
        if args.context.is_some() {
            bail!("--context is only available with --goal, --from or --spec");
        }
        contract::load_plan(&file)?.to_value()
    } else {
        let repo = Repo::open(cwd)?;
        let profile = contract::profile(args.roles.as_deref())?;
        let agent = adapter::select(args.agent.as_deref(), &repo.root)?;
        adapter::check_sandbox(agent.as_deref(), &repo.root)?;
        let mut request = json!({"schema_version":1,"role":"plan","context":args.context,
            "principles":spec::principles_or_note(&repo.root)?});
        let mut spec_ref = None;
        let mut memory = None;
        if let Some(path) = &args.spec {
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
            let drafts = spec::Drafts::new(&repo, &stored, &stories);
            if let Some(previous) = drafts.previous(&spec)? {
                eprintln!("agengo: revising the previous draft with the decisions recorded since");
                request["previous_draft"] = previous;
            }
            memory = Some((drafts, spec["rounds"].clone()));
            spec_ref = Some(json!({"path":stored,
                "digest":spec["approved"]["digest"],"stories":stories}));
        } else if let Some(source) = &args.source_plan {
            let existing = json!(adapter::existing_source(source)?);
            request["existing_plan"] = json!(text(&existing, "existing plan")?);
        } else {
            let goal = json!(args.goal);
            request["goal"] = json!(text(&goal, "goal")?);
        }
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
        let draft = invocation.reply?;
        contract::validate_version(&draft)?;
        if let Some(questions) = draft.get("questions") {
            if !questions.is_array() {
                bail!("questions must be a list");
            }
            for question in array_or_empty(questions) {
                text(question, "questions")?;
            }
        }
        let mut draft = draft;
        settle_acceptance(&mut draft, spec_ref.is_some());
        if let Some(reference) = spec_ref {
            draft["spec"] = reference;
        }
        // A draft that still asks is kept, so the next draft revises it
        // instead of starting over; a complete one ends the exchange.
        let complete = array_or_empty(&draft["questions"]).is_empty();
        let draft = if complete {
            contract::validate_plan(draft)?
        } else {
            draft
        };
        if let Some((drafts, round)) = memory {
            let kept = if complete {
                drafts.forget()
            } else {
                drafts.remember(&draft, &round)
            };
            if let Err(error) = kept {
                eprintln!("agengo: warning: cannot keep the draft for the next one: {error:#}");
            }
        }
        draft
    };
    if array_or_empty(&plan["questions"]).is_empty() && plan.get("spec").is_some() {
        let typed = plan::Plan::from_value(plan.clone())?;
        let repo = Repo::open(cwd)?;
        if let Some((_, warnings)) = spec::coverage(&typed, &repo.root)? {
            for warning in warnings {
                eprintln!("agengo: warning: {warning}");
            }
        }
    }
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
                    match notable_assumptions(&plan).len() {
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
        let message =
            json!({"kind":kind,"run_id":"PLAN","title":title,"detail":detail.to_string()});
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
        for assumption in notable_assumptions(&plan) {
            println!(
                "- Assumed [{}]: {} (if wrong: {})",
                string_or_empty(&assumption["impact"]),
                string_or_empty(&assumption["text"]),
                string_or_empty(&assumption["if_wrong"])
            );
        }
    } else {
        match args.format {
            Format::Yaml => {
                let mut document = plan;
                document["schema_version"] = json!(1);
                print!("{}", serde_yaml_ng::to_string(&document)?);
            }
            Format::Json => println!("{}", serde_json::to_string_pretty(&plan)?),
        }
    }
    if let Some(guidance) = guidance {
        eprint!("{guidance}");
        return Ok(2);
    }
    Ok(0)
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
            if !with_spec
                && fields.len() == 2
                && fields.get("id").and_then(Value::as_str) == Some(&format!("AC-{}", index + 1))
            {
                *criterion = fields.get("text").cloned().unwrap_or(Value::Null);
            }
        }
    }
}
