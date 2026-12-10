-- coded_autopilot: Autopilot passed the Coded Scenes Gate and a Scene became
-- a Title Card (spec #75, ticket #85, US 37). Said at once, not in the daily
-- summary, because the Operator should look at it. Sent with the gate
-- notifications' toggle.
ALTER TABLE telegram_notifications DROP CONSTRAINT telegram_notifications_kind_check;
ALTER TABLE telegram_notifications ADD CONSTRAINT telegram_notifications_kind_check
    CHECK (kind IN ('gate', 'final_video', 'failed', 'spending', 'autopilot', 'budget', 'quality',
                    'claude_limit', 'out_of_credit', 'coded_autopilot'));
