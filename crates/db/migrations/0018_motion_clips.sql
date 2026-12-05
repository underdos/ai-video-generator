-- Motion Clips, the Video Budget estimate, and Downgrade (spec #1, US 60,
-- 62, 65, 66, 70, 72).

ALTER TABLE niches
    -- fal.ai video model endpoint id for Motion Clips; NULL makes every
    -- Scene an Animated Still.
    ADD COLUMN video_model TEXT DEFAULT 'fal-ai/kling-video/v2.1/standard/image-to-video'
        CHECK (video_model <> '');

ALTER TABLE scenes
    -- The Video Budget turned this planned Motion Clip into an Animated
    -- Still.
    ADD COLUMN downgraded BOOLEAN NOT NULL DEFAULT false,
    -- The Operator chose the visual kind at the Storyboard Gate; such
    -- Scenes are Downgraded last.
    ADD COLUMN visual_kind_chosen BOOLEAN NOT NULL DEFAULT false,
    -- Asset keys of the Motion Clip's files, in playing order (a Scene
    -- longer than the model's longest clip takes several).
    ADD COLUMN clip_assets TEXT[] NOT NULL DEFAULT '{}';

ALTER TABLE productions
    -- The first Video Budget estimate (spent + every planned Motion Clip),
    -- before any Downgrade; NULL until the visuals are planned at the
    -- Storyboard step.
    ADD COLUMN first_estimate_micros BIGINT CHECK (first_estimate_micros >= 0);
