//! `.agengo/config.yaml`: the few choices a repository keeps for agengo.
//! Every key is optional and the file may be missing.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_yaml_ng::{Mapping, Value};
use std::{fs, path::Path};

pub const PATH: &str = ".agengo/config.yaml";

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The agent to use: `claude`, `codex`, `agy`, the path of a custom
    /// adapter, or `auto` to use the only one installed.
    #[serde(default)]
    pub agent: Option<String>,
}

pub fn load(root: &Path) -> Result<Config> {
    let path = root.join(PATH);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(error) => return Err(error).with_context(|| format!("cannot read {PATH}")),
    };
    // An empty file, or one holding only comments, is no configuration.
    if text.trim().is_empty() || serde_yaml_ng::from_str::<Value>(&text)?.is_null() {
        return Ok(Config::default());
    }
    serde_yaml_ng::from_str(&text).with_context(|| format!("invalid {PATH}"))
}

/// Set `agent` (or remove it with `None`), keeping any other key. Comments in
/// the file are not kept.
pub fn set_agent(root: &Path, agent: Option<&str>) -> Result<()> {
    let path = root.join(PATH);
    let mut document = match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => {
            serde_yaml_ng::from_str::<Value>(&text).with_context(|| format!("invalid {PATH}"))?
        }
        _ => Value::Null,
    };
    if document.is_null() {
        document = Value::Mapping(Mapping::new());
    }
    let Value::Mapping(map) = &mut document else {
        bail!("{PATH} is not a YAML mapping");
    };
    let key = Value::String("agent".into());
    match agent {
        Some(agent) => {
            map.insert(key, Value::String(agent.into()));
        }
        None => {
            map.remove(&key);
        }
    }
    fs::create_dir_all(path.parent().context("config path has a parent")?)?;
    fs::write(&path, serde_yaml_ng::to_string(&document)?)
        .with_context(|| format!("cannot write {PATH}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_empty_or_commented_file_is_no_configuration() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert_eq!(load(dir.path())?, Config::default());
        fs::create_dir_all(dir.path().join(".agengo"))?;
        for text in ["", "\n", "# nothing yet\n"] {
            fs::write(dir.path().join(PATH), text)?;
            assert_eq!(load(dir.path())?, Config::default(), "{text:?}");
        }
        Ok(())
    }

    #[test]
    fn the_agent_is_read_and_unknown_keys_are_refused() -> Result<()> {
        let dir = tempfile::tempdir()?;
        fs::create_dir_all(dir.path().join(".agengo"))?;
        fs::write(dir.path().join(PATH), "agent: codex\n")?;
        assert_eq!(load(dir.path())?.agent.as_deref(), Some("codex"));
        fs::write(dir.path().join(PATH), "agnet: codex\n")?;
        let error = format!("{:#}", load(dir.path()).unwrap_err());
        assert!(
            error.contains("invalid .agengo/config.yaml") && error.contains("agnet"),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn setting_the_agent_keeps_other_keys_and_can_clear_it() -> Result<()> {
        let dir = tempfile::tempdir()?;
        set_agent(dir.path(), Some("agy"))?;
        assert_eq!(load(dir.path())?.agent.as_deref(), Some("agy"));
        fs::write(dir.path().join(PATH), "agent: agy\nother: 1\n")?;
        set_agent(dir.path(), Some("codex"))?;
        let text = fs::read_to_string(dir.path().join(PATH))?;
        assert!(
            text.contains("agent: codex") && text.contains("other: 1"),
            "{text}"
        );
        let mut value: Value = serde_yaml_ng::from_str(&text)?;
        value.as_mapping_mut().unwrap().remove("other");
        fs::write(dir.path().join(PATH), serde_yaml_ng::to_string(&value)?)?;
        set_agent(dir.path(), None)?;
        assert_eq!(load(dir.path())?, Config::default());
        Ok(())
    }
}
