-- The Recording Gate (#49): a pipeline step between `story` and `voices`
-- where the Operator records the Lines spoken in their own voice
-- (`operator`), the Recorded Lines.

-- Every Production gets the new step. Productions past their Story Gate
-- had nothing to record (no voice could be `operator` before this).
INSERT INTO production_steps (production_id, step, state, finished_at)
SELECT s.production_id, 'recording',
       CASE WHEN s.state = 'done' THEN 'done' ELSE 'pending' END,
       CASE WHEN s.state = 'done' THEN s.finished_at END
FROM production_steps s
WHERE s.step = 'story'
ON CONFLICT (production_id, step) DO NOTHING;

-- How many takes the Operator recorded or uploaded for a Recorded Line
-- (the last one is its voice); 0 for a Line voiced by TTS.
ALTER TABLE lines ADD COLUMN takes INTEGER NOT NULL DEFAULT 0 CHECK (takes >= 0);
