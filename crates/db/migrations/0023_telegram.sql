-- Telegram notifications and gate actions (#21, US 87–90).

-- The bot's settings: one row. The bot token itself is a provider key
-- (provider_keys, 'telegram').
CREATE TABLE telegram_settings (
    id BOOLEAN PRIMARY KEY DEFAULT true CHECK (id),
    -- Who the bot is, from getMe when the token was saved.
    bot_id BIGINT,
    bot_username TEXT,
    -- The one chat the bot answers, linked by /start.
    chat_id BIGINT,
    chat_name TEXT,
    linked_at TIMESTAMPTZ,
    -- Per-event notification toggles.
    notify_gate BOOLEAN NOT NULL DEFAULT true,
    notify_final_video BOOLEAN NOT NULL DEFAULT true,
    notify_failed BOOLEAN NOT NULL DEFAULT true,
    notify_spending BOOLEAN NOT NULL DEFAULT true,
    notify_autopilot BOOLEAN NOT NULL DEFAULT false,
    -- The web UI's address as the Operator's browser last reached it, for
    -- links in messages.
    web_url TEXT,
    -- A gate whose revision feedback (or research guidance) the next chat
    -- message answers.
    feedback_production BIGINT REFERENCES productions (id) ON DELETE SET NULL,
    feedback_gate TEXT CHECK (feedback_gate IN ('idea', 'story')),
    -- When the last daily Autopilot summary went out.
    autopilot_summary_at TIMESTAMPTZ
);

INSERT INTO telegram_settings DEFAULT VALUES;

-- Notifications waiting to go out (or gone out). Rows are written only
-- while a chat is linked and the event's toggle is on.
CREATE TABLE telegram_notifications (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot')),
    production_id BIGINT REFERENCES productions (id) ON DELETE CASCADE,
    -- The gate (kind 'gate', 'autopilot'), or the spending threshold in
    -- percent (kind 'spending').
    detail TEXT,
    -- Events that must go out once (a spending threshold per month and
    -- limit, one Autopilot approval per gate).
    dedupe_key TEXT UNIQUE,
    created_at TIMESTAMPTZ NOT NULL,
    -- Not sent before this (moves on after a failure worth retrying).
    due_at TIMESTAMPTZ NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'sent', 'skipped', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    sent_at TIMESTAMPTZ,
    error TEXT
);

CREATE INDEX telegram_notifications_pending ON telegram_notifications (id) WHERE state = 'pending';
