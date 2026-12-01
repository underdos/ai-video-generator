-- The duration-fit loop (ADR-0004): how many times the voiced Story was
-- trimmed or extended to land within ±10% of the Format's duration. Kept
-- so a resumed voicing step never revises (and pays) past its limit.
ALTER TABLE stories ADD COLUMN fits INTEGER NOT NULL DEFAULT 0 CHECK (fits >= 0);
