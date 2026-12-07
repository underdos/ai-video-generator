# Code review of spec #64 (spec/4-runware-custom-llm vs spec/3-google-media-accounts), 2026-12-07

Fix everything under "Fix". The "Keep" items are accepted, so don't change them. File:line references come from the review at 9159aa0 and may have shifted slightly.

## Fix: behaviour

1. **No double billing for Runware stills.**
   - The research note says "Don't resend a task whose connection dropped. Poll it by `taskUUID` instead". Today, when a still's connection drops or the 180 s client timeout fires, the step retry calls `image/runware.rs:162` again, and that sends a new `taskUUID` (`runware.rs:102-105`).
   - Make stills follow the same rule as clips:
     - remember the still's `taskUUID` across the retry;
     - after a dropped connection or timeout, poll it;
     - on `taskNotFound`, resend once under the same `taskUUID`. Runware refuses duplicates with `conflictTaskUUID`.
   - Build this once in `providers::runware` and use it from both the image and video adapters (see item 6).
   - Add a mock-server test in which the connection drops on a still and the mock sees exactly one submit.
2. **A 5xx or no answer on a clip submit must not forget the clip** (`video/runware.rs:242-245`, `:276-281`).
   - A 500/503/504, or no answer at all, is ambiguous: Runware may already have the task. Keep the `taskUUID` remembered, so the retry polls it, or resends it under the same `taskUUID`.
   - Only a clear 4xx refusal (400, 401, 402, 403) forgets it.
   - Test: a 503 on submit, then a retry; the mock sees the same `taskUUID`, and never two different ones.
3. **Read the per-task choice once per step.**
   - Today `paid_language` (`studio/src/pipeline/mod.rs:424`) reads `writer_model`/`quality_model` to decide the spending hold and the concurrency slot, and the router reads it again (`providers/src/language_models.rs:177`). A switch between the two reads lets a Claude call run with no Monthly Spending Limit check and no Anthropic slot.
   - Resolve the choice once, and pass the result on to the router. For example, the router takes the resolved choice, or it returns the choice it used along with the call. Remove the separate choice-to-provider mapping (`pipeline/mod.rs:425`) so there is one.
   - Add a Studio test that the spending hold and the call follow the same choice.
4. **Google Free Tier hint without the repeated URL** (`providers/src/google.rs` `refusal()`). Google's own message ends with `https://ai.dev/rate-limit`. When the message already contains that URL, append only " Upgrade tier Google (perlu billing aktif)."; otherwise keep the full hint. Update the tests.
5. **ADR-0008 is out of date** (`docs/adr/0008-language-model-per-task.md:30`): Quality Check on LLM Custom has shipped (#71). Describe it as it is now.

## Fix: standards and duplication

6. **One Runware task flow.**
   - The `Polling` struct, `with_polling`, the poll loop, `model(air)` and the download-then-tag step are repeated in `image/runware.rs:89–225` and `video/runware.rs:135–328`. Move them into `providers::runware`, together with the remembered-task logic from items 1–2.
   - `task_over` (`video/runware.rs:392`) uses the shared retryable-codes list in `runware.rs:24`.
   - Fold `Runware::run`/`Runware::response` (`runware.rs:94,121`) into what they wrap if they then only convert errors.
7. **One file-type to MIME helper.** It is written three times: `fal.rs:223` (`data_uri`, imported by the Runware adapters), `quality::prompts::media_type`, and `image::extension`. Make one shared helper in a neutral module, not `fal`, and use it everywhere.
8. **LLM Custom adapters share their shell.**
   - `OpenAiCompatWriter` and `OpenAiCompatQuality` repeat the struct, `Debug`, `new` and `with_timeout`; share them.
   - The check "nothing to Quality Check: no image" appears 3 times; keep one.
   - `call_failed` repeats the status mapping of `From<CallError>` (`openai_compat.rs:335`); use one mapping.
   - Remove the unused `Role::Assistant` (`openai_compat.rs:160`).
9. **No prompt edit inside an adapter.**
   - `claude/cli.rs:677` runs `prompts::prompt(request).replace("above", "listed")`. Give the shared prompt builder a parameter, or a variant, for the CLI's wording, so the text lives in `quality::prompts`.
   - Rename one of the two `Ask` types (`writer::prompts::Ask` and `claude.rs:158`) so the names don't clash.
10. **Studio LLM Custom accounts reuse the account code.**
    - `studio/src/custom_llm.rs` re-implements `add_provider_account` and needs ten `api_keys` internals made `pub(crate)`. Route it through the shared add/replace path, with the base URL and model as provider-specific extras, and drop the visibility changes that are no longer needed.
    - Bind `custom_llm_in_use`'s `'custom_llm'` (`claude_settings.rs:97`) from `Provider::CustomLlm.slug()`.
    - Key `writer_model`/`quality_model` reads and writes by the task, the `LanguageTask` enum, instead of parallel functions (`claude_settings.rs:44–46,79,218–219`). Keep the DB column names.
11. **Glossary.** `GLOSSARY.md` says to avoid "self-hosted LLM". Reword "self-hosted model(s)" in `openai_compat/writer.rs:26`, `openai_compat/quality.rs:21` and `studio/src/claude_settings.rs:291`.
12. **Web.**
    - In the new or changed UI code of this spec (`settings_claude.rs:107,110,114,127,155,162,276`, and the LLM Custom form in `provider_accounts.rs`), use the design tokens where they exist: `--text-sm`, `--text-xs`, `--space-3`, `--space-4`. Leave older pages alone.
    - `IMAGE_MENU_GROUPS` in `niche_style.rs` matches providers by display name, and `IMAGE_MENU_OPTIONS` repeats ids from `IMAGE_MODELS`. Derive the groups and options from the model lists and the provider type.
    - The same success handler is written three times (`provider_accounts.rs:710,904,943`); keep one.
    - Use one verb for testing: "Mengetes…", as in "Tes & simpan". `settings_claude.rs:261` says "Menguji…".

## Keep (accepted, no change)

- Screen-root `data-pencil-id`s (`taBso`, `BtCy5`, `u1dxVa`) not carried. Earlier pages are mixed on this.
- The names `LanguageModel`/`writer_model`/`quality_model`.
- Migration 0045 bundling the per-task columns and the spending token columns. It isn't deployed yet, so renumbering isn't needed, and edits to it are fine.
- `KeyStore` answering `language_model`/`custom_llm`.
- `ProviderAccount.base_url`/`model` as optional fields.
- `OpenAiCompatWriter::propose_ideas` returning an error, because the router never sends research there. Add a one-line comment saying so.
- Every implementer decision listed in `docs/agents/spec-4/PROGRESS.md`.
