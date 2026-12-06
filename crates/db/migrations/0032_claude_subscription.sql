-- Claude through the Operator's subscription CLI (#46, ADR-0007).

-- Settings → Claude: one row. The subscription token itself is a provider
-- key (provider_keys, 'claude_subscription'), sealed under ADR-0005.
CREATE TABLE claude_settings (
    id BOOLEAN PRIMARY KEY DEFAULT true CHECK (id),
    -- Which way every Claude job goes.
    backend TEXT NOT NULL DEFAULT 'subscription' CHECK (backend IN ('subscription', 'api_key')),
    -- When the saved token was last found valid (its test on save, or a
    -- call that answered).
    token_checked_at TIMESTAMPTZ,
    -- The subscription's usage limit is reached until then.
    limit_until TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- An installation that already runs Claude with a saved API key keeps
-- doing so until the Operator switches; a new one starts on the
-- subscription.
INSERT INTO claude_settings (backend)
SELECT CASE WHEN EXISTS (SELECT 1 FROM provider_keys WHERE provider = 'anthropic')
            THEN 'api_key' ELSE 'subscription' END;

-- A Production whose step stopped at the subscription's usage limit: when
-- that step runs again on its own. NULL = not paused for the limit.
ALTER TABLE productions ADD COLUMN claude_limit_until TIMESTAMPTZ;

-- What a call paid another way would have cost at API prices (the CLI's
-- total_cost_usd), in micros. Information only: never summed as spending.
ALTER TABLE spending ADD COLUMN estimate_micros BIGINT CHECK (estimate_micros >= 0);

-- claude_limit: Productions paused at the usage limit, once per reset time
-- (sent with the gate notifications' toggle).
ALTER TABLE telegram_notifications DROP CONSTRAINT telegram_notifications_kind_check;
ALTER TABLE telegram_notifications ADD CONSTRAINT telegram_notifications_kind_check
    CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot', 'budget', 'quality',
                    'claude_limit'));
