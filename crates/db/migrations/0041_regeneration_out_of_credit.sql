-- out_of_credit: a regeneration at the Storyboard Gate stopped for lack of
-- credit (spec #54, US 23–24); `detail` is the activity note naming the
-- provider, the account and the provider's message. Sent with the failed
-- notifications' toggle.
ALTER TABLE telegram_notifications DROP CONSTRAINT telegram_notifications_kind_check;
ALTER TABLE telegram_notifications ADD CONSTRAINT telegram_notifications_kind_check
    CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot', 'budget', 'quality',
                    'claude_limit', 'out_of_credit'));
