-- Trend research and the Idea Gate (spec #1, US 23–27, 37–40): a Production
-- started from research has no Idea until the Operator picks one of the
-- researched Ideas, each with Trend Evidence and three scores.

-- Ideas below a Niche's Novelty threshold (0–100) are discarded.
ALTER TABLE niches
    ADD COLUMN novelty_threshold SMALLINT NOT NULL DEFAULT 40
        CHECK (novelty_threshold BETWEEN 0 AND 100);

-- A Production started from research waits for its Idea at the Idea Gate.
ALTER TABLE productions ALTER COLUMN idea_id DROP NOT NULL;

-- One research run of a Production, numbered from 1: the first when it
-- starts, another each time the Operator rejects the Ideas and asks again.
CREATE TABLE idea_research (
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    round INTEGER NOT NULL CHECK (round > 0),
    -- The Operator's guidance for this run, if any.
    guidance TEXT,
    -- Where the run is: a trend source slug ('web_search', 'youtube'),
    -- 'scoring', 'composing', or 'done'. NULL: not started yet.
    stage TEXT,
    -- How many past videos of the Niche Novelty was judged against.
    past_videos INTEGER,
    -- How many proposed Ideas fell below the Novelty threshold.
    discarded INTEGER,
    started_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    PRIMARY KEY (production_id, round)
);

-- What each trend source found in a research run. Recorded once per source,
-- so a retried run never asks (or pays) a source twice.
CREATE TABLE research_sources (
    production_id BIGINT NOT NULL,
    round INTEGER NOT NULL,
    -- 'web_search' or 'youtube'.
    source TEXT NOT NULL,
    -- [{"kind", "title", "url", "note"}]; empty when the source failed.
    signals JSONB NOT NULL DEFAULT '[]',
    -- Pages or videos the source looked at.
    sources_read INTEGER NOT NULL DEFAULT 0,
    -- Why the source gave nothing (no key, quota used up, refused).
    error TEXT,
    recorded_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (production_id, round, source),
    FOREIGN KEY (production_id, round) REFERENCES idea_research (production_id, round)
        ON DELETE CASCADE
);

-- Researched Ideas: proposed by a research run of a Production, with their
-- scores (0–100) and Trend Evidence. 'proposed': offered at the Idea Gate;
-- 'chosen': the Production's Idea; 'rejected': the Operator turned it down.
ALTER TABLE ideas DROP CONSTRAINT ideas_origin_check;
ALTER TABLE ideas
    ADD CONSTRAINT ideas_origin_check CHECK (origin IN ('manual', 'research')),
    ADD COLUMN production_id BIGINT REFERENCES productions (id) ON DELETE CASCADE,
    ADD COLUMN research_round INTEGER,
    ADD COLUMN angle TEXT NOT NULL DEFAULT '',
    ADD COLUMN source_label TEXT NOT NULL DEFAULT '',
    ADD COLUMN trend_score SMALLINT CHECK (trend_score BETWEEN 0 AND 100),
    ADD COLUMN niche_fit_score SMALLINT CHECK (niche_fit_score BETWEEN 0 AND 100),
    ADD COLUMN novelty_score SMALLINT CHECK (novelty_score BETWEEN 0 AND 100),
    -- [{"kind", "text", "url"}]
    ADD COLUMN evidence JSONB NOT NULL DEFAULT '[]',
    ADD COLUMN reasoning TEXT NOT NULL DEFAULT '',
    -- The Operator reworded it at the Idea Gate.
    ADD COLUMN edited BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN state TEXT CHECK (state IN ('proposed', 'chosen', 'rejected'));

CREATE INDEX ideas_by_research ON ideas (production_id, research_round);
