//! `.agengo/config.yaml`: the few choices a repository keeps for agengo.
//! Every key is optional and the file may be missing.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_yaml_ng::{Mapping, Value};
use std::{collections::BTreeMap, fs, path::Path};

pub const PATH: &str = ".agengo/config.yaml";

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The agent to use: `claude`, `codex`, `agy`, the path of a custom
    /// adapter, or `auto` to use the only one installed.
    #[serde(default)]
    pub agent: Option<String>,
    /// For the roles that plan, specify, review and verify.
    #[serde(default)]
    pub think: Tier,
    /// For the role that builds.
    #[serde(default)]
    pub build: Tier,
}

/// What a tier asks of the agent. All of it is optional: what is not set is
/// left to the agent's own default.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tier {
    /// A model name, passed to the agent as it is written; agengo does not
    /// check it.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<Effort>,
    /// Model names for particular agents (`claude`, `codex`, `agy`), for when
    /// the platform changes and the names do not carry over. They win over
    /// `model`.
    #[serde(default)]
    pub models: BTreeMap<String, String>,
}

/// How hard the model should think, on one scale for every agent; each
/// agent's driver turns it into that agent's own setting.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Max,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }
}

/// The tier a role belongs to and what that tier asks of the agent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pick {
    pub tier: &'static str,
    pub model: Option<String>,
    pub effort: Option<Effort>,
}

impl Config {
    /// Roles that plan, specify, review or verify think; the Builder builds.
    pub fn tier_of(role: &str) -> &'static str {
        if role == "build" {
            "build"
        } else {
            "think"
        }
    }

    /// What to ask of `agent` (`claude`, `codex`, `agy` or a custom
    /// adapter's path) for `role`.
    pub fn pick(&self, role: &str, agent: &str) -> Pick {
        let tier = Self::tier_of(role);
        let settings = if tier == "build" {
            &self.build
        } else {
            &self.think
        };
        Pick {
            tier,
            model: settings
                .models
                .get(agent)
                .or(settings.model.as_ref())
                .cloned(),
            effort: settings.effort,
        }
    }

    /// One line saying what each configured tier asks for, `None` when
    /// nothing is configured.
    pub fn describe(&self, agent: &str) -> Option<String> {
        let parts: Vec<String> = [("think", "plan"), ("build", "build")]
            .iter()
            .filter_map(|(label, role)| {
                let pick = self.pick(role, agent);
                let detail = match (pick.model, pick.effort) {
                    (None, None) => return None,
                    (Some(model), None) => model,
                    (None, Some(effort)) => format!("effort {}", effort.as_str()),
                    (Some(model), Some(effort)) => format!("{model}, effort {}", effort.as_str()),
                };
                Some(format!("{label}: {detail}"))
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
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
    fn tiers_pick_model_and_effort_per_agent() -> Result<()> {
        let config: Config = serde_yaml_ng::from_str(
            "think: {model: big, effort: high, models: {codex: gpt-big}}\nbuild: {effort: low}\n",
        )?;
        let think = config.pick("review", "claude");
        assert_eq!(
            (think.tier, think.model.as_deref(), think.effort),
            ("think", Some("big"), Some(Effort::High))
        );
        assert_eq!(
            config.pick("plan", "codex").model.as_deref(),
            Some("gpt-big")
        );
        for role in ["plan", "specify", "review", "verify"] {
            assert_eq!(Config::tier_of(role), "think", "{role}");
        }
        let build = config.pick("build", "claude");
        assert_eq!(
            (build.tier, build.model, build.effort),
            ("build", None, Some(Effort::Low))
        );
        assert_eq!(
            config.describe("codex").as_deref(),
            Some("think: gpt-big, effort high · build: effort low")
        );
        assert_eq!(Config::default().describe("claude"), None);
        assert_eq!(
            Config::default().pick("build", "claude"),
            Pick {
                tier: "build",
                ..Pick::default()
            }
        );
        // An unknown effort or key is refused, naming it.
        for text in ["think: {effort: extreme}\n", "build: {modle: x}\n"] {
            assert!(serde_yaml_ng::from_str::<Config>(text).is_err(), "{text}");
        }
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
