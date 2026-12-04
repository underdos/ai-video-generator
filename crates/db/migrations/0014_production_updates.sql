-- Live progress (spec #1, US 91): every change to a Production, its steps,
-- activity log, Scenes, files, or spending sends the Production's id on the
-- 'production_updates' channel (LISTEN/NOTIFY, ADR-0003). Postgres sends a
-- payload once per transaction, however many rows change.

CREATE FUNCTION notify_production_update() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    production TEXT;
BEGIN
    -- TG_ARGV[0] names the column holding the Production id.
    IF TG_OP = 'DELETE' THEN
        production := to_jsonb(OLD) ->> TG_ARGV[0];
    ELSE
        production := to_jsonb(NEW) ->> TG_ARGV[0];
    END IF;
    IF production IS NOT NULL THEN
        PERFORM pg_notify('production_updates', production);
    END IF;
    RETURN NULL;
END;
$$;

CREATE TRIGGER productions_notify AFTER INSERT OR UPDATE ON productions
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('id');
CREATE TRIGGER production_steps_notify AFTER INSERT OR UPDATE ON production_steps
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
CREATE TRIGGER production_events_notify AFTER INSERT ON production_events
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
CREATE TRIGGER production_assets_notify AFTER INSERT OR UPDATE OR DELETE ON production_assets
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
CREATE TRIGGER scenes_notify AFTER INSERT OR UPDATE OR DELETE ON scenes
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
CREATE TRIGGER spending_notify AFTER INSERT ON spending
    FOR EACH ROW EXECUTE FUNCTION notify_production_update('production_id');
