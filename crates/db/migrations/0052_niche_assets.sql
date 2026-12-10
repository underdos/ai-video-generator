-- The Niche asset library for Coded Scenes (spec #75, ticket #83, US 11-13):
-- the Operator's own logo, images and .glb models, each with a description.
-- Claude sees the name, kind and description; the file lives under DATA_DIR
-- (niches/<niche>/<file>).
CREATE TABLE niche_assets (
    id BIGSERIAL PRIMARY KEY,
    niche_id BIGINT NOT NULL REFERENCES niches (id) ON DELETE CASCADE,
    -- What a Scene writes (`./assets/<name>`): unique within the Niche.
    name TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('logo', 'image', 'model')),
    description TEXT NOT NULL,
    size_bytes BIGINT NOT NULL,
    -- The stored file under the Niche's directory.
    file TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (niche_id, name)
);

-- Which assets a Coded Scene's code names. Written when the code is stored;
-- the delete warning reads it, and so does the renderer's allow-list.
CREATE TABLE scene_niche_assets (
    scene_id BIGINT NOT NULL REFERENCES scenes (id) ON DELETE CASCADE,
    asset_id BIGINT NOT NULL REFERENCES niche_assets (id) ON DELETE CASCADE,
    PRIMARY KEY (scene_id, asset_id)
);
CREATE INDEX scene_niche_assets_asset ON scene_niche_assets (asset_id);
