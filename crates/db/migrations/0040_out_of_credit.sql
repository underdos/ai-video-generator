-- Spec #54, US 23-25: a Production stopped because a provider's active
-- account ran out of credit ("Kredit habis"). Set together while the
-- Production is failed for that reason; cleared by Coba lagi.
ALTER TABLE productions
    ADD COLUMN out_of_credit_provider TEXT,
    -- The active account's label when it stopped; NULL without an account.
    ADD COLUMN out_of_credit_account TEXT,
    -- The provider's own message.
    ADD COLUMN out_of_credit_message TEXT,
    -- The Scene (1-based) the step was making, when it was making one.
    ADD COLUMN out_of_credit_scene INTEGER;
