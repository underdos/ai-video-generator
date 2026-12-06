-- Azure Speech as a second voice provider (spec #41, ticket #47).

-- The region an Azure Speech key works in (e.g. southeastasia). Plain
-- config, not a secret (ADR-0005 keeps only the key encrypted). NULL for
-- providers whose keys work everywhere.
ALTER TABLE provider_keys ADD COLUMN region TEXT;

-- Voices are stored together with their provider: `elevenlabs:<id>`,
-- `azure:<voice name>`, or `operator`. Every voice stored before this was
-- an ElevenLabs voice id.
UPDATE niches SET narrator_voice_id = 'elevenlabs:' || narrator_voice_id
    WHERE narrator_voice_id <> '' AND narrator_voice_id NOT LIKE '%:%'
      AND narrator_voice_id <> 'operator';
UPDATE productions SET narrator_voice_id = 'elevenlabs:' || narrator_voice_id
    WHERE narrator_voice_id <> '' AND narrator_voice_id NOT LIKE '%:%'
      AND narrator_voice_id <> 'operator';
UPDATE recurring_characters SET voice_id = 'elevenlabs:' || voice_id
    WHERE voice_id <> '' AND voice_id NOT LIKE '%:%' AND voice_id <> 'operator';
UPDATE production_characters SET voice_id = 'elevenlabs:' || voice_id
    WHERE voice_id <> '' AND voice_id NOT LIKE '%:%' AND voice_id <> 'operator';
