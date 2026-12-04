-- Schedules per Niche (#20): a weekly rule that starts research
-- Productions on its own. A Niche without a row has no Schedule (off).
CREATE TABLE niche_schedules (
    niche_id BIGINT PRIMARY KEY REFERENCES niches (id) ON DELETE CASCADE,
    enabled BOOLEAN NOT NULL,
    -- One bit per day of the week, Monday = bit 0.
    days SMALLINT NOT NULL CHECK (days BETWEEN 0 AND 127),
    -- Time of day in WIB (UTC+7).
    start_time TIME NOT NULL,
    videos_per_day SMALLINT NOT NULL CHECK (videos_per_day > 0),
    -- When the Schedule was last saved: runs before it never start.
    updated_at TIMESTAMPTZ NOT NULL,
    -- The latest run handled (started or skipped).
    last_run_at TIMESTAMPTZ
);
