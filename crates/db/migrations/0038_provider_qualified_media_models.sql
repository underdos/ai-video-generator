-- Image and video models carry their provider (spec #54, ticket #57):
-- `fal:<endpoint>` (later `google:<model>[@variant]`), like voices since
-- 0034. Every model stored before this was a fal.ai endpoint id. Existing
-- Niches keep their models; new Niches default to FLUX.2 [dev] and
-- Seedance 1.0 Pro Fast.
UPDATE niches SET image_model = 'fal:' || image_model
    WHERE image_model NOT LIKE '%:%';
UPDATE niches SET video_model = 'fal:' || video_model
    WHERE video_model IS NOT NULL AND video_model NOT LIKE '%:%';

ALTER TABLE niches
    ALTER COLUMN image_model SET DEFAULT 'fal:fal-ai/flux-2',
    ALTER COLUMN video_model
        SET DEFAULT 'fal:fal-ai/bytedance/seedance/v1/pro/fast/image-to-video';
