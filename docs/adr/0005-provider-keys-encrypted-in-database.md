# Provider API keys are entered in the UI and stored encrypted in Postgres

The **Operator** enters provider API keys (Anthropic, fal.ai, ElevenLabs, YouTube, Telegram) through the web UI, not a `.env` file. Each key is tested against its provider before it is saved, stored encrypted with AES-256-GCM, and afterwards shown only masked. The encryption master key is the one secret kept outside the database (an environment variable on the server), so a leaked database dump exposes only ciphertext. The login password is also set in a first-run setup wizard and stored as an argon2 hash. Keys are global, not per **Niche**.

## Considered Options

- **All keys in `.env`**: simpler, and keys never touch the database, but every key change needs shell access and a restart, and keys cannot be validated at entry time. The **Operator** preferred managing keys from the UI.

## Consequences

- The master key must be backed up separately from database backups. Losing it loses no data, but every API key must be re-entered.
- The server needs only two values to boot: the database URL and the master key.
