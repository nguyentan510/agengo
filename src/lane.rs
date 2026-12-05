//! Lanes: how much machinery a piece of work needs.
//!
//! Lane **P** is the usual path: a plan of several tasks, each built and
//! reviewed in its own worktree. Lane **S** is for small and medium work: a
//! plan of exactly one task, so one agent session builds everything, agengo
//! runs the checks on the exact commit, and one independent Reviewer attests
//! it. Review, the checks and the human approvals are the same in both lanes.
//!
//! The thresholds are a starting point taken from the runs measured so far
//! (a 2-story, 8-requirement spec that made six tasks); `--lane` always
//! overrides them.

use crate::contract::array_or_empty;
use clap::ValueEnum;
use serde_json::Value;

/// At most this many stories and requirements in the chosen stories for lane S.
pub const SINGLE_MAX_STORIES: usize = 2;
pub const SINGLE_MAX_REQUIREMENTS: usize = 10;

#[derive(ValueEnum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    /// One task, one builder session, one independent review.
    Single,
    /// Several tasks, each built and reviewed on its own (the default).
    Plan,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Advice {
    pub lane: Lane,
    pub stories: usize,
    pub requirements: usize,
}

impl Advice {
    pub fn reason(&self) -> String {
        format!(
            "{} stor{} and {} requirement{}",
            self.stories,
            if self.stories == 1 { "y" } else { "ies" },
            self.requirements,
            if self.requirements == 1 { "" } else { "s" }
        )
    }
}

/// The lane to suggest for `stories` of an approved spec.
pub fn advise(spec: &Value, stories: &[String]) -> Advice {
    let requirements = array_or_empty(&spec["requirements"])
        .iter()
        .filter(|item| stories.iter().any(|id| item["story"] == id.as_str()))
        .count();
    let small = stories.len() <= SINGLE_MAX_STORIES && requirements <= SINGLE_MAX_REQUIREMENTS;
    Advice {
        lane: if small { Lane::Single } else { Lane::Plan },
        stories: stories.len(),
        requirements,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(requirements: &[(&str, usize)]) -> Value {
        let items: Vec<Value> = requirements
            .iter()
            .flat_map(|(story, n)| (0..*n).map(move |_| json!({"story":story})))
            .collect();
        json!({"requirements":items})
    }

    #[test]
    fn a_small_selection_gets_lane_s_and_a_big_one_lane_p() {
        let small = spec(&[("US-1", 5), ("US-2", 3)]);
        let advice = advise(&small, &["US-1".into(), "US-2".into()]);
        assert_eq!(advice.lane, Lane::Single);
        assert_eq!(advice.reason(), "2 stories and 8 requirements");
        let many = spec(&[("US-1", 6), ("US-2", 5)]);
        assert_eq!(
            advise(&many, &["US-1".into(), "US-2".into()]).lane,
            Lane::Plan
        );
        let wide = spec(&[("US-1", 1), ("US-2", 1), ("US-3", 1)]);
        assert_eq!(
            advise(&wide, &["US-1".into(), "US-2".into(), "US-3".into()]).lane,
            Lane::Plan
        );
    }

    #[test]
    fn only_the_chosen_stories_count() {
        let all = spec(&[("US-1", 4), ("US-2", 30)]);
        assert_eq!(advise(&all, &["US-1".into()]).requirements, 4);
        assert_eq!(
            advise(&all, &["US-1".into()]).reason(),
            "1 story and 4 requirements"
        );
    }
}
