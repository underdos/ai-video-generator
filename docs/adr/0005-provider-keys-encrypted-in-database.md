# Provider API keys are entered in the UI and stored encrypted in Postgres

The **Operator** enters provider API keys (Anthropic, fal.ai, ElevenLabs, YouTube, Telegram) through the web UI, not a `.env` file. Each key is tested against its provider before it is saved, stored encrypted with AES-256-GCM, and afterwards shown only masked. The encryption master key is the one secret kept outside the database (an environment variable on the server), so a leaked database dump exposes only ciphertext. The login password is also set in a first-run setup wizard and stored as an argon2 hash. Keys are global, not per **Niche**.

## Considered Options

- **All keys in `.env`**: simpler, and keys never touch the database, but every key change needs shell access and a restart, and keys cannot be validated at entry time. The **Operator** preferred managing keys from the UI.

## Consequences

- The master key must be backed up separately from database backups. Losing it loses no data, but every API key must be re-entered.
- The server needs only two values to boot: the database URL and the master key.

## Amendment: several Provider Accounts per provider (spec #54, 2026-12-06)

A provider can now hold several named **Provider Accounts** (for example "Pribadi" and "Kantor"), because the **Operator** has more than one account at some providers and wants to move to another one when an account runs out of credit or hits its usage limit. Everything above still holds per account: keys stay global, are tested on save, encrypted with AES-256-GCM, and shown only masked.

- Exactly one account per provider is active (a partial unique index), and every call to that provider uses it. Activating another account affects the next call, not calls in flight.
- Switching is manual. Nothing fails over to another account or provider on its own, whether for lack of credit, a usage limit, or an error.
- Each key's associated data binds its provider and account id (`<provider>:<id>`), so a ciphertext copied to another row no longer decrypts. Keys saved before accounts existed became active accounts named "Utama"; they were sealed with the provider alone and are sealed again to their account the first time Studio reads them.
- Labels are unique within a provider, ignoring case. The active account cannot be deleted while the provider has other accounts; deleting the only one leaves the provider without a key.
- The Telegram bot stays a single account.

