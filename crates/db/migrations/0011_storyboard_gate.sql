-- Storyboard Gate (spec #1, US 58, 59, 61, 63): each Scene's voiced audio
-- for playback next to its still, and regenerating one Scene's still with
-- the Operator's feedback.

ALTER TABLE scenes
    -- Set by the storyboard step: the Scene's voiced Lines mixed into one
    -- audio file, the asset key.
    ADD COLUMN audio_asset TEXT,
    -- A new still is being made for this Scene (a queued
    -- 'storyboard.regenerate_still' job).
    ADD COLUMN still_regenerating BOOLEAN NOT NULL DEFAULT false,
    -- The Operator's feedback for the latest regeneration.
    ADD COLUMN still_feedback TEXT,
    -- Why the latest regeneration failed; cleared by the next one.
    ADD COLUMN still_error TEXT,
    -- How many times the still was regenerated; names each new file.
    ADD COLUMN still_version INTEGER NOT NULL DEFAULT 0 CHECK (still_version >= 0);
