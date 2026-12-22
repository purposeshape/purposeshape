-- The one tasks-table schema for test fixtures (the v0_6 run-all-runner
-- infra-harness PRD, decision D12). Two readers:
-- crates/reify-audit/tests/common/schema.rs, via include_str!, and
-- tests/infra/test_lane_task_status.sh, which seeds its fixture from it.
--
-- It pins only the load-bearing columns of the live .taskmaster/tasks/tasks.db
-- (PRIMARY KEY (tag, id), id INTEGER, status TEXT NOT NULL); the production
-- table has more columns these readers ignore. metadata is nullable, so a
-- (tag, id, title, status) insert stays valid.
CREATE TABLE tasks (
    tag TEXT NOT NULL DEFAULT 'master',
    id INTEGER NOT NULL,
    title TEXT,
    status TEXT NOT NULL,
    metadata TEXT,
    PRIMARY KEY (tag, id)
);
