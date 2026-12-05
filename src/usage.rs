//! Provider-neutral token and cost accounting for agent attempts.
//!
//! Every attempt may report usage with these optional fields:
//! `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens`
//! (non-negative integers), `cost_usd` (non-negative number) and `model`
//! (string), plus optional `turns` (a count) and `models` (one object per
//! model with the same token and cost fields). Claude Code's JSON output is
//! mapped automatically; a custom
//! adapter adds a top-level `usage` object with the same field names.
//!
//! Usage is telemetry: a malformed field is dropped, never an error, so it
//! cannot fail a run. agengo never estimates prices itself.

use serde_json::{json, Map, Value};

pub const TOKEN_FIELDS: [&str; 4] = [
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_write_tokens",
];

fn count(value: &Value) -> Option<Value> {
    value.as_u64().map(Value::from)
}

fn money(value: &Value) -> Option<Value> {
    value
        .as_f64()
        .filter(|amount| amount.is_finite() && *amount >= 0.0)
        .map(Value::from)
}

fn finish(usage: Map<String, Value>) -> Option<Value> {
    (!usage.is_empty()).then_some(Value::Object(usage))
}

/// Usage reported by a custom adapter in its reply's `usage` object.
pub fn from_adapter(raw: &Value) -> Option<Value> {
    let raw = raw.as_object()?;
    let mut usage = Map::new();
    for field in TOKEN_FIELDS {
        if let Some(value) = raw.get(field).and_then(count) {
            usage.insert(field.into(), value);
        }
    }
    if let Some(cost) = raw.get("cost_usd").and_then(money) {
        usage.insert("cost_usd".into(), cost);
    }
    if let Some(turns) = raw.get("turns").and_then(count) {
        usage.insert("turns".into(), turns);
    }
    if let Some(model) = raw
        .get("model")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
    {
        usage.insert("model".into(), json!(model));
    }
    finish(usage)
}

/// Usage in the envelope that `claude -p --output-format json` prints.
pub fn from_claude(envelope: &Value) -> Option<Value> {
    let raw = &envelope["usage"];
    let mut usage = Map::new();
    for (theirs, ours) in [
        ("input_tokens", "input_tokens"),
        ("output_tokens", "output_tokens"),
        ("cache_read_input_tokens", "cache_read_tokens"),
        ("cache_creation_input_tokens", "cache_write_tokens"),
    ] {
        if let Some(value) = count(&raw[theirs]) {
            usage.insert(ours.into(), value);
        }
    }
    if let Some(cost) = money(&envelope["total_cost_usd"]) {
        usage.insert("cost_usd".into(), cost);
    }
    if let Some(models) = envelope["modelUsage"].as_object() {
        let mut detail = Vec::new();
        for (name, raw) in models {
            let mut item = Map::new();
            item.insert("model".into(), json!(name));
            for (theirs, ours) in [
                ("inputTokens", "input_tokens"),
                ("outputTokens", "output_tokens"),
                ("cacheReadInputTokens", "cache_read_tokens"),
                ("cacheCreationInputTokens", "cache_write_tokens"),
            ] {
                if let Some(value) = count(&raw[theirs]) {
                    item.insert(ours.into(), value);
                }
            }
            if let Some(cost) = money(&raw["costUSD"]) {
                item.insert("cost_usd".into(), cost);
            }
            detail.push(Value::Object(item));
        }
        // The attempt's model is the one that cost the most; a call that
        // reports no cost per model keeps every name, as before.
        let priced = detail.iter().any(|item| item["cost_usd"].is_number());
        if priced {
            if let Some(main) = detail.iter().max_by(|left, right| {
                left["cost_usd"]
                    .as_f64()
                    .unwrap_or(0.0)
                    .total_cmp(&right["cost_usd"].as_f64().unwrap_or(0.0))
            }) {
                usage.insert("model".into(), main["model"].clone());
            }
            usage.insert("models".into(), Value::Array(detail));
        } else if !models.is_empty() {
            let names: Vec<_> = models.keys().map(String::as_str).collect();
            usage.insert("model".into(), json!(names.join(",")));
        }
    }
    if let Some(turns) = count(&envelope["num_turns"]) {
        usage.insert("turns".into(), turns);
    }
    finish(usage)
}

/// Usage of two calls billed to one attempt, such as a review and the
/// verification of its findings. A field is the sum of what either reported;
/// models are listed once each.
pub fn combine(first: Option<Value>, second: Option<Value>) -> Option<Value> {
    let (first, second) = match (first, second) {
        (Some(first), Some(second)) => (first, second),
        (only, None) | (None, only) => return only,
    };
    let mut usage = Map::new();
    for field in TOKEN_FIELDS {
        let values: Vec<_> = [&first, &second]
            .iter()
            .filter_map(|usage| usage[field].as_u64())
            .collect();
        if !values.is_empty() {
            usage.insert(field.into(), json!(values.iter().sum::<u64>()));
        }
    }
    let costs: Vec<_> = [&first, &second]
        .iter()
        .filter_map(|usage| usage["cost_usd"].as_f64())
        .collect();
    if !costs.is_empty() {
        usage.insert("cost_usd".into(), json!(costs.iter().sum::<f64>()));
    }
    let mut models: Vec<&str> = Vec::new();
    for name in [&first, &second]
        .iter()
        .filter_map(|usage| usage["model"].as_str())
        .flat_map(|names| names.split(','))
    {
        if !models.contains(&name) {
            models.push(name);
        }
    }
    if !models.is_empty() {
        usage.insert("model".into(), json!(models.join(",")));
    }
    let turns: Vec<_> = [&first, &second]
        .iter()
        .filter_map(|usage| usage["turns"].as_u64())
        .collect();
    if !turns.is_empty() {
        usage.insert("turns".into(), json!(turns.iter().sum::<u64>()));
    }
    let mut detail: Vec<Value> = Vec::new();
    for item in [&first, &second]
        .iter()
        .filter_map(|usage| usage["models"].as_array())
        .flatten()
    {
        match detail
            .iter_mut()
            .find(|seen| seen["model"] == item["model"])
        {
            Some(seen) => {
                for field in TOKEN_FIELDS {
                    if let Some(extra) = item[field].as_u64() {
                        seen[field] = json!(seen[field].as_u64().unwrap_or(0) + extra);
                    }
                }
                if let Some(extra) = item["cost_usd"].as_f64() {
                    seen["cost_usd"] = json!(seen["cost_usd"].as_f64().unwrap_or(0.0) + extra);
                }
            }
            None => detail.push(item.clone()),
        }
    }
    if !detail.is_empty() {
        usage.insert("models".into(), Value::Array(detail));
    }
    finish(usage)
}

/// A cost in US dollars, as every metrics line prints it.
pub fn dollars(cost: f64) -> String {
    format!("${cost:.4}")
}

/// `describe`, preceded by the model the agent reported, for a command that
/// makes one agent call (`spec`, `plan`).
pub fn describe_call(usage: &Value) -> Option<String> {
    let model = usage["model"]
        .as_str()
        .map(|model| format!("model {model}"));
    match (model, describe(usage)) {
        (Some(model), Some(rest)) => Some(format!("{model} · {rest}")),
        (model, rest) => model.or(rest),
    }
}

/// One-line human summary, or `None` when nothing was reported.
pub fn describe(usage: &Value) -> Option<String> {
    let mut parts = Vec::new();
    for (field, label) in [
        ("input_tokens", "in"),
        ("output_tokens", "out"),
        ("cache_read_tokens", "cache read"),
        ("cache_write_tokens", "cache write"),
    ] {
        if let Some(value) = usage[field].as_u64() {
            parts.push(format!("{label} {value}"));
        }
    }
    let mut text = if parts.is_empty() {
        String::new()
    } else {
        format!("tokens {}", parts.join(", "))
    };
    if let Some(cost) = usage["cost_usd"].as_f64() {
        if !text.is_empty() {
            text.push_str(" · ");
        }
        text.push_str(&dollars(cost));
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_call_names_the_reported_model_first() {
        assert_eq!(
            describe_call(&json!({"model":"m","output_tokens":5,"cost_usd":0.5})).as_deref(),
            Some("model m · tokens out 5 · $0.5000")
        );
        assert_eq!(
            describe_call(&json!({"model":"m"})).as_deref(),
            Some("model m")
        );
        assert_eq!(
            describe_call(&json!({"output_tokens":5})).as_deref(),
            Some("tokens out 5")
        );
        assert_eq!(describe_call(&json!({})), None);
    }

    #[test]
    fn claude_envelope_maps_to_neutral_fields() {
        let envelope = json!({
            "total_cost_usd": 0.0204,
            "usage": {"input_tokens": 2, "output_tokens": 14,
                "cache_read_input_tokens": 1670, "cache_creation_input_tokens": 2476,
                "server_tool_use": {"web_search_requests": 0}},
            "modelUsage": {"claude-x": {}}
        });
        assert_eq!(
            from_claude(&envelope),
            Some(
                json!({"input_tokens":2,"output_tokens":14,"cache_read_tokens":1670,
                "cache_write_tokens":2476,"cost_usd":0.0204,"model":"claude-x"})
            )
        );
        assert_eq!(from_claude(&json!({"result":"x"})), None);
    }

    #[test]
    fn claude_envelope_with_two_models_names_the_costliest_and_keeps_both() {
        let envelope = json!({
            "total_cost_usd": 0.0054,
            "num_turns": 3,
            "usage": {"input_tokens": 961, "output_tokens": 20},
            "modelUsage": {
                "claude-small": {"inputTokens": 959, "outputTokens": 16,
                    "cacheReadInputTokens": 652, "cacheCreationInputTokens": 0, "costUSD": 0.0001},
                "claude-big": {"inputTokens": 2, "outputTokens": 4,
                    "cacheReadInputTokens": 2267, "cacheCreationInputTokens": 598, "costUSD": 0.0053}
            }
        });
        let usage = from_claude(&envelope).expect("usage");
        assert_eq!(usage["model"], "claude-big");
        assert_eq!(usage["turns"], 3);
        let detail = usage["models"].as_array().expect("models");
        assert_eq!(detail.len(), 2);
        let small = detail
            .iter()
            .find(|item| item["model"] == "claude-small")
            .expect("small");
        assert_eq!(small["cost_usd"], 0.0001);
        assert_eq!(small["cache_read_tokens"], 652);
    }

    #[test]
    fn combined_usage_adds_turns_and_per_model_detail() {
        let first = json!({"turns":2,"models":[{"model":"a","output_tokens":5,"cost_usd":0.5}]});
        let second = json!({"turns":3,"models":[
            {"model":"a","output_tokens":1,"cost_usd":0.25},{"model":"b","cost_usd":0.1}]});
        let both = combine(Some(first), Some(second)).expect("usage");
        assert_eq!(both["turns"], 5);
        let detail = both["models"].as_array().expect("models");
        assert_eq!(detail.len(), 2);
        assert_eq!(detail[0]["output_tokens"], 6);
        assert_eq!(detail[0]["cost_usd"], 0.75);
    }

    #[test]
    fn adapter_usage_keeps_valid_fields_and_drops_the_rest() {
        let raw = json!({"input_tokens": 10, "output_tokens": -3, "cost_usd": "free",
            "cache_read_tokens": 1.5, "model": "gpt-x", "turns": 4, "extra": 1});
        assert_eq!(
            from_adapter(&raw),
            Some(json!({"input_tokens":10,"turns":4,"model":"gpt-x"}))
        );
        assert_eq!(from_adapter(&json!({"output_tokens": -1})), None);
        assert_eq!(from_adapter(&json!("lots")), None);
    }

    #[test]
    fn description_lists_only_reported_values() {
        assert_eq!(
            describe(&json!({"input_tokens":10,"output_tokens":5,"cost_usd":0.5})).as_deref(),
            Some("tokens in 10, out 5 · $0.5000")
        );
        assert_eq!(describe(&json!({"model":"m"})), None);
    }

    #[test]
    fn combined_usage_adds_fields_and_lists_models_once() {
        let review = json!({"input_tokens":10,"output_tokens":5,"cost_usd":0.5,"model":"a,b"});
        let verify = json!({"input_tokens":3,"cache_read_tokens":7,"cost_usd":0.25,"model":"b"});
        assert_eq!(
            combine(Some(review.clone()), Some(verify)),
            Some(
                json!({"input_tokens":13,"output_tokens":5,"cache_read_tokens":7,
                "cost_usd":0.75,"model":"a,b"})
            )
        );
        assert_eq!(combine(Some(review.clone()), None), Some(review.clone()));
        assert_eq!(combine(None, Some(review.clone())), Some(review));
        assert_eq!(combine(None, None), None);
    }
}
