-- The job queue (ADR-0003): background work as rows, claimed with
-- SELECT ... FOR UPDATE SKIP LOCKED. A claimed job holds a lease
-- (locked_until); if its worker dies, the lease runs out and another worker
-- claims it again.

CREATE TABLE jobs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- What to do, e.g. 'production.advance'. The payload says to what.
    kind TEXT NOT NULL CHECK (kind <> ''),
    payload JSONB NOT NULL DEFAULT '{}',
    state TEXT NOT NULL CHECK (state IN ('queued', 'running', 'done', 'failed')),
    -- Claims so far. Also fences a worker whose lease ran out: it may only
    -- finish the attempt it claimed.
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts INTEGER NOT NULL CHECK (max_attempts > 0),
    -- Not claimable before this time (backoff after a retryable failure).
    run_at TIMESTAMPTZ NOT NULL,
    -- While running: claimable again by another worker after this time.
    locked_until TIMESTAMPTZ,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX jobs_claimable ON jobs (run_at, id) WHERE state IN ('queued', 'running');
