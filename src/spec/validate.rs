use super::*;

pub(super) fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    value[key]
        .as_array()
        .with_context(|| format!("{key} must be a list"))
}

pub(super) fn counter(spec: &Value, key: &str) -> Result<u64> {
    spec[key]
        .as_u64()
        .with_context(|| format!("{key} must be a non-negative integer"))
}

/// An ID such as `FR-3`: the prefix, a dash and 1 to 4 digits.
pub(super) fn numbered(value: &Value, prefix: &str, label: &str) -> Result<(String, u64)> {
    let id = text(value, label)?;
    let number = id
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_prefix('-'))
        .filter(|digits| {
            (1..=4).contains(&digits.len()) && digits.bytes().all(|c| c.is_ascii_digit())
        })
        .with_context(|| format!("{label} {id:?} must look like {prefix}-1"))?;
    Ok((id.to_owned(), number.parse()?))
}

pub(super) fn unique(
    seen: &mut BTreeSet<String>,
    value: &Value,
    prefix: &str,
    label: &str,
) -> Result<String> {
    let (id, _) = numbered(value, prefix, label)?;
    if !seen.insert(id.clone()) {
        bail!("duplicate {label} {id}");
    }
    Ok(id)
}

pub fn validate(spec: &Value) -> Result<()> {
    let required: Vec<&str> = BODY.iter().chain(SESSION.iter()).copied().collect();
    let mut allowed = required.clone();
    // `done_when` is optional: specs approved before it existed stay valid.
    allowed.push("done_when");
    contract::fields(spec, "spec", &allowed)?;
    if let Some(key) = required.iter().find(|key| spec.get(**key).is_none()) {
        bail!("spec is missing {key}");
    }
    if spec["schema_version"].as_u64() != Some(1) {
        bail!("unsupported spec schema_version; expected 1");
    }
    text(&spec["idea"], "idea")?;
    validate_body(spec)?;
    counter(spec, "rounds")?;
    let issued = counter(spec, "questions_issued")?;
    let questions = list(spec, "questions")?;
    let depth = string_or_empty(&spec["depth"]);
    if !DEPTHS.iter().any(|(name, ..)| *name == depth) {
        bail!("depth must be quick, standard or deep");
    }
    let (max_questions, _) = limits(spec);
    if questions.len() > max_questions {
        bail!("a {depth} spec holds at most {max_questions} open questions");
    }
    let mut ids = BTreeSet::new();
    for question in questions {
        let (id, number) = numbered(&question["id"], "Q", "question id")?;
        if let Some(problem) = question_problem(question, true) {
            bail!("question {id}: {problem}");
        }
        if !ids.insert(id.clone()) || number > issued {
            bail!("question id {id} is repeated or was never issued");
        }
    }
    for item in list(spec, "clarifications")? {
        contract::fields(
            item,
            "clarification",
            &["round", "id", "question", "answer", "source"],
        )?;
        if item["round"].as_u64().unwrap_or(0) < 1 {
            bail!("clarification round must be a positive integer");
        }
        numbered(&item["id"], "Q", "clarification id")?;
        text(&item["question"], "clarification question")?;
        text(&item["answer"], "clarification answer")?;
        if !SOURCES.contains(&string_or_empty(&item["source"])) {
            bail!("clarification source must be one of {}", SOURCES.join(", "));
        }
    }
    let approved = &spec["approved"];
    if !approved.is_null() {
        contract::fields(approved, "approved", &["digest", "at"])?;
        if !text(&approved["digest"], "approved digest")?.starts_with("sha256:") {
            bail!("approved digest must start with sha256:");
        }
        text(&approved["at"], "approved at")?;
    }
    Ok(())
}

pub(super) fn validate_body(spec: &Value) -> Result<()> {
    if !spec["problem"].is_string() {
        bail!("problem must be a string");
    }
    for key in ["actors", "out_of_scope", "constraints", "feasibility"] {
        for item in list(spec, key)? {
            text(item, key)?;
        }
    }
    let mut stories = BTreeSet::new();
    for story in list(spec, "stories")? {
        contract::fields(story, "story", &["id", "priority", "title", "scenarios"])?;
        let id = unique(&mut stories, &story["id"], "US", "story id")?;
        if !PRIORITIES.contains(&string_or_empty(&story["priority"])) {
            bail!("story {id}: priority must be P1, P2 or P3");
        }
        text(&story["title"], "story title")?;
        for scenario in list(story, "scenarios")? {
            text(scenario, "story scenario")?;
        }
    }
    let mut requirements = BTreeSet::new();
    for item in list(spec, "requirements")? {
        contract::fields(item, "requirement", &["id", "story", "text"])?;
        let id = unique(&mut requirements, &item["id"], "FR", "requirement id")?;
        if !stories.contains(string_or_empty(&item["story"])) {
            bail!("requirement {id} refers to unknown story {}", item["story"]);
        }
        text(&item["text"], "requirement text")?;
    }
    let mut criteria = BTreeSet::new();
    for item in list(spec, "success_criteria")? {
        contract::fields(item, "success criterion", &["id", "text"])?;
        unique(&mut criteria, &item["id"], "SC", "success criterion id")?;
        text(&item["text"], "success criterion text")?;
    }
    if let Some(done_when) = spec.get("done_when") {
        let mut intents = BTreeSet::new();
        for item in done_when.as_array().context("done_when must be a list")? {
            contract::fields(item, "done_when item", &["id", "text", "success"])?;
            let id = unique(&mut intents, &item["id"], "IN", "done_when id")?;
            text(&item["text"], "done_when text")?;
            let success = list(item, "success")?;
            if success.is_empty() {
                bail!("{id} must point to at least one success criterion");
            }
            for reference in success {
                let reference = string_or_empty(reference);
                if !criteria.contains(reference) {
                    bail!("{id} refers to unknown success criterion {reference:?}");
                }
            }
        }
    }
    let mut assumptions = BTreeSet::new();
    for item in list(spec, "assumptions")? {
        contract::fields(item, "assumption", &["id", "text", "impact", "if_wrong"])?;
        let id = unique(&mut assumptions, &item["id"], "A", "assumption id")?;
        if !IMPACTS.contains(&string_or_empty(&item["impact"])) {
            bail!("assumption {id}: impact must be high, medium or low");
        }
        text(&item["text"], "assumption text")?;
        text(&item["if_wrong"], "assumption if_wrong")?;
    }
    Ok(())
}

/// Why a question breaks the question rules, or `None` when it is usable.
/// `stored` questions carry the ID agengo gave them.
pub(super) fn question_problem(question: &Value, stored: bool) -> Option<String> {
    let mut allowed = vec![
        "category",
        "impact",
        "question",
        "why",
        "options",
        "recommended",
    ];
    if stored {
        allowed.push("id");
    }
    if let Err(error) = contract::fields(question, "question", &allowed) {
        return Some(error.to_string());
    }
    let category = string_or_empty(&question["category"]);
    if !CATEGORIES.contains(&category) {
        return Some(format!(
            "category {category:?} is not one of {}",
            CATEGORIES.join(", ")
        ));
    }
    if !IMPACTS.contains(&string_or_empty(&question["impact"])) {
        return Some("impact must be high, medium or low".into());
    }
    for key in ["question", "why"] {
        if text(&question[key], key).is_err() {
            return Some(format!("{key} is empty"));
        }
    }
    let options = array_or_empty(&question["options"]);
    if !(2..=MAX_OPTIONS).contains(&options.len()) {
        return Some(format!(
            "needs 2 to {MAX_OPTIONS} options, has {}",
            options.len()
        ));
    }
    let mut keys = BTreeSet::new();
    for option in options {
        if let Err(error) = contract::fields(option, "option", &["key", "label", "implication"]) {
            return Some(error.to_string());
        }
        for key in ["key", "label", "implication"] {
            if text(&option[key], key).is_err() {
                return Some(format!("an option has an empty {key}"));
            }
        }
        let key = string_or_empty(&option["key"]).to_ascii_uppercase();
        // "yes" accepts the recommendation, so it cannot also be a key.
        if key == "YES" || !keys.insert(key) {
            return Some("option keys must be distinct and not \"yes\"".into());
        }
    }
    if !keys.contains(&string_or_empty(&question["recommended"]).to_ascii_uppercase()) {
        return Some("recommended is not one of the option keys".into());
    }
    None
}
