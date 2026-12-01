-- Niches (spec #1, US 9–11, 14, 15, 17): the Operator's standing content
-- directions and their defaults.

CREATE TABLE niches (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL CHECK (name <> ''),
    content_direction TEXT NOT NULL CHECK (content_direction <> ''),
    -- 'id' (Bahasa Indonesia) or 'en' (English).
    language TEXT NOT NULL CHECK (language IN ('id', 'en')),
    -- Default Format.
    aspect_ratio TEXT NOT NULL CHECK (aspect_ratio IN ('9:16', '16:9')),
    duration_seconds INTEGER NOT NULL CHECK (duration_seconds BETWEEN 15 AND 180),
    -- Content Rules: topics this Niche never produces, on top of the fixed rules.
    avoid_list TEXT[] NOT NULL DEFAULT '{}',
    -- Video Budget: the most one Production may spend, in US cents.
    video_budget_cents BIGINT NOT NULL CHECK (video_budget_cents > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

-- Story Template: the beats every Story of the Niche follows, in order.
CREATE TABLE niche_story_beats (
    niche_id BIGINT NOT NULL REFERENCES niches (id) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 0),
    name TEXT NOT NULL CHECK (name <> ''),
    description TEXT NOT NULL,
    optional BOOLEAN NOT NULL,
    PRIMARY KEY (niche_id, position)
);
