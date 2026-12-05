-- Quality Check per Scene (spec #1, US 73–75): each generated Scene visual
-- is judged by Claude vision against its description and for defects. A
-- failing Motion Clip is made again up to the Niche's limit, then
-- Downgraded to an Animated Still; a failing Animated Still pauses the
-- Production for the Operator.

ALTER TABLE niches
    -- The Niche Quality Checks its Scene visuals.
    ADD COLUMN quality_check BOOLEAN NOT NULL DEFAULT true,
    -- How many Motion Clip attempts a Scene gets before its Downgrade.
    ADD COLUMN quality_check_attempts SMALLINT NOT NULL DEFAULT 3
        CHECK (quality_check_attempts BETWEEN 1 AND 5);

ALTER TABLE scenes
    -- NULL: not judged yet (or a Motion Clip between attempts).
    -- passed: the visual passed. downgraded: the Motion Clip kept failing
    -- and the Animated Still that replaced it passed. failed: the Animated
    -- Still failed too, and the Production waits for the Operator.
    -- accepted: the Operator used the failing Animated Still anyway.
    ADD COLUMN quality_status TEXT
        CHECK (quality_status IN ('passed', 'downgraded', 'failed', 'accepted')),
    -- Failed Quality Checks of this Scene's Motion Clip.
    ADD COLUMN quality_attempts INTEGER NOT NULL DEFAULT 0 CHECK (quality_attempts >= 0),
    -- Why each failed check failed, oldest first (Motion Clip attempts,
    -- then the Animated Still).
    ADD COLUMN quality_reasons TEXT[] NOT NULL DEFAULT '{}',
    -- The passing verdict's summary.
    ADD COLUMN quality_note TEXT;

-- quality: a Production paused because an Animated Still failed its
-- Quality Check (sent with the gate notifications' toggle).
ALTER TABLE telegram_notifications DROP CONSTRAINT telegram_notifications_kind_check;
ALTER TABLE telegram_notifications ADD CONSTRAINT telegram_notifications_kind_check
    CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot', 'budget', 'quality'));
