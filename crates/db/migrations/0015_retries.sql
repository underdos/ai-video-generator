-- Retries and resume (ticket #15).

-- How often a job is tried is the worker's retry policy (configurable), so
-- a job no longer carries its own limit.
ALTER TABLE jobs DROP COLUMN max_attempts;

-- Automatic retries of a step since it last started afresh (a Production
-- start or the Operator's retry), shown when the step fails.
ALTER TABLE production_steps
    ADD COLUMN retries INTEGER NOT NULL DEFAULT 0 CHECK (retries >= 0);
