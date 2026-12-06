//! Throwaway Postgres databases for tests.
//!
//! Each [`TestDb`] is a freshly created, uniquely named, empty database on the
//! server named by `TEST_DATABASE_URL` (default
//! `postgres://postgres:postgres@127.0.0.1:5432`). It is dropped (with
//! `FORCE`) when the value is dropped, so tests in parallel worktrees and
//! threads never share state.

use sqlx::{Connection, Executor, PgConnection};

const DEFAULT_SERVER_URL: &str = "postgres://postgres:postgres@127.0.0.1:5432";

pub struct TestDb {
    /// Connection URL of the throwaway database.
    pub url: String,
    name: String,
    server_url: String,
}

impl TestDb {
    /// Creates an empty database with no migrations applied.
    pub async fn create() -> Self {
        let server_url = std::env::var("TEST_DATABASE_URL")
            .unwrap_or_else(|_| DEFAULT_SERVER_URL.to_owned())
            .trim_end_matches('/')
            .to_owned();
        let name = format!("test_{}", uuid::Uuid::new_v4().simple());
        let mut admin = PgConnection::connect(&format!("{server_url}/postgres"))
            .await
            .expect("connect to the test Postgres server (TEST_DATABASE_URL)");
        admin
            .execute(format!(r#"CREATE DATABASE "{name}""#).as_str())
            .await
            .expect("create throwaway database");
        let url = format!("{server_url}/{name}");
        Self {
            url,
            name,
            server_url,
        }
    }

    /// Creates a database with every migration applied, and a pool to it.
    pub async fn migrated() -> (Self, crate::PgPool) {
        let db = Self::create().await;
        let pool = crate::connect(&db.url).await.expect("connect");
        crate::migrate(&pool).await.expect("migrate");
        (db, pool)
    }

    /// Creates a database with every migration applied that comes before
    /// the one described as `description` (its file name without the
    /// number, spaces for underscores, e.g. `provider qualified voices`),
    /// for testing what that migration does to existing rows. Apply the
    /// rest with [`crate::migrate`].
    pub async fn migrated_before(description: &str) -> (Self, crate::PgPool) {
        let version = crate::MIGRATOR
            .iter()
            .find(|migration| migration.description == description)
            .unwrap_or_else(|| panic!("no migration is described as {description:?}"))
            .version;
        let earlier = sqlx::migrate::Migrator {
            migrations: crate::MIGRATOR
                .iter()
                .filter(|migration| migration.version < version)
                .cloned()
                .collect::<Vec<_>>()
                .into(),
            ..sqlx::migrate::Migrator::DEFAULT
        };
        let db = Self::create().await;
        let pool = crate::connect(&db.url).await.expect("connect");
        earlier.run(&pool).await.expect("migrate");
        (db, pool)
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        let admin_url = format!("{}/postgres", self.server_url);
        let sql = format!(r#"DROP DATABASE IF EXISTS "{}" WITH (FORCE)"#, self.name);
        // Drop runs inside the test's async runtime, so use a fresh thread
        // with its own runtime to issue the blocking cleanup.
        let _ = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("cleanup runtime");
            runtime.block_on(async {
                if let Ok(mut admin) = PgConnection::connect(&admin_url).await {
                    let _ = admin.execute(sql.as_str()).await;
                }
            });
        })
        .join();
    }
}
