//! Operator access: first-run setup wizard, sign-in, lockout, and sessions
//! (spec #1, US 1–2; ADR-0002, ADR-0005). Driven through Studio only.

use db::testing::TestDb;
use studio::{
    ChangePasswordError, CreatePasswordError, ManualClock, SetupState, SignInError, Studio,
};
use time::Duration;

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

    clock.advance(Duration::days(29));
    assert!(studio.session_is_valid(session.as_str()).await.unwrap());

    clock.advance(Duration::days(1));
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
        matches!(fifth, Err(SignInError::LockedOut { retry_after }) if retry_after == Duration::minutes(15)),
        "{fifth:?}"
    );
    // Even the right password is refused while locked.
    clock.advance(Duration::minutes(10));
    let locked = studio.sign_in(PASSWORD).await;
    assert!(
        matches!(locked, Err(SignInError::LockedOut { retry_after }) if retry_after == Duration::minutes(5)),
        "{locked:?}"
    );

    clock.advance(Duration::minutes(5));
    assert!(studio.sign_in(PASSWORD).await.is_ok());
}

#[tokio::test]
async fn after_a_lockout_the_operator_gets_five_fresh_attempts() {
    let (_db, studio, clock) = set_up_studio().await;
    for _ in 0..5 {
        let _ = studio.sign_in("bukan-password-ini").await;
    }
    clock.advance(Duration::minutes(15));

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

// Changing the password (spec #41, US 1–3).

const NEW_PASSWORD: &str = "teh-manis-dingin-2027";

#[tokio::test]
async fn changing_the_password_needs_the_current_password() {
    let (_db, studio, _clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    let result = studio
        .change_password(
            session.as_str(),
            "bukan-password-ini",
            NEW_PASSWORD,
            NEW_PASSWORD,
        )
        .await;

    assert!(
        matches!(
            result,
            Err(ChangePasswordError::WrongPassword { attempts_left: 4 })
        ),
        "{result:?}"
    );
    assert!(studio.sign_in(PASSWORD).await.is_ok());
    assert!(matches!(
        studio.sign_in(NEW_PASSWORD).await,
        Err(SignInError::WrongPassword { .. })
    ));
}

#[tokio::test]
async fn the_new_password_must_have_at_least_twelve_characters() {
    let (_db, studio, _clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    let result = studio
        .change_password(session.as_str(), PASSWORD, "pendek-11ch", "pendek-11ch")
        .await;

    assert!(
        matches!(result, Err(ChangePasswordError::TooShort { min: 12 })),
        "{result:?}"
    );
    assert!(studio.sign_in(PASSWORD).await.is_ok());
}

#[tokio::test]
async fn the_new_password_and_its_confirmation_must_match() {
    let (_db, studio, _clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    let result = studio
        .change_password(
            session.as_str(),
            PASSWORD,
            NEW_PASSWORD,
            "teh-manis-panas-2027",
        )
        .await;

    assert!(
        matches!(result, Err(ChangePasswordError::Mismatch)),
        "{result:?}"
    );
    assert!(studio.sign_in(PASSWORD).await.is_ok());
}

#[tokio::test]
async fn the_changed_password_signs_in_and_the_old_one_no_longer_does() {
    let (_db, studio, _clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();

    studio
        .change_password(session.as_str(), PASSWORD, NEW_PASSWORD, NEW_PASSWORD)
        .await
        .unwrap();

    assert!(matches!(
        studio.sign_in(PASSWORD).await,
        Err(SignInError::WrongPassword { .. })
    ));
    assert!(studio.sign_in(NEW_PASSWORD).await.is_ok());
}

#[tokio::test]
async fn changing_the_password_signs_out_every_other_session_but_keeps_the_callers() {
    let (_db, studio, _clock) = set_up_studio().await;
    let here = studio.sign_in(PASSWORD).await.unwrap();
    let laptop = studio.sign_in(PASSWORD).await.unwrap();
    let phone = studio.sign_in(PASSWORD).await.unwrap();

    let changed = studio
        .change_password(here.as_str(), PASSWORD, NEW_PASSWORD, NEW_PASSWORD)
        .await
        .unwrap();

    assert!(studio.session_is_valid(here.as_str()).await.unwrap());
    assert!(!studio.session_is_valid(laptop.as_str()).await.unwrap());
    assert!(!studio.session_is_valid(phone.as_str()).await.unwrap());
    // `set_up_studio`'s wizard session is the third other one.
    assert_eq!(changed.other_sessions_signed_out, 3);
}

#[tokio::test]
async fn a_refused_change_keeps_every_session() {
    let (_db, studio, _clock) = set_up_studio().await;
    let here = studio.sign_in(PASSWORD).await.unwrap();
    let laptop = studio.sign_in(PASSWORD).await.unwrap();

    let _ = studio
        .change_password(
            here.as_str(),
            "bukan-password-ini",
            NEW_PASSWORD,
            NEW_PASSWORD,
        )
        .await;

    assert!(studio.session_is_valid(laptop.as_str()).await.unwrap());
}

#[tokio::test]
async fn wrong_current_passwords_count_towards_the_sign_in_lockout() {
    let (_db, studio, clock) = set_up_studio().await;
    let session = studio.sign_in(PASSWORD).await.unwrap();
    for _ in 0..2 {
        let _ = studio.sign_in("bukan-password-ini").await;
    }
    for _ in 0..2 {
        let _ = studio
            .change_password(
                session.as_str(),
                "bukan-password-ini",
                NEW_PASSWORD,
                NEW_PASSWORD,
            )
            .await;
    }

    let fifth = studio
        .change_password(
            session.as_str(),
            "bukan-password-ini",
            NEW_PASSWORD,
            NEW_PASSWORD,
        )
        .await;

    assert!(
        matches!(fifth, Err(ChangePasswordError::LockedOut { retry_after }) if retry_after == Duration::minutes(15)),
        "{fifth:?}"
    );
    // Locked for both forms, even with the right password.
    assert!(matches!(
        studio
            .change_password(session.as_str(), PASSWORD, NEW_PASSWORD, NEW_PASSWORD)
            .await,
        Err(ChangePasswordError::LockedOut { .. })
    ));
    assert!(matches!(
        studio.sign_in(PASSWORD).await,
        Err(SignInError::LockedOut { .. })
    ));

    clock.advance(Duration::minutes(15));
    assert!(
        studio
            .change_password(session.as_str(), PASSWORD, NEW_PASSWORD, NEW_PASSWORD)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn signing_out_ends_only_that_session() {
    let (_db, studio, _clock) = set_up_studio().await;
    let here = studio.sign_in(PASSWORD).await.unwrap();
    let laptop = studio.sign_in(PASSWORD).await.unwrap();

    studio.sign_out(here.as_str()).await.unwrap();

    assert!(!studio.session_is_valid(here.as_str()).await.unwrap());
    assert!(studio.session_is_valid(laptop.as_str()).await.unwrap());
}
