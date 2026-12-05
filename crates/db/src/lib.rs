//! Postgres access: connection pool, embedded migrations, and status.
//!
//! Postgres is both the database and the job queue (ADR-0003). Every crate
//! that needs the database takes a [`PgPool`] built here.

use std::time::Duration;

pub use sqlx::PgPool;
use sqlx::migrate::Migrator;
use sqlx::postgres::PgPoolOptions;

#[cfg(feature = "testing")]
pub mod testing;

/// Migrations embedded from `crates/db/migrations` at compile time.
pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

// Makes sccache recompile this crate when a migration changes (see build.rs).
include!(concat!(env!("OUT_DIR"), "/migrations_fingerprint.rs"));

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

/// Connects to Postgres, failing fast if it is unreachable.
pub async fn connect(database_url: &str) -> Result<PgPool, Error> {
    Ok(PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await?)
}

/// Applies every pending migration.
pub async fn migrate(pool: &PgPool) -> Result<(), Error> {
    MIGRATOR.run(pool).await?;
    tracing::info!(count = MIGRATOR.iter().count(), "migrations applied");
    Ok(())
}

/// What the database looks like from the app's point of view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Reachable; `pending_migrations` embedded migrations are not applied.
    Available { pending_migrations: usize },
    /// Not reachable within the check timeout.
    Unavailable,
}

/// Checks that the database answers and how many migrations are pending.
pub async fn status(pool: &PgPool) -> Status {
    match tokio::time::timeout(Duration::from_secs(2), applied_versions(pool)).await {
        Ok(Ok(applied)) => Status::Available {
            pending_migrations: MIGRATOR
                .iter()
                .filter(|m| !applied.contains(&m.version))
                .count(),
        },
        _ => Status::Unavailable,
    }
}

async fn applied_versions(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    let has_table: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL")
        .fetch_one(pool)
        .await?;
    if !has_table {
        return Ok(Vec::new());
    }
    sqlx::query_scalar("SELECT version FROM _sqlx_migrations WHERE success")
        .fetch_all(pool)
        .await
}
