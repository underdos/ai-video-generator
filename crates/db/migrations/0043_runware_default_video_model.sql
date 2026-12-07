-- New Niches make their Motion Clips with Seedance 1.0 Pro Fast on Runware
-- (spec #64, ticket #69, US 10). Existing Niches keep the video model they
-- have, including none.
ALTER TABLE niches
    ALTER COLUMN video_model SET DEFAULT 'runware:bytedance:2@2';
