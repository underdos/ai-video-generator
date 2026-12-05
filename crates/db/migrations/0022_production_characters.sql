-- New Characters of a Production's Story (#23): Characters its Lines name
-- that are not one of the Niche's Recurring Characters. Each gets a voice of
-- its own, kept for the whole Production (revisions and duration fits
-- included). Recurring Characters are not stored here: they always speak
-- with their Niche voice. Lines name their speaker in `lines.character`.
CREATE TABLE production_characters (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    voice_id TEXT NOT NULL,
    voice_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX production_characters_name
    ON production_characters (production_id, lower(name));
