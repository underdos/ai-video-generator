-- The spending ledger: the cost of every provider call (spec #1, Modules ›
-- Spending ledger). Stand-ins record their calls too, at zero cost.

CREATE TABLE spending (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- What the money was spent for. Research runs belong to a Niche only.
    production_id BIGINT REFERENCES productions (id) ON DELETE SET NULL,
    niche_id BIGINT REFERENCES niches (id) ON DELETE SET NULL,
    -- Provider slug (anthropic, fal, elevenlabs, youtube) and capability
    -- slug (writing, speech, image, music, ...).
    provider TEXT NOT NULL,
    capability TEXT NOT NULL,
    -- The pipeline step that made the call, e.g. 'voices'.
    step TEXT NOT NULL,
    -- US dollars in millionths ("micros").
    cost_micros BIGINT NOT NULL CHECK (cost_micros >= 0),
    note TEXT NOT NULL DEFAULT '',
    recorded_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX spending_by_production ON spending (production_id);
CREATE INDEX spending_by_time ON spending (recorded_at);
