-- The Render step of a coded Production (spec #75, ticket #82): how fast it
-- rendered (render time / video duration, over all its Scenes) and the
-- resolution it chose from the last coded Production's ratio. The next coded
-- Production reads the latest ratio.
ALTER TABLE productions
    ADD COLUMN render_ratio DOUBLE PRECISION,
    ADD COLUMN render_short_side INTEGER,
    -- The last coded Production's ratio it chose the resolution from.
    ADD COLUMN render_basis_ratio DOUBLE PRECISION;

-- Each Scene's own ratio, for the Production page.
ALTER TABLE scenes
    ADD COLUMN render_ratio DOUBLE PRECISION;
