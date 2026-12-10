-- Scene Briefs at the Storyboard Gate (spec #75, ticket #80): Claude is
-- writing all the Briefs of a Production again (a queued
-- 'storyboard.rewrite_briefs' job), and why the latest rewrite failed.
ALTER TABLE productions
    ADD COLUMN briefs_rewriting BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN briefs_error TEXT;
