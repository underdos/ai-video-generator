-- The Operator's changes to one Coded Scene at the Coded Scenes gate or in a
-- reopened Production (spec #75, ticket #87): a revision with an
-- instruction, a regeneration from the Brief, or "make a Title Card". A row
-- with no outcome is pending (a job runs it); the others are the Scene's
-- revision history. The Operator's Claude calls are counted apart from the
-- automatic ones (`coded_calls`, held to Scenes x 6): `coded_manual_calls`.
CREATE TABLE coded_scene_revisions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scene_id BIGINT NOT NULL REFERENCES scenes (id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('revise', 'regenerate', 'title_card')),
    instruction TEXT,
    outcome TEXT CHECK (outcome IN ('ready', 'title_card', 'failed')),
    verdict TEXT,
    calls INTEGER NOT NULL DEFAULT 0,
    -- The Scene as it was when the revision began: put back if it gives up.
    before_html TEXT,
    before_title_card BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ
);

CREATE INDEX coded_scene_revisions_scene ON coded_scene_revisions (scene_id, id);

ALTER TABLE scenes ADD COLUMN coded_manual_calls INTEGER NOT NULL DEFAULT 0;
