-- Coded Scenes (spec #75, ticket #78): a Niche makes its Scenes from
-- generated visuals (stills and Motion Clips) or as Coded Scenes that the
-- app renders itself in headless Chromium (ADR-0009).

-- The Niche's visual source and its Coded Look. NULL `coded_look` means the
-- first preset (renderer::look::presets); only a coded Niche reads it.
ALTER TABLE niches
    ADD COLUMN visual_source TEXT NOT NULL DEFAULT 'generated'
        CHECK (visual_source IN ('generated', 'coded')),
    ADD COLUMN coded_look JSONB;

-- What a Production started with: the Niche's source and Look are read once,
-- when the Production starts, so switching the Niche never changes a running
-- Production.
ALTER TABLE productions
    ADD COLUMN visual_source TEXT NOT NULL DEFAULT 'generated'
        CHECK (visual_source IN ('generated', 'coded')),
    ADD COLUMN coded_look JSONB;

-- A coded Scene: its Scene Brief (the plan, JSON), and the asset keys of its
-- Coded Scene HTML, its 480p preview, and its full-resolution clip.
ALTER TABLE scenes
    ADD COLUMN brief JSONB,
    ADD COLUMN coded_asset TEXT,
    ADD COLUMN coded_preview_asset TEXT,
    ADD COLUMN coded_clip_asset TEXT;

-- The Render step (after Visuals): every Production gets it. Productions
-- whose Visuals are done have nothing to render (they are generated).
INSERT INTO production_steps (production_id, step, state, finished_at)
SELECT s.production_id, 'render',
       CASE WHEN s.state = 'done' THEN 'done' ELSE 'pending' END,
       CASE WHEN s.state = 'done' THEN s.finished_at END
FROM production_steps s
WHERE s.step = 'visuals'
ON CONFLICT (production_id, step) DO NOTHING;
