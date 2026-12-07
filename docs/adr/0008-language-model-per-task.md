# Language model per task

Penulisan (Story writing, Story check and fit, Publish Kit) and the vision Quality Check each go to **Claude** or to **LLM Custom**: the Operator's own language model on an OpenAI-compatible endpoint (vLLM, Ollama's OpenAI endpoint, llama.cpp server, LM Studio). The Operator picks one per task in Settings → Claude & LLM. Riset (Ideas from trend research with web search) always uses Claude. Claude is the default for both tasks. Nothing switches between Claude and LLM Custom automatically.

The Operator wants to move writing to servers they run themselves, and to keep Claude where a small local model is weaker or can't do the job.

This extends [ADR-0007](0007-claude-through-the-subscription-cli.md): Claude still runs on the backend chosen there (subscription CLI or API key). [ADR-0001](0001-rust-orchestrator-external-ai-apis.md) and [ADR-0005](0005-provider-keys-encrypted-in-database.md) stay. LLM Custom endpoints are Provider Accounts with a base URL and model in plain columns and an optional key, encrypted like every other key.

## How it runs

- **One router.** `providers::language_models::LanguageModels` holds, per capability, a Claude adapter (`ClaudeBackends`) and an LLM Custom adapter. Each step reads which model the Operator chose for its task *now*, once per call: that one reading decides the concurrency slot, the Monthly Spending Limit hold and the adapter the call goes to (`on_model`), so a switch in Settings mid-step can't send a Claude call past the hold. A change in Settings reaches the next call. A Production keeps no copy of the choice; this matches how accounts behave.
- **Riset stays on Claude.** The trend sources and `propose_ideas` never go to LLM Custom. Research needs web search, which an OpenAI-compatible endpoint doesn't offer.
- **Same prompts, same schemas.** The writer prompts, JSON schemas and answer parsers live once, in `providers::writer::prompts`, and the Quality Check prompt, verdict schema and parser in `providers::quality::prompts`. Claude's HTTP adapter, the Claude CLI and the LLM Custom adapters all use them. The LLM Custom adapters send them to `POST {base}/chat/completions` with `response_format: {type: "json_schema", json_schema: {name, schema, strict: true}}`, with a 10-minute timeout.
- **Quality Check on LLM Custom.** The visual goes in the user message as an `image_url` data URL. Before Quality Check moves to LLM Custom, the active account's model must judge a built-in test image; any verdict passes, and a refusal or an answer that isn't a verdict keeps Quality Check on Claude with the server's message. Activating another LLM Custom account afterwards doesn't re-run the test.
- **Errors.** An answer that isn't JSON, or doesn't match the schema, is retryable, so the step's normal attempts apply. So are a refused connection, a timeout, 429 and 5xx. 401/403 is fatal. The messages name the account: "LLM Custom “<label>” tidak bisa dihubungi: <message>", "LLM Custom “<label>” menjawab bukan JSON yang valid".
- **Cost.** Every LLM Custom call is charged $0 under `custom_llm`, with the prompt and completion tokens from `usage` kept in the ledger. Such calls are never held by the Monthly Spending Limit.
- **The Claude usage-limit pause** applies only to calls that went to Claude. LLM Custom never reports one.
- **Deleting the last LLM Custom account** is refused while either task uses LLM Custom.

## Considered Options

- **Automatic fallback** from LLM Custom to Claude when the server is down: rejected. It would spend money or subscription quota the Operator didn't choose to spend, and hide that the server is down. The step retries, then stops with a clear message, and the Operator presses "Coba lagi".
- **One global switch for every language-model job:** rejected. Quality Check needs a model that reads images, which many local models can't, and research needs web search.
- **Native APIs (Ollama `/api/chat`, the Gemini API as a writer):** out of scope. OpenAI-compatible chat completions with JSON schema output covers the servers the Operator runs.
- **A copy of the choice per Production:** rejected. Steps read the current setting, as they read the active account.

## Consequences

- A small model that can't follow the schema fails its step after the normal attempts. The Operator moves Penulisan back to Claude.
- A server on the same machine as the Docker container must be reached by the host's address, not `localhost` (see the user manual).
- A model that can't read images can't take the Quality Check: the image test refuses it in Settings. One that passes the test but judges poorly is the Operator's call to move back to Claude.
