//! How one kind of agent is started and how its output is read.
//!
//! `adapter::invoke_measured` does what every agent needs: it hides API keys
//! when asked, runs the process with a timeout, reads usage before looking
//! for errors, and turns login problems into an action request. A `Driver`
//! supplies only what differs between agents: the command and the text sent
//! to it, and where in its output the usage, an error it reports and the
//! reply are.

mod claude;
mod custom;

#[cfg(all(test, unix))]
pub use claude::guard_settings;
pub use claude::Claude;

use anyhow::Result;
use serde_json::Value;
use std::process::Command;

/// A command ready to run, with the text to send on its standard input.
pub struct Prepared {
    pub command: Command,
    pub stdin: String,
}

pub trait Driver {
    /// Name used when the agent fails: `<name> exited with code N`.
    fn name(&self) -> String;

    /// The command for one request and what to write to its stdin.
    fn prepare(&self, request: &Value, profile: &Value) -> Result<Prepared>;

    /// Usage reported in the output. May take the usage out of `output` so
    /// it is not mistaken for part of the reply.
    fn usage(&self, output: &mut Value) -> Option<Value>;

    /// An error the agent reports in its output while still exiting normally.
    fn reported_error(&self, output: &Value) -> Option<String>;

    /// The reply to the request, taken from the agent's output.
    fn reply(&self, output: Value) -> Value;
}

/// The driver for `--agent`: Claude Code when `None`, otherwise a custom
/// adapter that follows the JSON protocol.
pub fn for_agent(agent: Option<&str>) -> Box<dyn Driver> {
    match agent {
        None => Box::new(Claude { program: None }),
        Some(executable) => Box::new(custom::Custom {
            executable: executable.to_owned(),
        }),
    }
}
