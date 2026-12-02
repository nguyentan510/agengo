//! Claude Code in print mode, with the permissions each role needs.

use super::{Driver, Prepared};
use crate::contract::string_or_empty;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{env, ffi::OsStr, process::Command};

pub struct Claude {
    /// The program to run; `None` finds `claude` on PATH. Tests give a script.
    pub program: Option<std::ffi::OsString>,
}

/// The program that runs Claude Code. On Windows `claude` is usually
/// `claude.cmd` (npm) or `claude.exe`, which `Command` does not find by name.
fn program() -> std::ffi::OsString {
    env::current_dir()
        .ok()
        .and_then(|cwd| crate::process::resolve(OsStr::new("claude"), &cwd))
        .map_or_else(|| "claude".into(), |path| path.into_os_string())
}

impl Driver for Claude {
    fn name(&self) -> String {
        "claude".into()
    }

    fn prepare(&self, request: &Value, profile: &Value) -> Result<Prepared> {
        let role = string_or_empty(&request["role"]);
        let config = &profile["roles"][role];
        // Print mode has nobody to approve prompts, so any tool that would ask
        // is refused. Pre-approve what each role's instructions require:
        // the builder edits files and runs tests, the reviewer runs checks.
        let (tools, mode, allowed) = match role {
            "plan" | "specify" => ("Read,Grep,Glob", "default", None),
            "build" => (
                "Read,Grep,Glob,Edit,Write,Bash",
                "acceptEdits",
                Some("Bash"),
            ),
            "review" | "verify" => ("Read,Grep,Glob,Bash", "default", Some("Bash")),
            _ => bail!("unknown role: {role}"),
        };
        // One line: Windows refuses line breaks in arguments to a batch file
        // such as claude.cmd.
        let schema = serde_json::from_str::<Value>(string_or_empty(&config["schema"]))
            .context("role schema is not valid JSON")?
            .to_string();
        let mut command = Command::new(self.program.clone().unwrap_or_else(program));
        command.args([
            "-p",
            "--output-format",
            "json",
            "--json-schema",
            &schema,
            "--tools",
            tools,
            "--permission-mode",
            mode,
            "--strict-mcp-config",
        ]);
        if let Some(allowed) = allowed {
            command.args(["--allowedTools", allowed]);
        }
        let mut prompt = string_or_empty(&config["instructions"]).to_owned();
        if role == "build" {
            prompt.push('\n');
            prompt.push_str(string_or_empty(
                &config["handoff_prompts"][request["builder_handoff"].as_str().unwrap_or("commit")],
            ));
        }
        if request["review_scope"] == "integrated" {
            prompt.push('\n');
            prompt.push_str(string_or_empty(&config["integrated_prompt"]));
        }
        Ok(Prepared {
            command,
            stdin: format!("{prompt}\n\n{request}"),
        })
    }

    fn usage(&self, output: &mut Value) -> Option<Value> {
        crate::usage::from_claude(output)
    }

    fn reported_error(&self, output: &Value) -> Option<String> {
        (output["is_error"] == true).then(|| {
            output["result"]
                .as_str()
                .unwrap_or("Claude Code reported an error")
                .to_owned()
        })
    }

    fn reply(&self, mut output: Value) -> Value {
        output["structured_output"].take()
    }
}
