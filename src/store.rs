use crate::adapter::Auth;
use crate::contract::{string_or_empty, STATE_SQL};
use crate::plan::Plan;
use anyhow::{bail, Context, Result};
use rusqlite::{params, types::ValueRef, Connection, ToSql};
use serde_json::{json, Map, Value};
use std::{
    fs::{self, File, OpenOptions},
    path::Path,
    time::Duration,
};

/// Extra attempts, 100 ms apart, before a held run lock is an error.
const LOCK_RETRIES: u32 = 10;

pub fn lock(data: &Path, id: &str) -> Result<File> {
    let directory = data.join("locks");
    fs::create_dir_all(&directory)?;
    // Windows locks need read or write access; append-only access is refused.
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(directory.join(id))?;
    // Retry briefly: `status --watch` probes the lock for an instant, and a
    // command started in that instant should not fail because of it.
    for _ in 0..LOCK_RETRIES {
        if fs2::FileExt::try_lock_exclusive(&file).is_ok() {
            return Ok(file);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    fs2::FileExt::try_lock_exclusive(&file)
        .with_context(|| format!("run {id} already has an active coordinator"))?;
    Ok(file)
}

/// Whether an agengo process holds run `id`'s lock right now. It tries the
/// lock once, without the retries of [`lock`], and releases it at once, so it
/// never waits and never blocks a coordinator for longer than that instant.
/// A run that never took the lock has no lock file and is not driven; the
/// probe does not create one.
pub fn is_driven(data: &Path, id: &str) -> Result<bool> {
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .open(data.join("locks").join(id))
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).context("cannot read the run lock"),
    };
    match fs2::FileExt::try_lock_exclusive(&file) {
        Ok(()) => {
            fs2::FileExt::unlock(&file)?;
            Ok(false)
        }
        Err(error) if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() => {
            Ok(true)
        }
        Err(error) => Err(error).context("cannot probe the run lock"),
    }
}

pub struct Store(pub Connection);

/// Typed view of the per-run settings stored in the `runs` table.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub timeout: u64,
    pub jobs: usize,
    pub review_limit: i64,
    pub gate_limit: i64,
    pub revision: i64,
    /// Custom adapter executable; `None` means Claude Code.
    pub agent: Option<String>,
    /// Whether agents use their subscription login or API keys.
    pub auth: Auth,
    /// The repository's `.agengo/config.yaml`, read when the engine starts;
    /// not stored with the run, so a resumed run follows the current file.
    pub config: crate::config::Config,
}

impl Settings {
    pub fn from_row(run: &Value) -> Result<Self> {
        let number = |key: &str| {
            run[key]
                .as_i64()
                .filter(|value| *value > 0)
                .with_context(|| format!("run setting {key} is missing or not positive"))
        };
        Ok(Self {
            timeout: number("timeout")?.unsigned_abs(),
            jobs: usize::try_from(number("jobs")?)?,
            review_limit: number("review_limit")?,
            gate_limit: number("gate_limit")?,
            revision: number("revision")?,
            agent: run["agent"].as_str().map(str::to_owned),
            auth: Auth::from_stored(run["auth"].as_str())?,
            config: crate::config::Config::default(),
        })
    }
}

pub fn parse(value: &Value) -> Result<Value> {
    value
        .as_str()
        .map_or(Ok(Value::Null), |body| Ok(serde_json::from_str(body)?))
}

impl Store {
    pub fn open(data: &Path) -> Result<Self> {
        fs::create_dir_all(data)?;
        let db = Connection::open(data.join("state.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(10))?;
        let version: u32 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > 1 {
            bail!("unsupported agengo state schema {version}; expected at most 1");
        }
        db.execute_batch(STATE_SQL)?;
        Ok(Self(db))
    }

    pub fn atomic<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        self.0.execute_batch("BEGIN IMMEDIATE")?;
        let result = operation().and_then(|value| {
            self.0.execute_batch("COMMIT")?;
            Ok(value)
        });
        if result.is_err() {
            let _ = self.0.execute_batch("ROLLBACK");
        }
        result
    }

    pub fn rows(&self, sql: &str, args: &[&dyn ToSql]) -> Result<Vec<Value>> {
        let mut stmt = self.0.prepare(sql)?;
        let columns: Vec<_> = stmt.column_names().map(str::to_owned).collect();
        let mut rows = stmt.query(args)?;
        let mut results = Vec::new();
        while let Some(row) = rows.next()? {
            let mut result = Map::new();
            for (index, name) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(value) => json!(value),
                    ValueRef::Real(value) => json!(value),
                    ValueRef::Text(value) => json!(std::str::from_utf8(value)?),
                    ValueRef::Blob(_) => bail!("unexpected binary column {name}"),
                };
                result.insert(name.clone(), value);
            }
            results.push(Value::Object(result));
        }
        Ok(results)
    }

    pub fn one(&self, sql: &str, args: &[&dyn ToSql]) -> Result<Option<Value>> {
        Ok(self.rows(sql, args)?.into_iter().next())
    }

    pub fn run(&self, id: &str) -> Result<Value> {
        self.one(
            "SELECT runs.*, run_auth.mode AS auth FROM runs \
             LEFT JOIN run_auth ON run_auth.run_id = runs.id WHERE runs.id = ?",
            &[&id],
        )?
        .with_context(|| format!("unknown run: {id}"))
    }

    pub fn plan(&self, run: &Value) -> Result<Plan> {
        let row = self
            .one(
                "SELECT body FROM plans WHERE run_id = ? AND revision = ?",
                &[&string_or_empty(&run["id"]), &run["revision"].as_i64()],
            )?
            .context("missing stored plan")?;
        Plan::from_value(parse(&row["body"])?)
    }

    pub fn handoff_mode(&self, id: &str) -> Result<String> {
        Ok(self
            .one("SELECT mode FROM run_handoff WHERE run_id = ?", &[&id])?
            .map_or_else(
                || "commit".into(),
                |row| string_or_empty(&row["mode"]).into(),
            ))
    }

    pub fn notice(
        &self,
        run: &str,
        task: Option<&str>,
        kind: &str,
        title: &str,
        detail: Value,
        checkpoint: Option<Value>,
    ) -> Result<Value> {
        self.0.execute(
            "INSERT INTO notices (run_id,task_id,kind,title,detail,state) VALUES (?,?,?,?,?,?)",
            params![
                run,
                task,
                kind,
                title,
                detail.to_string(),
                if checkpoint.is_some() { "open" } else { "info" }
            ],
        )?;
        let id = self.0.last_insert_rowid();
        if let Some(checkpoint) = checkpoint {
            self.0.execute(
                "INSERT INTO request_context VALUES (?,?,?,NULL)",
                params![
                    id,
                    self.run(run)?["revision"].as_i64(),
                    checkpoint.to_string()
                ],
            )?;
        }
        self.one(&format!("{NOTICES} AND n.id = ?"), &[&run, &id])?
            .context("missing notice")
    }

    pub fn pending(&self, run: &str, task: Option<&str>) -> Result<Option<Value>> {
        self.one(&format!("{NOTICES} AND n.task_id IS ? AND n.state IN ('open','received') ORDER BY n.id DESC LIMIT 1"),
            &[&run, &task])
    }

    pub fn transition(
        &self,
        request: &Value,
        state: &str,
        reply: Option<&Value>,
        outcome: Option<&str>,
    ) -> Result<()> {
        let id = request["id"].as_i64();
        self.0.execute(
            "UPDATE notices SET state = ?, reply = COALESCE(?,reply) WHERE id = ?",
            params![state, reply.map(Value::to_string), id],
        )?;
        self.0.execute(
            "UPDATE request_context SET outcome = ? WHERE notice_id = ?",
            params![outcome, id],
        )?;
        Ok(())
    }

    pub fn decision(
        &self,
        run: &str,
        task: Option<&str>,
        note: &str,
        source: Option<i64>,
        revision: i64,
    ) -> Result<()> {
        self.0.execute(
            "INSERT INTO decisions (run_id,task_id,note) VALUES (?,?,?)",
            params![run, task, note],
        )?;
        self.0.execute(
            "INSERT INTO decision_sources VALUES (?,?,?)",
            params![self.0.last_insert_rowid(), source, revision],
        )?;
        Ok(())
    }

    pub fn findings(&self, run: &str, task: Option<&str>) -> Result<Vec<Value>> {
        let mut rows = self.rows("SELECT * FROM review_findings WHERE run_id = ? AND (? IS NULL OR task_id = ?) ORDER BY task_id,id",
            &[&run,&task,&task])?;
        for row in &mut rows {
            let detail = parse(&row["detail"])?;
            let resolution = parse(&row["resolution"])?;
            let object = row.as_object_mut().unwrap();
            object.remove("detail");
            if let Value::Object(detail) = detail {
                object.extend(detail);
            }
            object.insert("resolution".into(), resolution);
        }
        Ok(rows)
    }

    /// Store normalized usage for an attempt. A `None` usage records nothing.
    pub fn record_usage(&self, attempt: &str, usage: Option<&Value>) -> Result<()> {
        let Some(usage) = usage else {
            return Ok(());
        };
        // agengo does not choose the model, so it says which one the agent
        // reports, once per model and run.
        if let Some(model) = usage["model"].as_str() {
            let seen = self.one(
                "SELECT 1 FROM attempt_usage u JOIN attempts a ON a.id=u.attempt_id
                 WHERE u.model=? AND a.run_id=(SELECT run_id FROM attempts WHERE id=?)",
                &[&model, &attempt],
            )?;
            if seen.is_none() {
                eprintln!("agengo: the agent reports model {model}");
            }
        }
        self.0.execute(
            "INSERT OR REPLACE INTO attempt_usage
             (attempt_id,input_tokens,output_tokens,cache_read_tokens,cache_write_tokens,cost_usd,model)
             VALUES (?,?,?,?,?,?,?)",
            params![
                attempt,
                usage["input_tokens"].as_i64(),
                usage["output_tokens"].as_i64(),
                usage["cache_read_tokens"].as_i64(),
                usage["cache_write_tokens"].as_i64(),
                usage["cost_usd"].as_f64(),
                usage["model"].as_str()
            ],
        )?;
        for item in usage["models"].as_array().into_iter().flatten() {
            let Some(model) = item["model"].as_str() else {
                continue;
            };
            self.0.execute(
                "INSERT OR REPLACE INTO attempt_model_usage
                 (attempt_id,model,input_tokens,output_tokens,cache_read_tokens,cache_write_tokens,cost_usd)
                 VALUES (?,?,?,?,?,?,?)",
                params![
                    attempt,
                    model,
                    item["input_tokens"].as_i64(),
                    item["output_tokens"].as_i64(),
                    item["cache_read_tokens"].as_i64(),
                    item["cache_write_tokens"].as_i64(),
                    item["cost_usd"].as_f64()
                ],
            )?;
        }
        if let Some(turns) = usage["turns"].as_i64() {
            self.0.execute(
                "INSERT INTO attempt_stats (attempt_id,turns) VALUES (?,?)
                 ON CONFLICT(attempt_id) DO UPDATE SET turns=excluded.turns",
                params![attempt, turns],
            )?;
        }
        Ok(())
    }

    pub fn record_duration(&self, attempt: &str, elapsed: Duration) -> Result<()> {
        let millis = i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX);
        self.0.execute(
            "INSERT OR IGNORE INTO attempt_timings (attempt_id,duration_ms) VALUES (?,?)",
            params![attempt, millis],
        )?;
        // When the attempt ended, so `metrics` can tell how much of the run's
        // wall time the agents overlapped.
        let ended = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok());
        if let Some(ended) = ended {
            self.0.execute(
                "INSERT INTO attempt_stats (attempt_id,ended_ms) VALUES (?,?)
                 ON CONFLICT(attempt_id) DO UPDATE SET ended_ms=excluded.ended_ms",
                params![attempt, ended],
            )?;
        }
        Ok(())
    }
}

pub const NOTICES: &str = "SELECT n.*,c.revision,c.checkpoint,c.outcome FROM notices n LEFT JOIN request_context c ON c.notice_id=n.id WHERE n.run_id=?";
pub const HANDOFFS: &str = "SELECT h.*,a.task_id,a.request,a.result FROM build_handoffs h JOIN attempts a ON a.id=h.attempt_id WHERE a.run_id=?";

pub fn request_kind(row: &Value) -> bool {
    matches!(
        string_or_empty(&row["kind"]),
        "approval" | "decision" | "action" | "information"
    )
}

pub fn code(row: &Value) -> Option<String> {
    row["id"]
        .as_i64()
        .filter(|_| request_kind(row))
        .map(|id| format!("Y-{id:02}"))
}

/// The exact command that answers an open request.
/// Whether a decision request offers a waiver (choice C): its detail lists the
/// criteria that may be accepted as not met. Works on a row whose detail is
/// still text or already parsed.
pub fn waivable(row: &Value) -> bool {
    let detail = match &row["detail"] {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    };
    detail["criteria"]
        .as_array()
        .is_some_and(|criteria| !criteria.is_empty())
}

pub fn respond_hint(row: &Value) -> Option<String> {
    let code = code(row)?;
    let run = string_or_empty(&row["run_id"]);
    Some(match string_or_empty(&row["kind"]) {
        "approval" => format!("agengo respond {run} {code} --choice approve (or reject)"),
        "decision" => {
            let mut hint = format!(
                "agengo respond {run} {code} --choice A --note \"<guidance>\" | --choice B --note \"<reason>\" --plan <new-plan>"
            );
            if waivable(row) {
                hint.push_str(" | --choice C --note \"<why the criteria may stay unmet>\"");
            }
            hint
        }
        "action" => format!("agengo respond {run} {code} --note \"<what you did>\""),
        _ => format!("agengo respond {run} {code} --note \"<answer>\""),
    })
}

pub fn notice_json(mut row: Value) -> Result<Value> {
    row["code"] = json!(code(&row));
    row["respond_command"] = json!(respond_hint(&row).filter(|_| row["state"] == "open"));
    row["legacy_code"] = match string_or_empty(&row["kind"]) {
        "action" => json!(format!("A-{:02}", row["id"].as_i64().unwrap_or(0))),
        "decision" => json!(format!("D-{:02}", row["id"].as_i64().unwrap_or(0))),
        _ => Value::Null,
    };
    for field in ["detail", "reply", "checkpoint"] {
        row[field] = parse(&row[field])?;
    }
    Ok(row)
}

pub fn show(row: &Value) -> Result<()> {
    let kind = match string_or_empty(&row["kind"]) {
        "progress" => "PROGRESS",
        "approval" => "APPROVAL",
        "decision" => "DECISION",
        "information" => "QUESTION",
        "action" => "ACTION",
        "control" => "CONTROL",
        "delivery" => "DELIVERED",
        "incident" => "INCIDENT",
        _ => "EVENT",
    };
    let subject = row["task_id"]
        .as_str()
        .unwrap_or(string_or_empty(&row["run_id"]));
    let code = code(row).map_or(String::new(), |code| format!(" · {code}"));
    println!(
        "[{kind}] {subject} · {}{code}",
        line(string_or_empty(&row["title"]))
    );
    let detail = parse(&row["detail"])?;
    if row["state"] == "received" {
        let next = if row["kind"] == "action" {
            "the condition to be re-checked"
        } else {
            "it to be applied to the next attempt"
        };
        println!("- Situation — Response received. Waiting for {next}.");
        return Ok(());
    }
    for (key, label) in [
        ("situation", "Situation"),
        ("recommendation", "Recommendation"),
        ("reason", "Reason"),
    ] {
        if let Some(value) = detail[key].as_str() {
            println!("- {label} — {}", line(value));
        }
    }
    let commands = crate::contract::array_or_empty(&detail["commands"]);
    if !commands.is_empty() {
        println!(
            "- Commands — {} run on this machine with your permissions; with `--sandbox auto` on Linux with bubblewrap (WSL2 included) they run confined (read-only file system apart from the worktree and package caches, no network except `setup`), anywhere else they are not sandboxed; a leading ! marks one to read twice:",
            commands.len()
        );
        for command in commands {
            println!("    {}", string_or_empty(command));
        }
    }
    for option in crate::contract::array_or_empty(&detail["options"]) {
        if option["id"] != detail["recommended_choice"] {
            println!(
                "- {} — {}",
                string_or_empty(&option["id"]),
                line(string_or_empty(&option["label"]))
            );
        }
    }
    for (key, label) in [("response", "Response"), ("impact", "Impact")] {
        if let Some(value) = detail[key].as_str() {
            println!("- {label} — {}", line(value));
        }
    }
    if row["state"] == "open" {
        if let Some(hint) = respond_hint(row) {
            println!("- Command — {hint}");
        }
    }
    Ok(())
}

pub fn line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_driven_reports_a_held_run_lock_without_waiting() -> Result<()> {
        let data = tempfile::tempdir()?;
        assert!(!is_driven(data.path(), "demo")?);
        assert!(
            !data.path().join("locks").exists(),
            "the probe must not create lock files"
        );
        let held = lock(data.path(), "demo")?;
        let started = std::time::Instant::now();
        assert!(is_driven(data.path(), "demo")?);
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(!is_driven(data.path(), "other")?);
        drop(held);
        assert!(!is_driven(data.path(), "demo")?);
        // The probe released the lock, so a coordinator can take it again.
        let _again = lock(data.path(), "demo")?;
        Ok(())
    }

    #[test]
    fn settings_are_read_from_a_run_row() -> Result<()> {
        let row = json!({"timeout":900,"jobs":2,"review_limit":3,"gate_limit":2,"revision":4,"agent":null});
        let settings = Settings::from_row(&row)?;
        assert_eq!(
            settings,
            Settings {
                timeout: 900,
                jobs: 2,
                review_limit: 3,
                gate_limit: 2,
                revision: 4,
                agent: None,
                auth: Auth::Api,
                config: crate::config::Config::default(),
            }
        );
        let mut subscription = row.clone();
        subscription["auth"] = json!("subscription");
        assert_eq!(Settings::from_row(&subscription)?.auth, Auth::Subscription);
        let mut broken = row.clone();
        broken["jobs"] = json!(0);
        assert!(Settings::from_row(&broken).is_err());
        broken["jobs"] = Value::Null;
        assert!(Settings::from_row(&broken).is_err());
        Ok(())
    }
}
