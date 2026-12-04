-- Character References of new Characters (#24, spec #1 US 56): made in the
-- Storyboard step before the stills, stored as a Working File of the
-- Production, and regenerable at the Storyboard Gate. Recurring Characters
-- reuse the reference kept on `recurring_characters`, locked.
ALTER TABLE production_characters
    -- Asset key of the Character Reference; NULL until made.
    ADD COLUMN reference_asset TEXT,
    -- Counts every reference made, so each file has its own key.
    ADD COLUMN reference_version INTEGER NOT NULL DEFAULT 0,
    -- The Operator asked for a new reference at the Storyboard Gate.
    ADD COLUMN reference_regenerating BOOLEAN NOT NULL DEFAULT false,
    -- Why the latest regeneration failed.
    ADD COLUMN reference_error TEXT;

CREATE TRIGGER production_characters_notify
    AFTER INSERT OR UPDATE OR DELETE ON production_characters
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
