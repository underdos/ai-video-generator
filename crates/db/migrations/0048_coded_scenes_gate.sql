-- The Coded Scenes gate (spec #75, ticket #81): after Visuals, a coded
-- Production waits for the Operator to play every Coded Scene and approve
-- the set. Per Niche it is Manual or Autopilot like the other Review Gates.
ALTER TABLE niches
    ADD COLUMN coded_scenes_gate_autopilot BOOLEAN NOT NULL DEFAULT FALSE;

-- A Scene made as a flagged Title Card (a Downgrade, or the Operator's
-- choice). The gate lists it; the tickets that make Title Cards set it.
ALTER TABLE scenes
    ADD COLUMN title_card BOOLEAN NOT NULL DEFAULT FALSE;
