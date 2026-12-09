use crate::core::error::AppError;
use crate::core::security::totp_secret_cipher::TotpCipherError;
use crate::features::categories::error::CategoryError;
use crate::features::security_log::entities::security_event::ForbiddenDetail;
use crate::features::security_log::error::SecurityLogError;
use crate::features::sessions::error::SessionError;
use crate::features::sign_in_requests::error::SignInRequestError;
use crate::features::throttling::error::ThrottleError;
use crate::features::users::error::UserError;

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("not signed in")]
    NotSignedIn,
    #[error("blocked for {retry_after_seconds} seconds")]
    Throttled { retry_after_seconds: u64 },
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

macro_rules! auth_error_from_internal {
    ($($internal_error_type:ty),+ $(,)?) => {
        $(impl From<$internal_error_type> for AuthError {
            fn from(internal_error: $internal_error_type) -> Self {
                AuthError::Internal(internal_error.into())
            }
        })+
    };
}

auth_error_from_internal!(
    CategoryError,
    ForbiddenDetail,
    SecurityLogError,
    SessionError,
    SignInRequestError,
    TotpCipherError,
    UserError,
    sqlx::Error,
);

impl From<ThrottleError> for AuthError {
    fn from(throttle_error: ThrottleError) -> Self {
        match throttle_error {
            ThrottleError::Blocked {
                retry_after_seconds,
            } => AuthError::Throttled {
                retry_after_seconds,
            },
            ThrottleError::Database(database_error) => AuthError::Internal(database_error.into()),
        }
    }
}

impl From<AuthError> for AppError {
    fn from(auth_error: AuthError) -> Self {
        match auth_error {
            AuthError::NotSignedIn => AppError::Unauthorized,
            AuthError::Throttled {
                retry_after_seconds,
            } => AppError::TooManyRequests {
                retry_after_seconds,
            },
            AuthError::Internal(internal_error) => AppError::Internal(internal_error),
        }
    }
}
