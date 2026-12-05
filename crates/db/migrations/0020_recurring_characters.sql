-- Recurring Characters (spec #1, US 21, 53, 57): Characters owned by a
-- Niche, with a look, a role, an ElevenLabs voice, and a Character
-- Reference image kept for reuse across the Niche's videos.

CREATE TABLE recurring_characters (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    niche_id BIGINT NOT NULL REFERENCES niches (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- How the Character looks; the Character Reference is drawn from it.
    look TEXT NOT NULL,
    -- Its role and traits in the Niche's Stories.
    role TEXT NOT NULL DEFAULT '',
    -- The ElevenLabs voice it always speaks with.
    voice_id TEXT NOT NULL,
    voice_name TEXT NOT NULL,
    -- The Character Reference file, relative to the Niche's asset
    -- directory. NULL until one is made or uploaded.
    reference_asset TEXT,
    reference_source TEXT CHECK (reference_source IN ('generated', 'uploaded')),
    -- Counts every Character Reference made or uploaded, so each file has
    -- its own name.
    reference_version INTEGER NOT NULL DEFAULT 0,
    -- A Character Reference is being generated in the background.
    reference_generating BOOLEAN NOT NULL DEFAULT false,
    -- Why the latest generation failed.
    reference_error TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX recurring_characters_name ON recurring_characters (niche_id, lower(name));
CREATE INDEX recurring_characters_by_niche ON recurring_characters (niche_id, id);
