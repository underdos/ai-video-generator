//! Operator access: the first-run password, sign-in with lockout, and
//! browser sessions (ADR-0002: one Operator, one password; ADR-0005: the
//! password is an argon2 hash).

use argon2::Argon2;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use sha2::{Digest, Sha256};
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};

use crate::{Error, Studio};

/// The shortest password the setup wizard accepts, in characters.
pub const MIN_PASSWORD_LENGTH: usize = 12;

/// How long a signed-in session lasts.
pub const SESSION_LIFETIME: Duration = Duration::days(30);

/// Wrong passwords in a row that lock sign-in.
pub const MAX_FAILED_SIGN_INS: u32 = 5;

/// How long sign-in stays locked after too many wrong passwords.
pub const LOCKOUT: Duration = Duration::minutes(15);

/// Whether the first-run setup wizard still has to create the password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupState {
    /// First run: no Operator password exists yet.
    NeedsPassword,
    /// The password exists; the setup wizard is no longer reachable.
    PasswordSet,
}

/// Why the setup wizard refused a password.
#[derive(Debug, thiserror::Error)]
pub enum CreatePasswordError {
    #[error("the Operator password already exists")]
    AlreadySet,
    #[error("the password needs at least {min} characters")]
    TooShort { min: usize },
    #[error("the password and its confirmation differ")]
    Mismatch,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for CreatePasswordError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// Why sign-in was refused.
#[derive(Debug, thiserror::Error)]
pub enum SignInError {
    #[error("no Operator password exists yet; run the setup wizard")]
    NotSetUp,
    #[error("wrong password; {attempts_left} attempts left before lockout")]
    WrongPassword { attempts_left: u32 },
    #[error("sign-in is locked for another {retry_after}")]
    LockedOut { retry_after: Duration },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SignInError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// What a password reset removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordReset {
    /// Whether an Operator password existed and was deleted.
    pub password_cleared: bool,
    /// How many browser sessions were signed out.
    pub sessions_ended: u64,
}

/// Why changing the password was refused.
#[derive(Debug, thiserror::Error)]
pub enum ChangePasswordError {
    #[error("wrong current password; {attempts_left} attempts left before lockout")]
    WrongPassword { attempts_left: u32 },
    #[error("password checks are locked for another {retry_after}")]
    LockedOut { retry_after: Duration },
    #[error("the new password needs at least {min} characters")]
    TooShort { min: usize },
    #[error("the new password and its confirmation differ")]
    Mismatch,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for ChangePasswordError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// A password change that went through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PasswordChanged {
    /// Sessions in other browsers that were ended.
    pub other_sessions_signed_out: u64,
}

/// The secret that identifies a signed-in browser session. Only its hash is
/// stored, so it can be shown to the browser once and never recovered.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(String);

impl SessionToken {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn generate() -> Self {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        Self(hex(&bytes))
    }
}

impl std::fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionToken(..)")
    }
}

impl Studio {
    /// Whether the Operator password has been created.
    pub async fn setup_state(&self) -> Result<SetupState, Error> {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM operator)")
            .fetch_one(&self.pool)
            .await?;
        Ok(if exists {
            SetupState::PasswordSet
        } else {
            SetupState::NeedsPassword
        })
    }

    /// Setup wizard: creates the Operator password (first run only) and
    /// signs the Operator in.
    pub async fn create_password(
        &self,
        password: &str,
        confirmation: &str,
    ) -> Result<SessionToken, CreatePasswordError> {
        if password.chars().count() < MIN_PASSWORD_LENGTH {
            return Err(CreatePasswordError::TooShort {
                min: MIN_PASSWORD_LENGTH,
            });
        }
        if password != confirmation {
            return Err(CreatePasswordError::Mismatch);
        }
        let password_hash = hash_password(password.to_owned()).await?;

        let mut tx = self.pool.begin().await?;
        let now = self.clock.now();
        let inserted = sqlx::query(
            "INSERT INTO operator (password_hash, created_at) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(password_hash)
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inserted == 0 {
            return Err(CreatePasswordError::AlreadySet);
        }
        let session = start_session(&mut tx, now).await?;
        tx.commit().await?;
        tracing::info!("Operator password created");
        Ok(session)
    }

    /// Login: checks the password and starts a session. After
    /// [`MAX_FAILED_SIGN_INS`] wrong passwords in a row, every attempt
    /// (right or wrong) is refused for [`LOCKOUT`].
    pub async fn sign_in(&self, password: &str) -> Result<SessionToken, SignInError> {
        let mut tx = self.pool.begin().await?;
        let now = self.clock.now();
        match check_password(&mut tx, password, now).await? {
            PasswordCheck::NotSetUp => Err(SignInError::NotSetUp),
            PasswordCheck::Right => {
                let session = start_session(&mut tx, now).await?;
                tx.commit().await?;
                Ok(session)
            }
            PasswordCheck::Wrong { attempts_left } => {
                tx.commit().await?;
                Err(SignInError::WrongPassword { attempts_left })
            }
            PasswordCheck::LockedOut { retry_after } => {
                tx.commit().await?;
                Err(SignInError::LockedOut { retry_after })
            }
        }
    }

    /// Settings → Password: replaces the password and signs out every
    /// session except `session`, the one making the change. A wrong
    /// `current` password counts towards the same lockout as sign-in.
    pub async fn change_password(
        &self,
        session: &str,
        current: &str,
        new: &str,
        confirmation: &str,
    ) -> Result<PasswordChanged, ChangePasswordError> {
        if new.chars().count() < MIN_PASSWORD_LENGTH {
            return Err(ChangePasswordError::TooShort {
                min: MIN_PASSWORD_LENGTH,
            });
        }
        if new != confirmation {
            return Err(ChangePasswordError::Mismatch);
        }
        let new_hash = hash_password(new.to_owned()).await?;

        let mut tx = self.pool.begin().await?;
        let now = self.clock.now();
        match check_password(&mut tx, current, now).await? {
            PasswordCheck::Right => {}
            PasswordCheck::NotSetUp => {
                return Err(Error::Internal("no Operator password to change".to_owned()).into());
            }
            PasswordCheck::Wrong { attempts_left } => {
                tx.commit().await?;
                return Err(ChangePasswordError::WrongPassword { attempts_left });
            }
            PasswordCheck::LockedOut { retry_after } => {
                tx.commit().await?;
                return Err(ChangePasswordError::LockedOut { retry_after });
            }
        }
        sqlx::query("UPDATE operator SET password_hash = $1")
            .bind(new_hash)
            .execute(&mut *tx)
            .await?;
        let signed_out = sqlx::query("DELETE FROM operator_sessions WHERE token_hash <> $1")
            .bind(token_hash(session))
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        tracing::info!("Operator password changed; {signed_out} other sessions signed out");
        Ok(PasswordChanged {
            other_sessions_signed_out: signed_out,
        })
    }

    /// Ends the session `token` belongs to, if any.
    pub async fn sign_out(&self, token: &str) -> Result<(), Error> {
        sqlx::query("DELETE FROM operator_sessions WHERE token_hash = $1")
            .bind(token_hash(token))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Whether `token` belongs to a signed-in, unexpired session.
    pub async fn session_is_valid(&self, token: &str) -> Result<bool, Error> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM operator_sessions \
             WHERE token_hash = $1 AND expires_at > $2)",
        )
        .bind(token_hash(token))
        .bind(self.clock.now())
        .fetch_one(&self.pool)
        .await?)
    }
}

impl Studio {
    /// Forgotten password (`reset-password` command): deletes the Operator
    /// password, its sign-in lockout, and every session in one transaction,
    /// so the setup wizard asks for a new password on the next visit.
    pub async fn reset_password(&self) -> Result<PasswordReset, Error> {
        let mut tx = self.pool.begin().await?;
        let sessions_ended = sqlx::query("DELETE FROM operator_sessions")
            .execute(&mut *tx)
            .await?
            .rows_affected();
        let password_cleared = sqlx::query("DELETE FROM operator")
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
        tx.commit().await?;
        tracing::warn!(sessions_ended, "Operator password reset; setup wizard open");
        Ok(PasswordReset {
            password_cleared,
            sessions_ended,
        })
    }
}

/// The outcome of checking a password against the stored hash, with the
/// wrong-password count and lockout already updated in `tx`.
enum PasswordCheck {
    NotSetUp,
    Right,
    Wrong { attempts_left: u32 },
    LockedOut { retry_after: Duration },
}

/// Checks `password`, counting wrong ones towards the lockout. The row lock
/// serialises concurrent attempts, so none slip past the count. The caller
/// commits `tx` whatever the outcome, so the count sticks.
async fn check_password(
    tx: &mut Transaction<'_, Postgres>,
    password: &str,
    now: OffsetDateTime,
) -> Result<PasswordCheck, Error> {
    let row: Option<(String, i32, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT password_hash, failed_sign_ins, locked_until FROM operator FOR UPDATE",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let Some((password_hash, failed_sign_ins, locked_until)) = row else {
        return Ok(PasswordCheck::NotSetUp);
    };
    if let Some(locked_until) = locked_until.filter(|until| *until > now) {
        return Ok(PasswordCheck::LockedOut {
            retry_after: locked_until - now,
        });
    }

    if verify_password(password.to_owned(), password_hash).await? {
        sqlx::query("UPDATE operator SET failed_sign_ins = 0, locked_until = NULL")
            .execute(&mut **tx)
            .await?;
        return Ok(PasswordCheck::Right);
    }

    let failed = u32::try_from(failed_sign_ins).unwrap_or(0) + 1;
    if failed >= MAX_FAILED_SIGN_INS {
        sqlx::query("UPDATE operator SET failed_sign_ins = 0, locked_until = $1")
            .bind(now + LOCKOUT)
            .execute(&mut **tx)
            .await?;
        tracing::warn!("password checks locked after {failed} wrong passwords");
        return Ok(PasswordCheck::LockedOut {
            retry_after: LOCKOUT,
        });
    }
    sqlx::query("UPDATE operator SET failed_sign_ins = $1")
        .bind(i32::try_from(failed).unwrap_or(i32::MAX))
        .execute(&mut **tx)
        .await?;
    Ok(PasswordCheck::Wrong {
        attempts_left: MAX_FAILED_SIGN_INS - failed,
    })
}

async fn start_session(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> Result<SessionToken, sqlx::Error> {
    let token = SessionToken::generate();
    sqlx::query(
        "INSERT INTO operator_sessions (token_hash, created_at, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(token_hash(token.as_str()))
    .bind(now)
    .bind(now + SESSION_LIFETIME)
    .execute(&mut **tx)
    .await?;
    Ok(token)
}

/// argon2id with the crate's recommended parameters, off the async runtime.
async fn hash_password(password: String) -> Result<String, Error> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|e| Error::Internal(format!("hashing the password failed: {e}")))
    })
    .await
    .map_err(|e| Error::Internal(e.to_string()))?
}

async fn verify_password(password: String, password_hash: String) -> Result<bool, Error> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&password_hash)
            .map_err(|e| Error::Internal(format!("stored password hash is invalid: {e}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|e| Error::Internal(e.to_string()))?
}

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
