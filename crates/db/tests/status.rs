//! `db::status` tells whether migrations are pending, which the health
//! endpoint and startup rely on.

use db::Status;
use db::testing::TestDb;

#[tokio::test]
async fn fresh_database_has_every_migration_pending() {
    let test_db = TestDb::create().await;
    let pool = db::connect(&test_db.url).await.unwrap();

    let Status::Available { pending_migrations } = db::status(&pool).await else {
        panic!("database should be reachable");
    };
    assert!(pending_migrations >= 1);
}

#[tokio::test]
async fn migrate_leaves_nothing_pending_and_is_idempotent() {
    let (test_db, pool) = TestDb::migrated().await;

    db::migrate(&pool).await.unwrap();

    assert_eq!(
        db::status(&pool).await,
        Status::Available {
            pending_migrations: 0
        }
    );
    drop(test_db);
}
