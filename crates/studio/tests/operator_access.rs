//! Operator access: first-run setup wizard, sign-in, lockout, and sessions
//! (spec #1, US 1–2; ADR-0002, ADR-0005). Driven through Studio only.

use chrono::TimeDelta;
use db::testing::TestDb;
use studio::{CreatePasswordError, ManualClock, SetupState, SignInError, Studio};

async fn studio() -> (TestDb, Studio) {
    let (test_db, pool) = TestDb::migrated().await;
    (test_db, Studio::new(pool))
}

#[tokio::test]
async fn first_run_needs_an_operator_password() {
    let (_db, studio) = studio().await;

    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
}

const PASSWORD: &str = "kopi-tubruk-2026";

#[tokio::test]
async fn creating_the_password_signs_the_operator_in_and_closes_the_wizard() {
    let (_db, studio) = studio().await;

    let session = studio.create_password(PASSWORD, PASSWORD).await.unwrap();

    assert_eq!(studio.setup_state().await.unwrap(), SetupState::PasswordSet);
    assert!(studio.session_is_valid(session.as_str()).await.unwrap());
    assert!(matches!(
        studio
            .create_password("another-long-password", "another-long-password")
            .await,
        Err(CreatePasswordError::AlreadySet)
    ));
}

#[tokio::test]
async fn the_password_must_have_at_least_twelve_characters() {
    let (_db, studio) = studio().await;

    let result = studio.create_password("pendek-11ch", "pendek-11ch").await;

    assert!(matches!(
        result,
        Err(CreatePasswordError::TooShort { min: 12 })
    ));
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
}

#[tokio::test]
async fn the_password_and_its_confirmation_must_match() {
    let (_db, studio) = studio().await;

    let result = studio.create_password(PASSWORD, "kopi-tubruk-2025").await;

    assert!(matches!(result, Err(CreatePasswordError::Mismatch)));
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
}

/// A Studio whose Operator password is already set, on a clock the test controls.
async fn set_up_studio() -> (TestDb, Studio, ManualClock) {
    let (test_db, pool) = TestDb::migrated().await;
    let clock = ManualClock::starting_now();
    let studio = Studio::new(pool).with_clock(clock.clone());
    studio.create_password(PASSWORD, PASSWORD).await.unwrap();
    (test_db, studio, clock)
}

#[tokio::test]
async fn signing_in_before_setup_is_refused() {
    let (_db, studio) = studio().await;

    assert!(matches!(
        studio.sign_in(PASSWORD).await,
        Err(SignInError::NotSetUp)
    ));
}

#[tokio::test]
async fn signing_in_with_the_right_password_starts_a_session() {
    let (_db, studio, _clock) = set_up_studio().await;

    let session = studio.sign_in(PASSWORD).await.unwrap();

    assert!(studio.session_is_valid(session.as_str()).await.unwrap());
}

#[tokio::test]
async fn a_wrong_password_is_refused_and_says_how_many_attempts_are_left() {
    let (_db, studio, _clock) = set_up_studio().await;

    assert!(matches!(
        studio.sign_in("bukan-password-ini").await,
        Err(SignInError::WrongPassword { attempts_left: 4 })
    ));
    assert!(matches!(
        studio.sign_in("bukan-password-ini").await,
        Err(SignInError::WrongPassword { attempts_left: 3 })
    ));
}

#[tokio::test]
async fn unknown_and_signed_out_sessions_are_not_valid() {
    let (_db, studio, _clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    studio.sign_out(session.as_str()).await.unwrap();

    assert!(!studio.session_is_valid(session.as_str()).await.unwrap());
    assert!(!studio.session_is_valid("not-a-session").await.unwrap());
}

#[tokio::test]
async fn a_session_expires_after_thirty_days() {
    let (_db, studio, clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    clock.advance(TimeDelta::days(29));
    assert!(studio.session_is_valid(session.as_str()).await.unwrap());

    clock.advance(TimeDelta::days(1));
    assert!(!studio.session_is_valid(session.as_str()).await.unwrap());
}

#[tokio::test]
async fn five_wrong_passwords_lock_sign_in_for_fifteen_minutes() {
    let (_db, studio, clock) = set_up_studio().await;
    for _ in 0..4 {
        let _ = studio.sign_in("bukan-password-ini").await;
    }

    let fifth = studio.sign_in("bukan-password-ini").await;

    assert!(
        matches!(fifth, Err(SignInError::LockedOut { retry_after }) if retry_after == TimeDelta::minutes(15)),
        "{fifth:?}"
    );
    // Even the right password is refused while locked.
    clock.advance(TimeDelta::minutes(10));
    let locked = studio.sign_in(PASSWORD).await;
    assert!(
        matches!(locked, Err(SignInError::LockedOut { retry_after }) if retry_after == TimeDelta::minutes(5)),
        "{locked:?}"
    );

    clock.advance(TimeDelta::minutes(5));
    assert!(studio.sign_in(PASSWORD).await.is_ok());
}

#[tokio::test]
async fn after_a_lockout_the_operator_gets_five_fresh_attempts() {
    let (_db, studio, clock) = set_up_studio().await;
    for _ in 0..5 {
        let _ = studio.sign_in("bukan-password-ini").await;
    }
    clock.advance(TimeDelta::minutes(15));

    assert!(matches!(
        studio.sign_in("bukan-password-ini").await,
        Err(SignInError::WrongPassword { attempts_left: 4 })
    ));
}

#[tokio::test]
async fn a_successful_sign_in_resets_the_wrong_password_count() {
    let (_db, studio, _clock) = set_up_studio().await;
    for _ in 0..4 {
        let _ = studio.sign_in("bukan-password-ini").await;
    }

    studio.sign_in(PASSWORD).await.unwrap();

    assert!(matches!(
        studio.sign_in("bukan-password-ini").await,
        Err(SignInError::WrongPassword { attempts_left: 4 })
    ));
}
