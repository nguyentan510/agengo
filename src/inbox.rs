use crate::{
    contract::{array_or_empty, string_or_empty},
    engine::rows,
    store::{code, line, parse, request_kind, respond_hint, show, Store, NOTICES},
};
use anyhow::{Context, Result};
use rusqlite::params;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
};

pub fn waiting_dependents<'a>(
    plan: &'a Value,
    tasks: &BTreeMap<String, Value>,
    task: &str,
) -> Vec<&'a str> {
    let work = array_or_empty(&plan["tasks"]);
    let mut affected = BTreeSet::from([task]);
    loop {
        let previous = affected.len();
        for item in work {
            if array_or_empty(&item["depends"])
                .iter()
                .any(|dep| affected.contains(string_or_empty(dep)))
            {
                affected.insert(string_or_empty(&item["id"]));
            }
        }
        if previous == affected.len() {
            break;
        }
    }
    work.iter()
        .map(|item| string_or_empty(&item["id"]))
        .filter(|id| {
            *id != task
                && affected.contains(id)
                && tasks
                    .get(*id)
                    .is_some_and(|row| row["state"] != "integrated")
        })
        .collect()
}

#[derive(Serialize)]
struct Entry {
    code: String,
    task_id: Option<String>,
    title: String,
    kind: String,
    state: String,
    revision: Option<i64>,
    question: String,
    recommendation: Option<String>,
    reason: Option<String>,
    alternatives: Vec<Value>,
    respond_by: String,
    blocking_tasks: Vec<String>,
    command: Option<String>,
}

impl Entry {
    fn new(row: &Value, plan: &Value, tasks: &BTreeMap<String, Value>) -> Result<Self> {
        let detail = parse(&row["detail"])?;
        let checkpoint = parse(&row["checkpoint"])?;
        let task_id = row["task_id"].as_str();
        let blocking_tasks = task_id.map_or(Vec::new(), |id| waiting_dependents(plan, tasks, id));
        let mut respond_by = match string_or_empty(&checkpoint["phase"]) {
            "plan" => "Trước khi giao việc",
            "final" => "Trước khi kiểm tra lại để bàn giao",
            "integration" => "Trước khi thử tích hợp lại",
            "build_verify" => "Trước khi xác minh lại bản bàn giao",
            "review" => "Trước lượt review tiếp theo",
            "build" => "Trước lượt build tiếp theo",
            _ => "Trước khi tiếp tục bước đang chờ",
        }
        .to_owned();
        if !blocking_tasks.is_empty() {
            respond_by.push_str(&format!(" (đang chặn {})", blocking_tasks.join(", ")));
        }
        let recommendation = detail["recommendation"]
            .as_str()
            .or(detail["response"].as_str());
        let reason = detail["reason"].as_str().map(str::to_owned).or_else(|| {
            recommendation.map(|_| {
                if row["kind"] == "information" {
                    "Lượt đang chờ thông tin để có thể tiếp tục.".into()
                } else {
                    "Bước tiếp theo cần phản hồi của bạn.".into()
                }
            })
        });
        Ok(Self {
            code: code(row).context("missing request code")?,
            task_id: task_id.map(str::to_owned),
            title: string_or_empty(&row["title"]).into(),
            kind: string_or_empty(&row["kind"]).into(),
            state: string_or_empty(&row["state"]).into(),
            revision: row["revision"].as_i64(),
            question: detail["situation"]
                .as_str()
                .unwrap_or(string_or_empty(&row["title"]))
                .into(),
            recommendation: recommendation.map(str::to_owned),
            reason,
            alternatives: array_or_empty(&detail["options"])
                .iter()
                .filter(|option| option["id"] != detail["recommended_choice"])
                .cloned()
                .collect(),
            respond_by,
            blocking_tasks: blocking_tasks.into_iter().map(str::to_owned).collect(),
            command: respond_hint(row).filter(|_| row["state"] == "open"),
        })
    }

    fn immediate(&self) -> bool {
        self.task_id.is_none() || !self.blocking_tasks.is_empty()
    }

    fn print(&self, run: &str) {
        let subject = self.task_id.as_deref().unwrap_or(run);
        print!("- {} · {subject} — {}", self.code, line(&self.question));
        if self.state == "received" {
            println!(" · Đã nhận phản hồi, chờ áp dụng hoặc kiểm tra lại");
            return;
        }
        if let Some(recommendation) = &self.recommendation {
            print!(" · Đề xuất {}", line(recommendation));
        }
        if let Some(reason) = &self.reason {
            print!(" · Vì sao {}", line(reason));
        }
        for option in &self.alternatives {
            print!(
                " · {} — {}",
                string_or_empty(&option["id"]),
                line(string_or_empty(&option["label"]))
            );
        }
        println!(" · {}", self.respond_by);
        if let Some(command) = &self.command {
            println!("  Lệnh: {command}");
        }
    }
}

pub fn view(store: &Store, run: &str, machine: bool) -> Result<()> {
    let plan = store.plan(&store.run(run)?)?;
    let tasks = rows(store, run)?;
    let mut immediate = Vec::new();
    let mut milestone = Vec::new();
    let mut received = Vec::new();
    for request in store.rows(
        &format!("{NOTICES} AND n.state IN ('open','received') ORDER BY n.id"),
        &[&run],
    )? {
        if !request_kind(&request) {
            continue;
        }
        let entry = Entry::new(&request, &plan, &tasks)?;
        if entry.state == "received" {
            received.push(entry);
        } else if entry.immediate() {
            immediate.push(entry);
        } else {
            milestone.push(entry);
        }
    }
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"run_id":run,"immediate":immediate,"at_milestone":milestone,"received":received})
            )?
        );
    } else if immediate.is_empty() && milestone.is_empty() && received.is_empty() {
        println!("[HỘP QUYẾT ĐỊNH] {run} · Không có yêu cầu đang chờ.");
    } else {
        for (heading, entries) in [
            ("Cần xử lý trước", immediate),
            ("Có thể gom theo mốc", milestone),
            ("Đã nhận phản hồi", received),
        ] {
            if entries.is_empty() {
                continue;
            }
            println!("[HỘP QUYẾT ĐỊNH] {run} · {heading}");
            for entry in entries {
                entry.print(run);
            }
        }
    }
    Ok(())
}

pub fn publish(store: &Store, run: &str, plan: &Value, milestone: bool) -> Result<()> {
    let requests = store.rows(
        &format!(
            "{NOTICES} AND n.state='open'
        AND NOT EXISTS(SELECT 1 FROM request_presentations p WHERE p.notice_id=n.id) ORDER BY n.id"
        ),
        &[&run],
    )?;
    if requests.is_empty() {
        return Ok(());
    }
    let tasks = rows(store, run)?;
    let mut deferred = Vec::new();
    for request in requests.into_iter().filter(request_kind) {
        let entry = Entry::new(&request, plan, &tasks)?;
        if entry.immediate() {
            show(&request)?;
            println!("- Mốc phản hồi — {}", entry.respond_by);
            mark_presented(store, &request)?;
        } else if milestone {
            deferred.push((request, entry));
        }
    }
    if !deferred.is_empty() {
        println!("[HỘP QUYẾT ĐỊNH] {run} · Yêu cầu mới tại mốc");
        for (request, entry) in deferred {
            entry.print(run);
            mark_presented(store, &request)?;
        }
    }
    Ok(())
}

fn mark_presented(store: &Store, request: &Value) -> Result<()> {
    io::stdout().flush()?;
    store.0.execute(
        "INSERT OR IGNORE INTO request_presentations (notice_id)
        SELECT id FROM notices WHERE id=? AND state='open'",
        params![request["id"].as_i64()],
    )?;
    Ok(())
}
