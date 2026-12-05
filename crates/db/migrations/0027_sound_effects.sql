-- Sound Effects per Scene (spec #1, US 19, 79): the Niche Editor's
-- *Musik & SFX* toggle, and the Sound Effect moments a Story marks.

-- Whether the writer marks Sound Effects and the music step makes them.
ALTER TABLE niches ADD COLUMN sound_effects BOOLEAN NOT NULL DEFAULT true;

-- A Sound Effect moment in a Scene, as the writer marked it. Rewritten
-- with the Scene's Story; the music step generates `asset`.
CREATE TABLE sound_effects (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scene_id BIGINT NOT NULL REFERENCES scenes (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    -- What it sounds like, e.g. 'Pintu besi berderit'.
    description TEXT NOT NULL,
    -- The Line of the Scene it plays with (0 = the first) and the word of
    -- that Line it lands on (NULL = as the Line starts).
    line_position INTEGER NOT NULL CHECK (line_position >= 0),
    word TEXT,
    duration_ms INTEGER NOT NULL CHECK (duration_ms > 0),
    -- The generated sound's asset key.
    asset TEXT,
    -- Why the provider refused to make it; it is then left out.
    error TEXT,
    UNIQUE (scene_id, position)
);
