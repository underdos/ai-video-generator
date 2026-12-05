-- Linking a Telegram chat needs a one-time code shown on the settings page
-- (`/start <code>`), so no stranger can link before the Operator (US 2).
ALTER TABLE telegram_settings
    ADD COLUMN link_code TEXT,
    ADD COLUMN link_code_expires_at TIMESTAMPTZ;
