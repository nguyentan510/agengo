//! `.agengo/frame.yaml`: what the person lets the agent that drives agengo
//! decide on their behalf (invariant D5). The file may be missing, which means
//! nothing is delegated. agengo enforces the limits; the agent is not trusted
//! to keep to them.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{fs, path::Path};

pub const PATH: &str = ".agengo/frame.yaml";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The person answers every request (the default).
    #[default]
    Supervise,
    /// The agent may answer review decisions with `respond --by conductor`,
    /// within the limits below. Approvals, questions, actions and waivers stay
    /// with the person.
    Delegate,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// How many times the agent may replace a task's plan (choice B) before it
    /// has to ask the person.
    #[serde(default = "default_amends")]
    pub amends_per_task: i64,
}

fn default_amends() -> i64 {
    2
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            amends_per_task: default_amends(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    #[serde(default)]
    pub schema_version: Option<u32>,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub limits: Limits,
}

/// The frame of the repository at `root`; the default when there is no file.
pub fn load(root: &Path) -> Result<Frame> {
    let path = root.join(PATH);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Frame::default()),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    let frame: Frame = serde_yaml_ng::from_str(&text).with_context(|| format!("invalid {PATH}"))?;
    if frame.schema_version.is_some_and(|version| version != 1) {
        bail!("{PATH}: unsupported schema_version; expected 1");
    }
    if frame.limits.amends_per_task < 0 {
        bail!("{PATH}: limits.amends_per_task must not be negative");
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(text: &str) -> Result<Frame> {
        let directory = tempfile::tempdir()?;
        fs::create_dir_all(directory.path().join(".agengo"))?;
        fs::write(directory.path().join(PATH), text)?;
        load(directory.path())
    }

    #[test]
    fn a_missing_file_delegates_nothing() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let frame = load(directory.path())?;
        assert_eq!(frame.mode, Mode::Supervise);
        assert_eq!(frame.limits.amends_per_task, 2);
        Ok(())
    }

    #[test]
    fn the_file_sets_the_mode_and_the_limits() -> Result<()> {
        let frame = frame("schema_version: 1\nmode: delegate\nlimits:\n  amends_per_task: 1\n")?;
        assert_eq!(frame.mode, Mode::Delegate);
        assert_eq!(frame.limits.amends_per_task, 1);
        Ok(())
    }

    #[test]
    fn a_mistake_in_the_file_is_an_error_not_a_default() {
        for text in [
            "mode: max\n",
            "mod: delegate\n",
            "schema_version: 2\n",
            "limits:\n  amends_per_task: -1\n",
        ] {
            assert!(frame(text).is_err(), "{text}");
        }
    }
}
