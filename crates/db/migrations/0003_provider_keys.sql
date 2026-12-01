-- Provider API keys (ADR-0005): entered in the UI, tested against the
-- provider before saving, stored with AES-256-GCM under the master key from
-- the environment. Neither the key nor any part of it is stored in plaintext.

CREATE TABLE provider_keys (
    -- Provider slug: anthropic, fal, elevenlabs, youtube.
    provider TEXT PRIMARY KEY,
    -- 96-bit AES-GCM nonce, fresh for every save.
    nonce BYTEA NOT NULL,
    -- AES-256-GCM ciphertext and tag; the provider slug is the associated data.
    ciphertext BYTEA NOT NULL,
    -- Share of the provider's quota in use when the key was last checked.
    quota_used_percent SMALLINT CHECK (quota_used_percent BETWEEN 0 AND 100),
    checked_at TIMESTAMPTZ NOT NULL
);
