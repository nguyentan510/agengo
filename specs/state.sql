BEGIN IMMEDIATE;

CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY, base TEXT NOT NULL, tip TEXT NOT NULL, ref_initialized INTEGER NOT NULL DEFAULT 0,
    revision INTEGER NOT NULL DEFAULT 1, state TEXT NOT NULL DEFAULT 'running',
    message TEXT, jobs INTEGER NOT NULL, agent TEXT, timeout INTEGER NOT NULL,
    review_limit INTEGER NOT NULL, gate_limit INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plans (
    run_id TEXT NOT NULL, revision INTEGER NOT NULL, body TEXT NOT NULL,
    PRIMARY KEY (run_id, revision)
);
CREATE TABLE IF NOT EXISTS tasks (
    run_id TEXT NOT NULL, id TEXT NOT NULL, state TEXT NOT NULL DEFAULT 'pending',
    head TEXT, review_base TEXT, message TEXT, attempt TEXT,
    review_failures INTEGER NOT NULL DEFAULT 0, gate_failures INTEGER NOT NULL DEFAULT 0,
    retry_state TEXT, PRIMARY KEY (run_id, id)
);
CREATE TABLE IF NOT EXISTS attempts (
    id TEXT PRIMARY KEY, run_id TEXT NOT NULL, task_id TEXT, role TEXT NOT NULL,
    state TEXT NOT NULL, request TEXT NOT NULL, result TEXT
);
CREATE TABLE IF NOT EXISTS attempt_timings (
    attempt_id TEXT PRIMARY KEY, duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0)
);
CREATE TABLE IF NOT EXISTS attempt_usage (
    attempt_id TEXT PRIMARY KEY,
    input_tokens INTEGER CHECK (input_tokens >= 0),
    output_tokens INTEGER CHECK (output_tokens >= 0),
    cache_read_tokens INTEGER CHECK (cache_read_tokens >= 0),
    cache_write_tokens INTEGER CHECK (cache_write_tokens >= 0),
    cost_usd REAL CHECK (cost_usd >= 0),
    model TEXT
);
CREATE TABLE IF NOT EXISTS attempt_model_usage (
    attempt_id TEXT NOT NULL, model TEXT NOT NULL,
    input_tokens INTEGER CHECK (input_tokens >= 0),
    output_tokens INTEGER CHECK (output_tokens >= 0),
    cache_read_tokens INTEGER CHECK (cache_read_tokens >= 0),
    cache_write_tokens INTEGER CHECK (cache_write_tokens >= 0),
    cost_usd REAL CHECK (cost_usd >= 0),
    PRIMARY KEY (attempt_id, model)
);
CREATE TABLE IF NOT EXISTS attempt_stats (
    attempt_id TEXT PRIMARY KEY,
    turns INTEGER CHECK (turns >= 0),
    ended_ms INTEGER CHECK (ended_ms >= 0)
);
CREATE TABLE IF NOT EXISTS run_budget (
    run_id TEXT PRIMARY KEY, usd REAL NOT NULL CHECK (usd > 0)
);
CREATE TABLE IF NOT EXISTS run_handoff (
    run_id TEXT PRIMARY KEY, mode TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS build_handoffs (
    attempt_id TEXT PRIMARY KEY, state TEXT NOT NULL, tree TEXT NOT NULL,
    parents TEXT NOT NULL, review_base TEXT NOT NULL, paths TEXT NOT NULL, candidate TEXT
);
CREATE TABLE IF NOT EXISTS integrations (
    run_id TEXT PRIMARY KEY, task_id TEXT NOT NULL,
    previous TEXT NOT NULL, candidate TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS integrated_tasks (
    run_id TEXT NOT NULL, task_id TEXT NOT NULL, sha TEXT NOT NULL, PRIMARY KEY (run_id, task_id)
);
CREATE TABLE IF NOT EXISTS decisions (
    id INTEGER PRIMARY KEY, run_id TEXT NOT NULL, task_id TEXT,
    note TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS decision_sources (
    decision_id INTEGER PRIMARY KEY, request_id INTEGER, revision INTEGER NOT NULL
);
-- A person's decision to accept an acceptance criterion as not met (choice C
-- of a review decision). The reason is mandatory; the task is reviewed again
-- with the criterion listed as waived.
CREATE TABLE IF NOT EXISTS waivers (
    id INTEGER PRIMARY KEY, run_id TEXT NOT NULL, task_id TEXT NOT NULL,
    criterion TEXT NOT NULL, reason TEXT NOT NULL, request_id INTEGER,
    revision INTEGER NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
-- What the agent decided on the person's behalf under .agengo/frame.yaml
-- (respond --by conductor), so the person can review it afterwards.
CREATE TABLE IF NOT EXISTS decision_log (
    id INTEGER PRIMARY KEY, run_id TEXT NOT NULL, task_id TEXT, request_id INTEGER,
    decided_by TEXT NOT NULL, choice TEXT NOT NULL, note TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS review_findings (
    run_id TEXT NOT NULL, task_id TEXT NOT NULL, id TEXT NOT NULL,
    state TEXT NOT NULL, detail TEXT NOT NULL, source_attempt_id TEXT NOT NULL,
    reviewed_sha TEXT NOT NULL, revision INTEGER NOT NULL, resolution TEXT,
    PRIMARY KEY (run_id, task_id, id)
);
CREATE TABLE IF NOT EXISTS notices (
    id INTEGER PRIMARY KEY, run_id TEXT NOT NULL, task_id TEXT, kind TEXT NOT NULL,
    title TEXT NOT NULL, detail TEXT NOT NULL, state TEXT NOT NULL, reply TEXT,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS notices_by_run ON notices (run_id, id);
CREATE TABLE IF NOT EXISTS request_presentations (notice_id INTEGER PRIMARY KEY);
CREATE TRIGGER IF NOT EXISTS reset_request_presentation_on_insert AFTER INSERT ON notices
BEGIN
    DELETE FROM request_presentations WHERE notice_id = NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS reset_request_presentation_on_close AFTER UPDATE OF state ON notices
WHEN OLD.state = 'open' AND NEW.state <> 'open'
BEGIN
    DELETE FROM request_presentations WHERE notice_id = NEW.id;
END;
CREATE TABLE IF NOT EXISTS request_context (
    notice_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, checkpoint TEXT NOT NULL,
    outcome TEXT
);
CREATE TABLE IF NOT EXISTS task_holds (
    run_id TEXT NOT NULL, task_id TEXT NOT NULL,
    PRIMARY KEY (run_id, task_id)
);

-- The approved spec a run's plan was checked against (see agengo spec).
CREATE TABLE IF NOT EXISTS run_specs (
    run_id TEXT PRIMARY KEY, path TEXT NOT NULL, digest TEXT NOT NULL,
    stories TEXT NOT NULL, body TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS run_role_profiles (
    run_id TEXT PRIMARY KEY, body TEXT NOT NULL
);
-- Runs without a row pass API keys through to agents (the behavior before 0.4).
CREATE TABLE IF NOT EXISTS run_auth (
    run_id TEXT PRIMARY KEY, mode TEXT NOT NULL CHECK (mode IN ('subscription', 'api'))
);

PRAGMA user_version = 1;
COMMIT;
