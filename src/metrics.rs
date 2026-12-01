use crate::{contract::string_or_empty, store::Store};
use anyhow::Result;
use serde_json::json;

pub fn show(store: &Store, run: &str, machine: bool) -> Result<()> {
    store.run(run)?;
    let roles = store.rows(
        "SELECT a.role, COUNT(*) AS attempt_count, COUNT(t.duration_ms) AS timed_count,
        SUM(t.duration_ms) AS total_duration_ms
        FROM attempts a LEFT JOIN attempt_timings t ON t.attempt_id=a.id
        WHERE a.run_id=? GROUP BY a.role ORDER BY a.role",
        &[&run],
    )?;
    let repeated: i64 = store.0.query_row(
        "SELECT COALESCE(SUM(n-1),0) FROM (
            SELECT COUNT(*) AS n FROM attempts WHERE run_id=? AND role IN ('build','review')
            AND task_id IS NOT NULL GROUP BY task_id,role
        )",
        [run],
        |row| row.get(0),
    )?;
    if machine {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({"run_id":run,"roles":roles,"additional_task_attempts":repeated})
            )?
        );
    } else {
        println!("[SỐ LIỆU] {run}");
        for row in roles {
            let elapsed = row["total_duration_ms"].as_i64().map_or_else(
                || "chưa đo thời gian".into(),
                |ms| format!("{ms} ms cộng dồn"),
            );
            println!(
                "- {} · {}/{} lượt có số đo · {elapsed}",
                string_or_empty(&row["role"]),
                row["timed_count"],
                row["attempt_count"]
            );
        }
        println!("- Lượt build/review bổ sung theo đầu việc · {repeated}");
    }
    Ok(())
}
