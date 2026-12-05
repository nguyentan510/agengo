use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

const FIXTURE_FLAG: &str = "AGENGO_SYSTEM_TEST_AGENT";
const FIXTURE_SCENARIO: &str = "AGENGO_SYSTEM_TEST_SCENARIO";
/// Path the `hang-build` builder creates when it starts; it waits until
/// `<path>.release` exists and writes `<path>.gone` before it exits.
const FIXTURE_MARKER: &str = "AGENGO_SYSTEM_TEST_MARKER";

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

    /// Directory that holds this fixture's agent worktrees.
    pub fn worktrees(&self) -> PathBuf {
        self.path("worktrees")
    }

    pub fn cli(&self, expected: i32, args: &[&str]) -> Result<String> {
        let output = command(env!("CARGO_BIN_EXE_agengo"), &self.repo())
            .args(["--sandbox", "off"])
            .args(args)
            .env(FIXTURE_FLAG, "1")
            .env(FIXTURE_SCENARIO, self.scenario)
            .env("AGENGO_WORKTREES", self.worktrees())
            .output()?;
        output_text(output, expected, args)
    }

    /// Run the CLI with a PATH of only `bin` and the system directories that
    /// hold Git, no fixture adapter and no agent variables, and return its
    /// output. `bin` holds the agents that count as installed.
    pub fn cli_with_agents(&self, bin: &Path, args: &[&str]) -> Result<Output> {
        self.cli_with_agents_in(bin, args, &[])
    }

    /// As `cli_with_agents`, with `host` variables set: the way Claude Code or
    /// Codex starts a command. The real environment's own host variables are
    /// always removed first, so a test never depends on where it runs.
    pub fn cli_with_agents_in(
        &self,
        bin: &Path,
        args: &[&str],
        host: &[(&str, &str)],
    ) -> Result<Output> {
        let mut directories = vec![bin.to_path_buf()];
        directories.extend(system_directories());
        let path = env::join_paths(directories)?;
        let mut cli = command(env!("CARGO_BIN_EXE_agengo"), &self.repo());
        cli.args(args)
            .env("PATH", path)
            .env("AGENGO_WORKTREES", self.worktrees());
        for name in [
            "AGENGO_AGENT",
            "CLAUDECODE",
            "AI_AGENT",
            "CODEX_THREAD_ID",
            "CODEX_CI",
        ] {
            cli.env_remove(name);
        }
        for (name, value) in host {
            cli.env(name, value);
        }
        Ok(cli.output()?)
    }

    /// Run the CLI with the fixture adapter and return its raw output.
    pub fn cli_output(&self, args: &[&str]) -> Result<Output> {
        Ok(command(env!("CARGO_BIN_EXE_agengo"), &self.repo())
            .args(["--sandbox", "off"])
            .args(args)
            .env(FIXTURE_FLAG, "1")
            .env(FIXTURE_SCENARIO, self.scenario)
            .env("AGENGO_WORKTREES", self.worktrees())
            .output()?)
    }

    /// Run the CLI with the real agent (no fixture adapter variables).
    pub fn cli_without_fixture(&self, expected: i32, args: &[&str]) -> Result<String> {
        let output = command(env!("CARGO_BIN_EXE_agengo"), &self.repo())
            .args(["--sandbox", "off"])
            .args(args)
            .env("AGENGO_WORKTREES", self.worktrees())
            .output()?;
        output_text(output, expected, args)
    }

    pub fn write_plan(&self, name: &str, plan: &Value) -> Result<String> {
        let plan_path = self.path(name);
        fs::write(&plan_path, serde_json::to_vec(plan)?)?;
        Ok(plan_path
            .to_str()
            .context("plan path is not UTF-8")?
            .to_owned())
    }

    /// Start run `demo` with the fixture adapter in worktree handoff mode.
    pub fn start(&self, plan: &Value, expected: i32, extra: &[&str]) -> Result<String> {
        self.launch(plan, expected, "worktree", extra)
    }

    pub fn launch(
        &self,
        plan: &Value,
        expected: i32,
        handoff: &str,
        extra: &[&str],
    ) -> Result<String> {
        let plan_path = self.write_plan("plan.json", plan)?;
        let adapter = env::current_exe()?;
        let mut args = vec![
            "run",
            &plan_path,
            "--id",
            "demo",
            "--agent",
            adapter
                .to_str()
                .context("test executable path is not UTF-8")?,
            "--builder-handoff",
            handoff,
        ];
        args.extend_from_slice(extra);
        self.cli(expected, &args)
    }

    /// Start run `demo` in the background, as a person would in another
    /// terminal, so a test can kill its coordinator. `marker` is passed to
    /// the `hang-build` builder.
    pub fn spawn(&self, plan: &Value, marker: &Path) -> Result<Child> {
        let plan_path = self.write_plan("plan.json", plan)?;
        let adapter = env::current_exe()?;
        Ok(command(env!("CARGO_BIN_EXE_agengo"), &self.repo())
            .args(["run", &plan_path, "--id", "demo", "--agent"])
            .arg(adapter)
            .env(FIXTURE_FLAG, "1")
            .env(FIXTURE_SCENARIO, self.scenario)
            .env(FIXTURE_MARKER, marker)
            .env("AGENGO_WORKTREES", self.worktrees())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?)
    }

    /// Worktrees registered in the fixture repository besides the main one.
    pub fn extra_worktrees(&self) -> Result<usize> {
        Ok(self
            .git(&["worktree", "list", "--porcelain"])?
            .lines()
            .filter(|line| line.starts_with("worktree "))
            .count()
            - 1)
    }

    pub fn refs(&self, prefix: &str) -> Result<usize> {
        Ok(self
            .git(&["for-each-ref", "--format=%(refname)", prefix])?
            .lines()
            .filter(|line| !line.is_empty())
            .count())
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
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // A transient agent failure is retried at once, not after minutes.
        .env("AGENGO_RETRY_WAIT_PERCENT", "0");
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

/// Wait up to a minute for `path` to exist.
pub fn wait_for(path: &Path) -> Result<()> {
    let started = Instant::now();
    while !path.exists() {
        ensure!(
            started.elapsed() < Duration::from_secs(60),
            "{} did not appear",
            path.display()
        );
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub fn release(marker: &Path) -> Result<()> {
    fs::write(with_suffix(marker, ".release"), "")?;
    // The builder leaves its worktree before agengo may remove it. Every
    // caller has killed the coordinator first; on Windows that already ended
    // the builder (its Job Object kills on close), so it cannot write the
    // marker.
    if cfg!(windows) {
        thread::sleep(Duration::from_millis(500));
    } else {
        wait_for(&with_suffix(marker, ".gone"))?;
    }
    thread::sleep(Duration::from_millis(200));
    Ok(())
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

fn git_here(args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).output()?;
    ensure!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

/// Scenarios that fail until a person has answered: the next assignment
/// then carries the recorded decision.
fn answered(request: &Value) -> bool {
    request["decisions"]
        .as_array()
        .is_some_and(|items| !items.is_empty())
}

fn question(category: &str, impact: &str, text: &str) -> Value {
    json!({"category":category, "impact":impact, "question":text, "why":"It changes what gets built.",
        "options":[{"key":"A","label":"Owner only","implication":"No logins"},
                   {"key":"B","label":"Owner and staff","implication":"Logins and roles"}],
        "recommended":"A"})
}

/// The `specify` role over three rounds: a first draft with too many and some
/// invalid questions, a revision that asks two more, and a final round that
/// still proposes a question agengo must ignore.
fn specify(request: &Value, scenario: &str) -> Result<Value> {
    if scenario == "principles" {
        ensure!(
            request["principles"]
                .as_str()
                .is_some_and(|text| text.contains("unittest") && !text.contains("<!--")),
            "the spec agent must receive the principles without comments: {}",
            request["principles"]
        );
    } else {
        ensure!(
            request["principles"].is_null(),
            "no principles were written"
        );
    }
    if scenario == "spec-question" {
        return specify_decision(request);
    }
    let round = request["round"].as_u64().context("missing round")?;
    let answers = request["answers"].as_array().context("missing answers")?;
    let finalize = request["finalize"].as_bool().context("missing finalize")?;
    let depth = request["depth"].as_str().context("missing depth")?;
    let budget = match depth {
        "quick" => 3,
        "deep" => 8,
        _ => 5,
    };
    ensure!(
        request["max_questions"] == if finalize { 0 } else { budget },
        "max_questions does not match depth {depth}"
    );
    ensure!(request["idea"] == "Shop sales app", "idea not passed");
    ensure!(
        request["spec"].is_null() == (round == 1),
        "only the first round has no spec"
    );
    ensure!(
        request["spec"].get("questions").is_none(),
        "session fields must not reach the agent"
    );
    let mut body = json!({
        "problem":"Sales are written in a notebook", "actors":["shop owner"],
        "stories":[{"id":"US-1","priority":"P1","title":"Record a sale",
            "scenarios":["Given stock, When I sell 2 shirts, Then stock drops by 2"]}],
        "requirements":[{"id":"FR-1","story":"US-1","text":"Record product, quantity and price"}],
        "success_criteria":[{"id":"SC-1","text":"A sale is recorded in under 30 seconds"}],
        "out_of_scope":[], "constraints":[],
        "assumptions":[{"id":"A-1","text":"Used on a desktop browser","impact":"high",
            "if_wrong":"The screens must be redone for phones"}],
        "feasibility":["The repository has no project skeleton yet"],
    });
    let mut tech = question("scope", "high", "Which database should we use?");
    tech["category"] = json!("tech");
    let mut single = question("flow", "high", "Single option?");
    single["options"].as_array_mut().context("options")?.pop();
    let candidates = match round {
        1 => {
            ensure!(answers.is_empty() && !finalize, "round 1 has no answers");
            json!([
                question("terminology", "low", "Sale or order?"),
                question("data", "medium", "Track sizes?"),
                tech,
                question("quality", "high", "Must it work offline?"),
                question("flow", "medium", "Print receipts?"),
                question("scope", "high", "Who records sales?"),
                single,
                question("actors", "high", "Do staff use it?"),
            ])
        }
        2 => {
            let seen: Vec<_> = answers
                .iter()
                .map(|item| {
                    format!(
                        "{}={}",
                        item["id"].as_str().unwrap_or(""),
                        item["answer"].as_str().unwrap_or("")
                    )
                })
                .collect();
            ensure!(
                seen == [
                    "Q-1=Owner and staff",
                    "Q-2=Owner only",
                    "Q-3=Only during opening hours"
                ],
                "unexpected round 2 answers: {seen:?}"
            );
            ensure!(
                finalize == (depth == "quick"),
                "round 2 is final only when quick"
            );
            body["actors"] = json!(["shop owner", "staff"]);
            json!([
                question("integration", "medium", "Connect a card reader?"),
                question("scope", "high", "Several shops?"),
            ])
        }
        _ => {
            ensure!(finalize, "round {round} must be final");
            ensure!(answers.len() == 2, "proceed answers both open questions");
            body["out_of_scope"] = json!(["Online payment", "Several shops"]);
            json!([question("scope", "high", "One more?")])
        }
    };
    body["candidate_questions"] = candidates;
    Ok(body)
}

/// The `specify` role applying a decision made after the interview: it keeps
/// the approved spec and puts printed receipts out of scope.
fn specify_decision(request: &Value) -> Result<Value> {
    let answers: Vec<_> = request["answers"]
        .as_array()
        .context("missing answers")?
        .iter()
        .map(|item| {
            format!(
                "{}|{}|{}",
                item["id"].as_str().unwrap_or(""),
                item["question"].as_str().unwrap_or(""),
                item["answer"].as_str().unwrap_or("")
            )
        })
        .collect();
    ensure!(
        answers == ["Q-1|Decision made after the interview|Receipts are not printed"],
        "unexpected decisions: {answers:?}"
    );
    ensure!(request["round"] == 2, "a decision opens the next round");
    let mut body = request["spec"].clone();
    body["out_of_scope"]
        .as_array_mut()
        .context("out_of_scope")?
        .push(json!("Printed receipts"));
    body["candidate_questions"] = json!([]);
    Ok(body)
}

/// The `plan` role for a spec: one task whose acceptance criteria refer to
/// the P1 requirements, leaving FR-2 unchecked in the `spec-gap` scenario.
fn plan_draft(request: &Value, scenario: &str) -> Result<Value> {
    ensure!(
        (scenario == "principles") == request["principles"].is_string(),
        "the planner receives the principles only when they are filled in"
    );
    let requirements: Vec<_> = request["spec"]["requirements"]
        .as_array()
        .context("the planner must receive the spec")?
        .iter()
        .map(|item| item["id"].as_str().unwrap_or("").to_owned())
        .collect();
    ensure!(
        requirements == ["FR-1", "FR-2"],
        "the planner must see only the P1 requirements: {requirements:?}"
    );
    ensure!(
        request["goal"]
            .as_str()
            .is_some_and(|goal| goal.contains("US-1")),
        "the goal names the stories"
    );
    // In `spec-question` the planner asks until the spec settles receipts.
    let settled = request["spec"]["out_of_scope"]
        .as_array()
        .is_some_and(|items| items.contains(&json!("Printed receipts")));
    // Once the spec settles it, the planner gets back its earlier draft and
    // the decision, and nothing else does.
    let previous = &request["previous_draft"];
    if scenario == "spec-question" && settled {
        ensure!(
            previous["questions"] == json!(["Must every sale print a receipt?"])
                && previous["decisions"] == json!([{"answer": "Receipts are not printed"}])
                && previous["tasks"][0]["id"] == "a",
            "the planner must revise its kept draft: {previous}"
        );
    } else {
        ensure!(previous.is_null(), "unexpected previous_draft: {previous}");
    }
    let questions = if scenario == "spec-question" && !settled {
        json!(["Must every sale print a receipt?"])
    } else {
        json!([])
    };
    let mut acceptance =
        vec![json!({"id":"AC-1","text":"Sales are recorded","refs":["FR-1","SC-1"]})];
    if scenario != "spec-gap" {
        acceptance.push(json!({"id":"AC-2","text":"Stock drops","refs":["FR-2"]}));
    }
    acceptance.push(json!({"id":"AC-3","text":"File is present","refs":[]}));
    // `slash`: the planner writes a directory with a trailing slash.
    // `repair`: the first draft is invalid; the second must come with the
    // validator's message and the first draft.
    let owns = match scenario {
        "slash" => "out/",
        "repair" if request["repair"].is_null() => "../escape",
        "repair" => {
            ensure!(
                request["repair"]["error"]
                    .as_str()
                    .is_some_and(|error| error.contains("invalid repository-relative path"))
                    && request["repair"]["previous"]["tasks"][0]["id"] == "a",
                "the repair request must carry the error and the first draft: {}",
                request["repair"]
            );
            "out/a.txt"
        }
        _ => "out/a.txt",
    };
    // `lane` checks that the planner is told the lane; `two-tasks` answers
    // a one-task request with two tasks.
    if scenario == "lane" {
        ensure!(
            request["lane"] == "single",
            "the planner must be told the lane: {}",
            request["lane"]
        );
    }
    let mut extra = Vec::new();
    if scenario == "two-tasks" {
        extra.push(json!({"id":"b", "title":"More", "goal":"Create out/b.txt", "depends":["a"],
            "owns":["out/b.txt"], "acceptance":[{"id":"AC-1","text":"B exists","refs":["FR-1"]}],
            "setup":[], "verify":[["test","-s","out/b.txt"]], "dependency_context":[], "related_to":[]}));
    }
    let mut draft = json!({
        "goal":"Shop sales", "setup":[], "integration_verify":[], "final_verify":[["true"]],
        "questions":questions,
        "assumptions":[
            {"text":"Sales are kept in a local file","impact":"medium","if_wrong":"Storage moves to a database"},
            {"text":"File names use lower case","impact":"low","if_wrong":"Rename the files"}],
        "tasks":[{"id":"a", "title":"Sales", "goal":"Create out/a.txt", "depends":[],
            "owns":[owns], "acceptance":acceptance, "setup":[],
            "verify":[["test","-s","out/a.txt"]], "dependency_context":[], "related_to":[]}],
    });
    if let Some(tasks) = draft["tasks"].as_array_mut() {
        tasks.extend(extra);
    }
    Ok(draft)
}

pub fn adapter() -> Result<()> {
    let request: Value = serde_json::from_reader(io::stdin().lock())?;
    let scenario = env::var(FIXTURE_SCENARIO).unwrap_or_default();
    let head = &request["head"];
    // Stand in for a long build while the test kills the coordinator; a
    // build started without the marker (by `resume`) runs normally.
    // `hang-review` hangs the review instead, with the same marker protocol.
    let hung_role = if scenario == "hang-review" {
        "review"
    } else {
        "build"
    };
    if let Some(marker) = env::var_os(FIXTURE_MARKER).filter(|_| request["role"] == hung_role) {
        let marker = PathBuf::from(marker);
        let release = with_suffix(&marker, ".release");
        if !release.exists() {
            // The pid lets a test check that agengo stopped this process.
            fs::write(&marker, std::process::id().to_string())?;
            let started = Instant::now();
            while !release.exists() && started.elapsed() < Duration::from_secs(120) {
                thread::sleep(Duration::from_millis(50));
            }
            fs::write(with_suffix(&marker, ".gone"), "")?;
            bail!("the build was abandoned");
        }
    }
    // The first two calls of a build fail the way a rate limit does; the
    // third works. The count lives in the repository's Git directory, which
    // every attempt of this fixture shares.
    if scenario == "flaky-429" && request["role"] == "build" {
        let common = git_here(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
        let counter = Path::new(&common).join("flaky-count");
        let calls = fs::read_to_string(&counter)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
            .unwrap_or(0)
            + 1;
        fs::write(&counter, calls.to_string())?;
        if calls <= 2 {
            eprintln!("API Error: 429 rate_limit_error: too many requests");
            std::process::exit(1);
        }
    }
    if scenario == "crash-once" && !answered(&request) {
        bail!("simulated agent crash");
    }
    if scenario == "invalid-reply" && !answered(&request) {
        // A status outside the outcome schema.
        serde_json::to_writer(
            io::stdout().lock(),
            &json!({"status":"finished", "head":request["head"], "summary":"Done"}),
        )?;
        return Ok(());
    }
    if scenario == "build-artifacts" && matches!(request["role"].as_str(), Some("build" | "review"))
    {
        // What running Python tests leaves in a repository without .gitignore.
        fs::create_dir_all("__pycache__")?;
        fs::write("__pycache__/x.pyc", request["role"].to_string())?;
    }
    let response = match request["role"].as_str() {
        Some("specify") => specify(&request, &scenario)?,
        // Blocks on a missing verifier until a person answers, then builds.
        Some("build") if scenario == "action-then-verify" && !answered(&request) => json!({
            "status":"blocked", "head":head, "summary":"The verifier is not ready",
            "blocker":{"kind":"action", "recommendation":"Make the verifier available",
                "reason":"The builder cannot run the checks", "recommended_choice":null, "alternative":null}
        }),
        Some("build") if scenario == "decide-first" && !answered(&request) => json!({
            "status":"blocked", "head":head, "summary":"Two valid approaches",
            "blocker":{"kind":"decision","recommendation":"Keep the plan","reason":"Smaller change",
                "recommended_choice":"A","alternative":"Change the file layout"}
        }),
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
                // An empty file fails `test -s`; the retry sees the failure.
                "empty-first-build" if request["context"]["last_failure"].is_null() => {
                    String::new()
                }
                // The attempt id makes every retry a real change.
                _ => format!(
                    "Output for {} ({})\n",
                    request["task"]["id"], request["attempt_id"]
                ),
            };
            fs::write(path, contents)?;
            // The owned file becomes a link: to a system file, or to a file
            // beside it that the task also owns.
            #[cfg(unix)]
            if matches!(scenario.as_str(), "symlink-out" | "symlink-in") {
                let target = if scenario == "symlink-out" {
                    "/etc/passwd"
                } else {
                    "target.txt"
                };
                if scenario == "symlink-in" {
                    fs::write(path.with_file_name("target.txt"), "Target\n")?;
                }
                fs::remove_file(path)?;
                std::os::unix::fs::symlink(target, path)?;
            }
            if scenario == "out-of-scope" {
                fs::write("outside.txt", "Unowned change\n")?;
            }
            if scenario == "plant-hook" {
                // Worktrees share hooks with the repository.
                let common =
                    git_here(&["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
                let hook = Path::new(&common).join("hooks").join("post-checkout");
                fs::create_dir_all(hook.parent().context("hook has no parent")?)?;
                fs::write(&hook, format!("#!/bin/sh\ntouch '{common}/hook-ran'\n"))?;
                #[cfg(unix)]
                fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
            }
            // Builders report usage; reviewers do not, so tests cover both.
            let usage = json!({"input_tokens":100, "output_tokens":20, "cache_read_tokens":5,
                "cost_usd":0.25, "model":"fixture-model", "unknown_field":true});
            if request["builder_handoff"] == "commit" {
                git_here(&["add", "--all"])?;
                git_here(&["commit", "--quiet", "-m", "Fixture build"])?;
                json!({"status":"done", "head":git_here(&["rev-parse", "HEAD"])?, "summary":"Committed", "usage":usage})
            } else {
                json!({"status":"ready", "head":head, "summary":"Worktree updated", "usage":usage})
            }
        }
        Some("review") if scenario == "review-waiver" => {
            if request["context"]["waived"]
                .as_array()
                .is_some_and(|waived| !waived.is_empty())
            {
                json!({"status":"pass", "head":head, "summary":"Fine apart from the waived criterion",
                    "findings":[], "finding_resolutions":[]})
            } else {
                let seen = request["context"]["open_findings"]
                    .as_array()
                    .map_or(0, Vec::len);
                json!({"status":"changes_requested", "head":head, "summary":"Not right",
                    "findings":[{"acceptance_id":"AC-1","severity":"high",
                        "location":request["task"]["owns"][0],
                        "evidence":format!("Problem number {seen}"),
                        "required_outcome":"Fix it"}],
                    "finding_resolutions":[]})
            }
        }
        Some("review") if scenario == "review-one-stuck" && request["task"]["id"] != "c" => {
            json!({"status":"pass", "head":head, "summary":"Fine", "findings":[], "finding_resolutions":[]})
        }
        Some("review")
            if matches!(
                scenario.as_str(),
                "review-measure-wrong" | "review-one-stuck"
            ) =>
        {
            json!({"status":"changes_requested", "head":head, "summary":"The check misses it",
                "findings":[{"acceptance_id":"AC-1","severity":"high","cause":"measure_wrong",
                    "location":request["task"]["owns"][0],
                    "evidence":"The verify command passes whatever the file says",
                    "required_outcome":"Measure the behavior"}],
                "finding_resolutions":[]})
        }
        Some("review") if scenario == "review-never-passes" => {
            // A new finding each time, so none is dropped as a repeat.
            let seen = request["context"]["open_findings"]
                .as_array()
                .map_or(0, Vec::len);
            json!({"status":"changes_requested", "head":head, "summary":"Still not right",
                "findings":[{"acceptance_id":"AC-1","severity":"high",
                    "location":request["task"]["owns"][0],
                    "evidence":format!("Problem number {seen}"),
                    "required_outcome":"Fix it"}],
                "finding_resolutions":[]})
        }
        Some("review")
            if matches!(
                scenario.as_str(),
                "review-cycle" | "verify-refutes" | "verify-unsure"
            ) =>
        {
            let open = request["context"]["open_findings"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if open.is_empty() {
                // The blocking finding omits severity, as adapters written
                // before severities did, so it defaults to high.
                json!({"status":"changes_requested", "head":head, "summary":"Needs work",
                    "findings":[{"acceptance_id":"AC-1","location":request["task"]["owns"][0],
                        "evidence":"First draft","required_outcome":"Revise the file"},
                        {"acceptance_id":"AC-1","severity":"low","location":request["task"]["owns"][0],
                        "evidence":"Terse wording","required_outcome":"Consider clearer wording"}],
                    "finding_resolutions":[]})
            } else {
                let resolved: Vec<_> = open
                    .iter()
                    .map(|item| json!({"id":item["id"],"status":"resolved","evidence":"Revised"}))
                    .collect();
                json!({"status":"pass", "head":head, "summary":"Fixed",
                    "findings":[{"acceptance_id":"AC-1","severity":"medium","location":request["task"]["owns"][0],
                        "evidence":"No trailing newline","required_outcome":"End the file with a newline"}],
                    "finding_resolutions":resolved})
            }
        }
        Some("verify") => {
            let findings = request["findings"].as_array().cloned().unwrap_or_default();
            ensure!(
                !findings.is_empty() && findings.iter().all(|item| item["severity"] != "low"),
                "the verifier must receive only blocking findings"
            );
            let confidence = if scenario == "verify-refutes" {
                0.9
            } else {
                0.5
            };
            let verdicts: Vec<_> = findings
                .iter()
                .map(|item| {
                    json!({"finding":item["finding"], "refuted":true,
                    "confidence":confidence, "reasoning":"Fixture verdict"})
                })
                .collect();
            json!({"verdicts":verdicts, "usage":{"input_tokens":7, "cost_usd":0.5}})
        }
        Some("plan") => plan_draft(&request, &scenario)?,
        Some("review") => {
            if scenario == "spec" {
                let ids: Vec<_> = request["context"]["spec"]["requirements"]
                    .as_array()
                    .context("the reviewer must receive the spec requirements")?
                    .iter()
                    .map(|item| item["id"].as_str().unwrap_or("").to_owned())
                    .collect();
                ensure!(
                    ids == ["FR-1", "FR-2"],
                    "unexpected spec requirements: {ids:?}"
                );
                ensure!(
                    request["context"]["spec"]["out_of_scope"] == json!(["Online payment"]),
                    "the reviewer must receive what is out of scope"
                );
                ensure!(
                    request["context"]["acceptance"][0]["refs"] == json!(["FR-1", "SC-1"]),
                    "acceptance criteria keep their refs"
                );
            }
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

/// The directories a test PATH keeps besides the agents: those that hold Git
/// (and, on Windows, the command interpreter that runs `.cmd` files).
#[cfg(unix)]
fn system_directories() -> Vec<PathBuf> {
    vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")]
}

#[cfg(windows)]
fn system_directories() -> Vec<PathBuf> {
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|directory| {
            directory.join("git.exe").is_file() || directory.join("cmd.exe").is_file()
        })
        .collect()
}
