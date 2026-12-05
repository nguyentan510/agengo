//! `agengo run PLAN --estimate`: a range for what a plan will cost, from what
//! this repository's earlier runs cost. It never uses a price list (agengo
//! does not price tokens, see `usage`): only the cost agents reported for
//! integrated tasks. With no history it says so instead of guessing.

use crate::{contract::string_or_empty, plan::Plan, store::Store, usage::dollars, Repo};
use anyhow::Result;
use std::collections::BTreeMap;

/// One finished task of an earlier run: what its builds and reviews cost and
/// how many acceptance criteria it had.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub cost: f64,
    pub criteria: usize,
}

/// Fewer samples than this give the smallest and largest value as the range;
/// from this many on, the quartiles are steadier than the extremes.
const QUARTILES_FROM: usize = 8;

/// `(low, typical, high)` of `values`: quartiles from eight values, otherwise
/// the smallest, the median and the largest. `None` when there are none.
pub fn range(values: &[f64]) -> Option<(f64, f64, f64)> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f64::total_cmp);
    let at = |share: f64| -> f64 {
        let rank = (share * sorted.len() as f64).ceil() as usize;
        sorted[rank.clamp(1, sorted.len()) - 1]
    };
    let median = at(0.5);
    Some(if sorted.len() >= QUARTILES_FROM {
        (at(0.25), median, at(0.75))
    } else {
        (sorted[0], median, sorted[sorted.len() - 1])
    })
}

/// A plan's cost as a range, by two readings: every task costs like an
/// earlier task, or every criterion costs like an earlier criterion.
#[derive(Debug, PartialEq)]
pub struct Estimate {
    pub tasks: usize,
    pub criteria: usize,
    pub samples: usize,
    pub by_task: (f64, f64, f64),
    pub by_criterion: (f64, f64, f64),
}

pub fn estimate(history: &[Sample], plan: &Plan) -> Option<Estimate> {
    let tasks = plan.tasks.len();
    let criteria: usize = plan.tasks.iter().map(|task| task.acceptance.len()).sum();
    let per_task = range(&history.iter().map(|s| s.cost).collect::<Vec<_>>())?;
    let per_criterion = range(
        &history
            .iter()
            .filter(|s| s.criteria > 0)
            .map(|s| s.cost / s.criteria as f64)
            .collect::<Vec<_>>(),
    )?;
    let scale = |(low, mid, high): (f64, f64, f64), by: usize| {
        (low * by as f64, mid * by as f64, high * by as f64)
    };
    Some(Estimate {
        tasks,
        criteria,
        samples: history.len(),
        by_task: scale(per_task, tasks),
        by_criterion: scale(per_criterion, criteria),
    })
}

/// Integrated tasks of every earlier run that reported a cost for them.
pub fn history(store: &Store) -> Result<(Vec<Sample>, usize)> {
    let mut samples = Vec::new();
    let mut runs = 0;
    for listed in store.rows("SELECT id FROM runs ORDER BY rowid", &[])? {
        let id = string_or_empty(&listed["id"]).to_owned();
        let run = store.run(&id)?;
        let plan = store.plan(&run)?;
        let costs: BTreeMap<String, f64> = store
            .rows(
                "SELECT a.task_id, SUM(u.cost_usd) AS cost FROM attempts a
                JOIN attempt_usage u ON u.attempt_id=a.id
                JOIN integrated_tasks i ON i.run_id=a.run_id AND i.task_id=a.task_id
                WHERE a.run_id=? AND a.role IN ('build','review') AND u.cost_usd IS NOT NULL
                GROUP BY a.task_id",
                &[&id],
            )?
            .into_iter()
            .filter_map(|row| Some((row["task_id"].as_str()?.to_owned(), row["cost"].as_f64()?)))
            .collect();
        let before = samples.len();
        for task in &plan.tasks {
            if let Some(cost) = costs.get(&task.id) {
                samples.push(Sample {
                    cost: *cost,
                    criteria: task.acceptance.len(),
                });
            }
        }
        if samples.len() > before {
            runs += 1;
        }
    }
    Ok((samples, runs))
}

fn span((low, mid, high): (f64, f64, f64)) -> String {
    format!(
        "{} to {} (typical {})",
        dollars(low),
        dollars(high),
        dollars(mid)
    )
}

/// The text `--estimate` prints.
pub fn report(plan: &Plan, history: &[Sample], runs: usize) -> String {
    let Some(found) = estimate(history, plan) else {
        return format!(
            "No cost history in this repository yet, so agengo cannot estimate this plan ({} tasks). \
             Run it one task at a time first, or start with a plan of one task, then ask again: \
             the estimate comes from what your own runs reported.",
            plan.tasks.len()
        );
    };
    let basis = if found.samples >= QUARTILES_FROM {
        "the middle half of"
    } else {
        "the cheapest to the dearest of"
    };
    format!(
        "[ESTIMATE] {} tasks, {} acceptance criteria\n\
         - By task · {}\n\
         - By criterion · {}\n\
         Based on {basis} {} integrated tasks from {runs} earlier run(s) in this repository, as the agent reported their cost. \
         A review round that sends a task back adds about one build and one review of that task. \
         Spec and plan drafting are not included. This is a range from your own history, not a price list and not a promise.",
        found.tasks,
        found.criteria,
        span(found.by_task),
        span(found.by_criterion),
        found.samples
    )
}

/// `agengo run PLAN --estimate`.
pub fn print(repo: &Repo, plan: &Plan) -> Result<()> {
    let (samples, runs) = if repo.data.join("state.sqlite3").exists() {
        history(&Store::open(&repo.data)?)?
    } else {
        (Vec::new(), 0)
    };
    println!("{}", report(plan, &samples, runs));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plan(tasks: usize, criteria_each: usize) -> Plan {
        let task = |n: usize| {
            json!({"id":format!("T{n}"),"title":"t","goal":"g","owns":[format!("f{n}")],
                "acceptance":(0..criteria_each).map(|i| format!("c{i}")).collect::<Vec<_>>(),
                "verify":[["true"]]})
        };
        Plan::from_value(
            crate::contract::validate_plan(json!({"schema_version":1,"goal":"g",
                "tasks":(1..=tasks).map(task).collect::<Vec<_>>(),
                "final_verify":[["true"]]}))
            .expect("plan"),
        )
        .expect("typed")
    }

    #[test]
    fn a_few_samples_give_the_extremes_many_give_the_quartiles() {
        assert_eq!(range(&[]), None);
        assert_eq!(range(&[3.0, 1.0, 2.0]), Some((1.0, 2.0, 3.0)));
        let many: Vec<f64> = (1..=8).map(f64::from).collect();
        assert_eq!(range(&many), Some((2.0, 4.0, 6.0)));
    }

    #[test]
    fn the_estimate_scales_each_reading_by_the_new_plan() {
        let history = vec![
            Sample {
                cost: 1.0,
                criteria: 2,
            },
            Sample {
                cost: 3.0,
                criteria: 3,
            },
        ];
        let found = estimate(&history, &plan(4, 2)).expect("estimate");
        assert_eq!((found.tasks, found.criteria, found.samples), (4, 8, 2));
        // By task: $1 to $3 per task, four tasks.
        assert_eq!(found.by_task, (4.0, 4.0, 12.0));
        // By criterion: $0.5 and $1 per criterion, eight criteria.
        assert_eq!(found.by_criterion, (4.0, 4.0, 8.0));
    }

    #[test]
    fn no_history_says_so_instead_of_guessing() {
        let text = report(&plan(3, 1), &[], 0);
        assert!(text.starts_with("No cost history in this repository yet"));
        assert!(!text.contains('$'));
    }

    #[test]
    fn history_counts_integrated_tasks_that_reported_a_cost() -> Result<()> {
        use crate::contract::STATE_SQL;
        let db = rusqlite::Connection::open_in_memory()?;
        db.execute_batch(STATE_SQL)?;
        let store = Store(db);
        let body = serde_json::to_string(&plan(2, 1).to_value())?;
        store.0.execute_batch(&format!(
            "INSERT INTO runs (id,base,tip,jobs,timeout,review_limit,gate_limit) VALUES ('r','x','x',1,60,3,3);
            INSERT INTO plans VALUES ('r',1,'{}');
            INSERT INTO attempts VALUES ('b1','r','T1','build','done','{{}}',NULL);
            INSERT INTO attempts VALUES ('v1','r','T1','review','done','{{}}',NULL);
            INSERT INTO attempts VALUES ('b2','r','T2','build','done','{{}}',NULL);
            INSERT INTO attempt_usage (attempt_id,cost_usd) VALUES ('b1',0.5), ('v1',0.25), ('b2',9.0);
            INSERT INTO integrated_tasks (run_id,task_id,sha) VALUES ('r','T1','abc');",
            body.replace('\'', "''")
        ))?;
        let (samples, runs) = history(&store)?;
        // T2 never integrated, so its cost is not a sample.
        assert_eq!(
            (samples, runs),
            (
                vec![Sample {
                    cost: 0.75,
                    criteria: 1
                }],
                1
            )
        );
        Ok(())
    }
}
