//! Resetting a forgotten Operator password (spec #41, US 5; ADR-0002): the
//! password and every session go, and the setup wizard opens again.
//! Driven through Studio only.

use db::testing::TestDb;
use studio::{PasswordReset, SetupState, Studio};

const PASSWORD: &str = "kopi-tubruk-2026";

#[tokio::test]
async fn a_password_reset_reopens_the_setup_wizard_and_ends_every_session() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool);
    let wizard_session = studio.create_password(PASSWORD, PASSWORD).await.unwrap();
    let login_session = studio.sign_in(PASSWORD).await.unwrap();

    let reset = studio.reset_password().await.unwrap();

    assert_eq!(
        reset,
        PasswordReset {
            password_cleared: true,
            sessions_ended: 2,
        }
    );
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
    for old in [wizard_session, login_session] {
        assert!(!studio.session_is_valid(old.as_str()).await.unwrap());
    }
    let new_session = studio
        .create_password("password-baru-2027", "password-baru-2027")
        .await
        .unwrap();
    assert!(studio.session_is_valid(new_session.as_str()).await.unwrap());
}

#[tokio::test]
async fn resetting_before_any_password_exists_changes_nothing() {
    let (_db, pool) = TestDb::migrated().await;
    let studio = Studio::new(pool);

    let reset = studio.reset_password().await.unwrap();

    assert_eq!(
        reset,
        PasswordReset {
            password_cleared: false,
            sessions_ended: 0,
        }
    );
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
}
