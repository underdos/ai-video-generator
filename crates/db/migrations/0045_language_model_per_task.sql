-- Language model per task (spec #64, ticket #70, ADR-0008): Settings →
-- Claude & LLM gives Penulisan and Quality Check each to Claude or to the
-- active LLM Custom account. Both default to Claude. Riset always uses
-- Claude, so it has no setting.
ALTER TABLE claude_settings
    ADD COLUMN writer_model TEXT NOT NULL DEFAULT 'claude'
        CHECK (writer_model IN ('claude', 'custom_llm')),
    ADD COLUMN quality_model TEXT NOT NULL DEFAULT 'claude'
        CHECK (quality_model IN ('claude', 'custom_llm'));

-- The tokens a language model call used, when it reports them and they are
-- not priced into cost_micros: LLM Custom calls, charged $0.
ALTER TABLE spending
    ADD COLUMN prompt_tokens INTEGER CHECK (prompt_tokens >= 0),
    ADD COLUMN completion_tokens INTEGER CHECK (completion_tokens >= 0);
