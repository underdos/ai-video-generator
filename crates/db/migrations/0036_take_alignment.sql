-- Take cleanup and word alignment (#50): whether a Recorded Line's word
-- timings are an estimate (split by character count because alignment
-- failed, was unsure, or couldn't be paid for), shown as
-- "timing perkiraan" at the Recording Gate.
ALTER TABLE lines ADD COLUMN timing_estimated BOOLEAN NOT NULL DEFAULT false;
