-- Generated Background Music with library fallback (spec #1, US 76-78): the
-- Niche Editor's *Musik & SFX* tab. Defaults match
-- `studio::MusicSettings::default()`.

ALTER TABLE niches
    -- Where Background Music comes from: generated with the music library
    -- as fallback, generated only, or the music library only.
    ADD COLUMN music_source TEXT NOT NULL DEFAULT 'generated_or_library'
        CHECK (music_source IN ('generated_or_library', 'generated', 'library')),
    -- How many dB the music is lowered while a Line is spoken.
    ADD COLUMN music_ducking_db SMALLINT NOT NULL DEFAULT 18
        CHECK (music_ducking_db BETWEEN 6 AND 30);

-- Where a Production's Background Music came from (NULL before this
-- migration).
ALTER TABLE stories
    ADD COLUMN music_source TEXT CHECK (music_source IN ('generated', 'library'));
