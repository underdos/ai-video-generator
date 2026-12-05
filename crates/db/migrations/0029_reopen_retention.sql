-- Reopening finished Productions and Working Files retention (#31).
ALTER TABLE productions
    -- The Captions style a reopen chose for this Production; NULL = the Niche's.
    ADD COLUMN caption_style TEXT
        CHECK (caption_style IN ('bold-pop', 'minimal', 'karaoke')),
    -- How many times the finished Production was reopened.
    ADD COLUMN reopens INTEGER NOT NULL DEFAULT 0,
    -- When its Working Files were deleted after the retention; NULL = kept.
    ADD COLUMN working_files_deleted_at TIMESTAMPTZ;
