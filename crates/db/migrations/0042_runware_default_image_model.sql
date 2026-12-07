-- New Niches make their stills with Seedream 5.5 on Runware (spec #64,
-- ticket #68, US 10). Existing Niches keep the image model they have.
ALTER TABLE niches
    ALTER COLUMN image_model SET DEFAULT 'runware:bytedance:seedream@5.5';
