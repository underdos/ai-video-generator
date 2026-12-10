-- Claude writes the Coded Scenes and the app checks them (spec #75, ticket
-- #84). Where each Scene stands in its loop (write, check, fix), how many
-- fixes it had, how many Claude calls it took, why each check failed, and
-- the reason it became a Title Card.
ALTER TABLE scenes
    ADD COLUMN coded_state TEXT
        CHECK (coded_state IN ('writing', 'checking', 'fixing', 'ready', 'title_card')),
    ADD COLUMN coded_fixes INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN coded_calls INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN coded_reasons TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN coded_note TEXT;
