# Postgres is both the database and the job queue

All state lives in Postgres, and background work (research runs, **Scene** generation, retries, **Schedules**) is queued in Postgres tables claimed with `SELECT … FOR UPDATE SKIP LOCKED`. There is no Redis or separate message broker. Progress reaches the UI through `LISTEN/NOTIFY`. Generated files (images, audio, video) live on local disk behind a storage trait, not in the database.

## Considered Options

- **SQLite + local disk**: simplest to run and back up, but one video fans out into many parallel **Scene** jobs that all write status and spending at once, and SQLite allows only one writer at a time. It also offers no queue or push-notification primitives.
- **Postgres + Redis/broker queue**: a second stateful service to run and back up, with no benefit at single-**Operator** scale. Keeping jobs in Postgres also lets a job claim and a spending check run in one transaction, which keeps the **Monthly Spending Limit** exact.
