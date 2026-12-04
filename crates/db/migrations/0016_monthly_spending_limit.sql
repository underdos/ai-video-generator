-- The Monthly Spending Limit (ticket #25, ADR-0003).

-- At most one row: the global spending ceiling for a calendar month (UTC).
-- Starts at $150.
CREATE TABLE spending_limit (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    monthly_limit_micros BIGINT NOT NULL CHECK (monthly_limit_micros > 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO spending_limit (monthly_limit_micros) VALUES (150000000);

-- Whether running the job may spend money. While the month's spending has
-- reached the limit, such jobs are not claimed; they wait in the queue
-- until the next month or until the limit is raised.
ALTER TABLE jobs ADD COLUMN spends BOOLEAN NOT NULL DEFAULT false;

-- Changing the limit can pause or resume every Production at once.
CREATE FUNCTION notify_spending_limit_update() RETURNS trigger AS $$
BEGIN
    PERFORM pg_notify('production_updates', p.id::TEXT)
        FROM productions p WHERE p.status IN ('queued', 'running');
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER spending_limit_updates AFTER UPDATE ON spending_limit
    FOR EACH ROW EXECUTE FUNCTION notify_spending_limit_update();
