//! Reading, writing and fingerprinting the spec file.

use super::{validate::validate, DEFAULT_DEPTH};
use anyhow::{Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};

/// Key order in the written YAML, so the file reads top-down for a person.
const KEY_ORDER: [&str; 40] = [
    "schema_version",
    "idea",
    "problem",
    "actors",
    "stories",
    "requirements",
    "success_criteria",
    "done_when",
    "success",
    "out_of_scope",
    "constraints",
    "assumptions",
    "feasibility",
    "questions",
    "clarifications",
    "depth",
    "rounds",
    "questions_issued",
    "approved",
    "round",
    "id",
    "priority",
    "story",
    "category",
    "impact",
    "key",
    "label",
    "title",
    "question",
    "text",
    "why",
    "answer",
    "source",
    "implication",
    "if_wrong",
    "options",
    "recommended",
    "scenarios",
    "digest",
    "at",
];

pub fn load(path: &Path) -> Result<Value> {
    let source =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut spec: Value = serde_yaml_ng::from_str(&source)
        .with_context(|| format!("{} is not valid YAML or JSON", path.display()))?;
    // Specs written before `depth` existed used the standard limits.
    if let Some(fields) = spec.as_object_mut() {
        fields
            .entry("depth")
            .or_insert_with(|| json!(DEFAULT_DEPTH));
    }
    validate(&spec).with_context(|| format!("invalid spec {}", path.display()))?;
    Ok(spec)
}

pub(super) fn save(path: &Path, spec: &Value) -> Result<()> {
    let yaml = serde_yaml_ng::to_string(&ordered(spec)?)?;
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // The default path is inside `.agengo/`, which may not exist yet.
    fs::create_dir_all(directory)
        .with_context(|| format!("cannot create {}", directory.display()))?;
    // Write next to the target and rename, so an interrupted write never
    // leaves a truncated spec behind.
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(yaml.as_bytes())?;
    // A temporary file is private; give the spec the usual file mode.
    #[cfg(unix)]
    file.as_file()
        .set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o644))?;
    file.persist(path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(())
}

fn ordered(value: &Value) -> Result<serde_yaml_ng::Value> {
    Ok(match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by_key(|key| {
                (
                    KEY_ORDER
                        .iter()
                        .position(|known| known == key)
                        .unwrap_or(KEY_ORDER.len()),
                    (*key).clone(),
                )
            });
            let mut mapping = serde_yaml_ng::Mapping::new();
            for key in keys {
                mapping.insert(
                    serde_yaml_ng::Value::String(key.clone()),
                    ordered(&map[key])?,
                );
            }
            serde_yaml_ng::Value::Mapping(mapping)
        }
        Value::Array(items) => {
            serde_yaml_ng::Value::Sequence(items.iter().map(ordered).collect::<Result<_>>()?)
        }
        other => serde_yaml_ng::to_value(other)?,
    })
}

/// `sha256:` of the spec without its `approved` field, as JSON with sorted
/// keys, so reformatting the YAML does not change it but any edit does.
pub fn digest(spec: &Value) -> String {
    let mut unapproved = spec.clone();
    if let Some(fields) = unapproved.as_object_mut() {
        fields.remove("approved");
    }
    let mut canonical = String::new();
    write_canonical(&unapproved, &mut canonical);
    let hash = Sha256::digest(canonical.as_bytes());
    format!(
        "sha256:{}",
        hash.iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}
