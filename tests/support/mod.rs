use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const FIXTURE_FLAG: &str = "AGENGO_SYSTEM_TEST_AGENT";
const FIXTURE_SCENARIO: &str = "AGENGO_SYSTEM_TEST_SCENARIO";

pub struct RepoFixture {
    directory: TempDir,
    scenario: &'static str,
}

impl RepoFixture {
    pub fn new(scenario: &'static str) -> Result<Self> {
        let fixture = Self {
            directory: tempfile::tempdir()?,
            scenario,
        };
        fs::create_dir(fixture.repo())?;
        fixture.git(&["init", "-b", "main"])?;
        fixture.git(&["config", "user.name", "Agengo system tests"])?;
        fixture.git(&["config", "user.email", "system-test@example.invalid"])?;
        fixture.git(&["commit", "--allow-empty", "-m", "Base"])?;
        Ok(fixture)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    fn repo(&self) -> PathBuf {
        self.path("repo")
    }

    pub fn git(&self, args: &[&str]) -> Result<String> {
        let output = command("git", &self.repo()).args(args).output()?;
        Ok(output_text(output, 0, args)?.trim_end_matches('\n').into())
    }

    pub fn cli(&self, expected: i32, args: &[&str]) -> Result<String> {
        let output = command(env!("CARGO_BIN_EXE_agengo"), &self.repo())
            .args(args)
            .env(FIXTURE_FLAG, "1")
            .env(FIXTURE_SCENARIO, self.scenario)
            .output()?;
        output_text(output, expected, args)
    }

    pub fn start(&self, plan: &Value, expected: i32, extra: &[&str]) -> Result<String> {
        let plan_path = self.path("plan.json");
        fs::write(&plan_path, serde_json::to_vec(plan)?)?;
        let adapter = env::current_exe()?;
        let mut args = vec![
            "run",
            plan_path.to_str().context("plan path is not UTF-8")?,
            "--id",
            "demo",
            "--agent",
            adapter
                .to_str()
                .context("test executable path is not UTF-8")?,
            "--builder-handoff",
            "worktree",
        ];
        args.extend_from_slice(extra);
        self.cli(expected, &args)
    }

    pub fn status(&self) -> Result<Value> {
        Ok(serde_json::from_str(
            &self.cli(0, &["status", "demo", "--json"])?,
        )?)
    }
}

fn command(program: &str, cwd: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

fn output_text(output: Output, expected: i32, args: &[&str]) -> Result<String> {
    let stdout = String::from_utf8(output.stdout)?;
    ensure!(
        output.status.code() == Some(expected),
        "{args:?} returned {}, expected {expected}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    if expected == 1 {
        return Ok(format!(
            "{stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(stdout)
}

pub fn plan(tasks: Vec<Value>) -> Value {
    json!({"schema_version":1, "goal":"System test", "tasks":tasks, "final_verify":[["true"]]})
}

pub fn task(id: &str, path: &str, depends: &[&str]) -> Value {
    json!({
        "id":id, "goal":format!("Create {path}"), "owns":[path], "depends":depends,
        "acceptance":["File is present"], "verify":[["test","-s",path]]
    })
}

pub fn is_adapter() -> bool {
    env::var(FIXTURE_FLAG).is_ok_and(|value| value == "1")
}

pub fn adapter() -> Result<()> {
    let request: Value = serde_json::from_reader(io::stdin().lock())?;
    let scenario = env::var(FIXTURE_SCENARIO).unwrap_or_default();
    let head = &request["head"];
    let response = match request["role"].as_str() {
        Some("build") => {
            let path = Path::new(
                request["task"]["owns"][0]
                    .as_str()
                    .context("missing task path")?,
            );
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let contents = match scenario.as_str() {
                "python-duplicates" => format!(
                    "def {}(value):\n    return value.strip().lower()\n",
                    if request["task"]["id"] == "a" {
                        "normalize"
                    } else {
                        "sanitize"
                    }
                ),
                _ => format!("Output for {}\n", request["task"]["id"]),
            };
            fs::write(path, contents)?;
            if scenario == "out-of-scope" {
                fs::write("outside.txt", "Unowned change\n")?;
            }
            json!({"status":"ready", "head":head, "summary":"Worktree updated"})
        }
        Some("review") => {
            let reviewed = if scenario == "wrong-review-sha" {
                &request["base"]
            } else {
                head
            };
            json!({"status":"pass", "head":reviewed, "summary":"Reviewed"})
        }
        _ => bail!(
            "unexpected role in system-test adapter: {}",
            request["role"]
        ),
    };
    serde_json::to_writer(io::stdout().lock(), &response)?;
    Ok(())
}
