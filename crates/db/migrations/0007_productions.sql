-- Productions (spec #1, Production pipeline): the making of one Final Video
-- from one Idea, as a persisted state machine, plus what each pipeline step
-- records (Story, voices, stills, files, Publish Kit).

-- Ideas: candidate video concepts for a Niche. Slice 1 only has the
-- Operator's own ('manual'); research adds its own origin and evidence.
CREATE TABLE ideas (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    niche_id BIGINT NOT NULL REFERENCES niches (id) ON DELETE CASCADE,
    text TEXT NOT NULL CHECK (text <> ''),
    origin TEXT NOT NULL CHECK (origin IN ('manual')),
    created_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE productions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    niche_id BIGINT NOT NULL REFERENCES niches (id) ON DELETE CASCADE,
    idea_id BIGINT NOT NULL REFERENCES ideas (id),
    -- Made entirely with stand-in providers; spends nothing.
    dry_run BOOLEAN NOT NULL,
    -- The Format and Video Budget in force: the Niche's defaults at start,
    -- or the Operator's per-Production overrides.
    aspect_ratio TEXT NOT NULL CHECK (aspect_ratio IN ('9:16', '16:9')),
    duration_seconds INTEGER NOT NULL CHECK (duration_seconds BETWEEN 15 AND 180),
    video_budget_cents BIGINT NOT NULL CHECK (video_budget_cents > 0),
    -- queued: waiting for a worker; running; waiting: paused at a Review
    -- Gate or for a decision; done; failed.
    status TEXT NOT NULL CHECK (status IN ('queued', 'running', 'waiting', 'done', 'failed')),
    -- The pipeline step the Production is at (see studio::Step).
    step TEXT NOT NULL,
    error TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ
);

CREATE INDEX productions_by_status ON productions (status, id);

-- Progress of every pipeline step of a Production, one row per step.
CREATE TABLE production_steps (
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    step TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'running', 'waiting', 'done', 'failed')),
    -- A short note for the Operator, e.g. '14 Line · 0:58' or the error.
    detail TEXT,
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    PRIMARY KEY (production_id, step)
);

-- The activity log of a Production, newest last.
CREATE TABLE production_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    step TEXT NOT NULL,
    message TEXT NOT NULL,
    at TIMESTAMPTZ NOT NULL
);

CREATE INDEX production_events_by_production ON production_events (production_id, id);

-- The Story of a Production.
CREATE TABLE stories (
    production_id BIGINT PRIMARY KEY REFERENCES productions (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    mood TEXT NOT NULL,
    -- Set by the music step: the Background Music asset key.
    music_asset TEXT,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE scenes (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    production_id BIGINT NOT NULL REFERENCES stories (production_id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    visual_description TEXT NOT NULL,
    -- 'animated_still' (Slice 1) or 'motion_clip' (Slice 4).
    visual_kind TEXT NOT NULL DEFAULT 'animated_still'
        CHECK (visual_kind IN ('animated_still', 'motion_clip')),
    -- Set by voicing: the length of the Scene's voiced Lines (ADR-0004).
    duration_ms INTEGER CHECK (duration_ms > 0),
    -- Set by the storyboard step: the still's asset key.
    still_asset TEXT,
    UNIQUE (production_id, position) DEFERRABLE INITIALLY IMMEDIATE
);

CREATE TABLE lines (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    scene_id BIGINT NOT NULL REFERENCES scenes (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    -- NULL for the Narrator, else the Character's name.
    character TEXT,
    text TEXT NOT NULL,
    -- Set by voicing: audio length, start within the Scene, and per-word
    -- timings [{"word", "start_ms", "end_ms"}] relative to the Line.
    duration_ms INTEGER CHECK (duration_ms > 0),
    start_ms INTEGER CHECK (start_ms >= 0),
    words JSONB,
    voice_asset TEXT,
    UNIQUE (scene_id, position) DEFERRABLE INITIALLY IMMEDIATE
);

-- Files a Production made, stored under the asset directory. 'working'
-- files (voices, stills, music) expire; 'final' ones (Final Video,
-- thumbnail) are kept forever.
CREATE TABLE production_assets (
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    -- Path relative to the Production's directory, e.g. 'scene-12/still.png'.
    key TEXT NOT NULL CHECK (key <> ''),
    kind TEXT NOT NULL CHECK (kind IN ('working', 'final')),
    bytes BIGINT NOT NULL CHECK (bytes >= 0),
    created_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (production_id, key)
);

CREATE TABLE publish_kits (
    production_id BIGINT PRIMARY KEY REFERENCES productions (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    hashtags TEXT[] NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL
);
