-- The Idea Backlog (spec #1, US 29–31): the researched Ideas not chosen at
-- the Idea Gate stay in their Niche's backlog for the Niche's
-- `idea_backlog_days`, counted from when the gate was passed. The Operator
-- starts a Production from one ('started') or discards it ('discarded').

ALTER TABLE ideas
    -- When the Idea entered the Idea Backlog. NULL: it never did.
    ADD COLUMN backlog_from TIMESTAMPTZ,
    -- When it expires there.
    ADD COLUMN backlog_until TIMESTAMPTZ;

ALTER TABLE ideas DROP CONSTRAINT ideas_state_check;
ALTER TABLE ideas ADD CONSTRAINT ideas_state_check
    CHECK (state IN ('proposed', 'chosen', 'rejected', 'started', 'discarded'));

-- Ideas left unchosen by an Idea Gate passed before this migration.
UPDATE ideas i
SET backlog_from = p.updated_at,
    backlog_until = p.updated_at + make_interval(days => n.idea_backlog_days)
FROM productions p, niches n
WHERE p.id = i.production_id AND n.id = i.niche_id AND i.state = 'proposed'
    AND p.idea_id IS NOT NULL;

CREATE INDEX ideas_in_backlog ON ideas (backlog_until)
    WHERE state = 'proposed' AND backlog_until IS NOT NULL;
