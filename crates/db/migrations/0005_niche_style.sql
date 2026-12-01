-- Niche style and voice (spec #1, US 12, 13, 18, 19, 80): the Niche
-- Editor's *Gaya & Suara* tab. Defaults match `studio::NicheStyle::default()`.

ALTER TABLE niches
    -- Visual style preset for Character References, stills, and Motion Clips.
    ADD COLUMN visual_style TEXT NOT NULL DEFAULT 'cinematic-dark'
        CHECK (visual_style IN ('cinematic-dark', 'watercolor', 'anime-noir', 'documentary')),
    -- fal.ai image model endpoint id.
    ADD COLUMN image_model TEXT NOT NULL DEFAULT 'fal-ai/flux-pro/v1.1'
        CHECK (image_model <> ''),
    -- Narrator voice: ElevenLabs voice id and the name it had when chosen.
    ADD COLUMN narrator_voice_id TEXT CHECK (narrator_voice_id <> ''),
    ADD COLUMN narrator_voice_name TEXT,
    ADD COLUMN captions BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN caption_style TEXT NOT NULL DEFAULT 'bold-pop'
        CHECK (caption_style IN ('bold-pop', 'minimal', 'karaoke')),
    -- Absolute path of the local, mood-tagged music library on the server.
    ADD COLUMN music_folder TEXT CHECK (music_folder <> ''),
    ADD CONSTRAINT niches_narrator_voice_complete
        CHECK ((narrator_voice_id IS NULL) = (narrator_voice_name IS NULL));
