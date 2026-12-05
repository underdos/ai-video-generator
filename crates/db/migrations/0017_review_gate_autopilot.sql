-- Autopilot per Review Gate (spec #1, US 16, 20, 41): the Niche Editor's
-- *Review Gate* tab. Each gate of a Niche is Manual (waits for the
-- Operator) or Autopilot (approves itself). Defaults match
-- `studio::ReviewGateSettings::default()`.

ALTER TABLE niches
    ADD COLUMN idea_gate_autopilot BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN story_gate_autopilot BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN storyboard_gate_autopilot BOOLEAN NOT NULL DEFAULT FALSE,
    -- How many days an unchosen researched Idea stays in the Idea Backlog.
    ADD COLUMN idea_backlog_days SMALLINT NOT NULL DEFAULT 7
        CHECK (idea_backlog_days BETWEEN 1 AND 30);
