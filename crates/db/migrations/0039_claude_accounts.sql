-- Claude subscription tokens as Provider Accounts (spec #54, ticket #56).
-- A usage limit belongs to the Claude account that reached it, so it moves
-- from the single claude_settings row to the account.

-- The Claude subscription behind this account has reached its usage limit
-- until then. NULL for every other provider.
ALTER TABLE provider_accounts ADD COLUMN usage_limit_until TIMESTAMPTZ;

-- The limit recorded so far was the active token's.
UPDATE provider_accounts
SET usage_limit_until = (SELECT limit_until FROM claude_settings)
WHERE provider = 'claude_subscription' AND active;

-- Each account keeps when its token was last found valid (checked_at).
ALTER TABLE claude_settings DROP COLUMN token_checked_at;
ALTER TABLE claude_settings DROP COLUMN limit_until;
