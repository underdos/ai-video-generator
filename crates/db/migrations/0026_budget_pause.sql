-- The budget decision pause (spec #1, US 67): even with every Scene
-- Downgraded, the estimate is over the Video Budget, so the Production
-- waits for the Operator, even on Autopilot.

ALTER TABLE productions
    -- The estimate when the Production paused for a budget decision; NULL
    -- while it is not paused for one.
    ADD COLUMN budget_pause_estimate_micros BIGINT
        CHECK (budget_pause_estimate_micros >= 0);

-- cancelled: the Operator cancelled it (at a budget decision); it ends there.
ALTER TABLE productions DROP CONSTRAINT productions_status_check;
ALTER TABLE productions ADD CONSTRAINT productions_status_check
    CHECK (status IN ('queued', 'running', 'waiting', 'done', 'failed', 'rejected', 'cancelled'));

-- budget: a Production paused for a budget decision (sent with the gate
-- notifications' toggle).
ALTER TABLE telegram_notifications DROP CONSTRAINT telegram_notifications_kind_check;
ALTER TABLE telegram_notifications ADD CONSTRAINT telegram_notifications_kind_check
    CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot', 'budget'));
