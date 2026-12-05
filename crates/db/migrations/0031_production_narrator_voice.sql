-- A Production may override its Niche's Narrator voice (US 22). NULL = the
-- Niche's.
ALTER TABLE productions
    ADD COLUMN narrator_voice_id TEXT,
    ADD COLUMN narrator_voice_name TEXT;
