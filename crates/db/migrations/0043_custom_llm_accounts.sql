-- LLM Custom accounts (spec #64, ticket #66): the Operator's own
-- OpenAI-compatible endpoints. Such an account keeps where its server is
-- and which model to ask, in plain text (they aren't secrets). Its API key
-- is optional: an account without one seals an empty key.

-- E.g. http://10.0.0.5:8000/v1, always ending in /v1. Only for custom_llm.
ALTER TABLE provider_accounts ADD COLUMN base_url TEXT
    CONSTRAINT provider_accounts_base_url_check CHECK ((provider = 'custom_llm') = (base_url IS NOT NULL));
-- The model name as the server lists it under /models. Only for custom_llm.
ALTER TABLE provider_accounts ADD COLUMN model TEXT
    CONSTRAINT provider_accounts_model_check CHECK ((provider = 'custom_llm') = (model IS NOT NULL));
