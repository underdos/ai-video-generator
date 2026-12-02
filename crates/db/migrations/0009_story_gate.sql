-- Story Gate (spec #1, US 42–50): the Story Template beat and short title of
-- every Scene, the automatic checks of a written Story, revisions the
-- Operator asks for, and Productions the Operator rejects.

-- Which Story Template beat a Scene plays (NULL when the writer named none),
-- and a few words naming the Scene, e.g. 'Jembatan kosong'.
ALTER TABLE scenes
    ADD COLUMN beat TEXT,
    ADD COLUMN title TEXT NOT NULL DEFAULT '';

-- The language-model check of the written Story (Content Rules and factual
-- claims). NULL checked_at: not checked yet.
ALTER TABLE stories
    ADD COLUMN rule_violations TEXT[],
    -- [{"claim": "...", "supported": true}]
    ADD COLUMN factual_claims JSONB,
    ADD COLUMN checked_at TIMESTAMPTZ,
    -- The Operator edited the Story after it was checked.
    ADD COLUMN edited_after_check BOOLEAN NOT NULL DEFAULT false;

-- Revisions the Operator asked for at the Story Gate, numbered per
-- Production from 1. 'pending': the writer is on it; 'done': the revised
-- Story replaced the old one; 'cancelled': the Operator withdrew it.
CREATE TABLE story_revisions (
    production_id BIGINT NOT NULL REFERENCES productions (id) ON DELETE CASCADE,
    number INTEGER NOT NULL CHECK (number > 0),
    feedback TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'done', 'cancelled')),
    requested_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ,
    PRIMARY KEY (production_id, number)
);

-- At most one revision in progress per Production.
CREATE UNIQUE INDEX story_revisions_one_pending ON story_revisions (production_id)
    WHERE state = 'pending';

-- rejected: the Operator rejected it at a Review Gate; it ends there.
ALTER TABLE productions DROP CONSTRAINT productions_status_check;
ALTER TABLE productions ADD CONSTRAINT productions_status_check
    CHECK (status IN ('queued', 'running', 'waiting', 'done', 'failed', 'rejected'));
