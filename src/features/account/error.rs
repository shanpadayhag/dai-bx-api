use crate::core::error::AppError;
use crate::features::throttling::error::ThrottleError;
use crate::features::users::error::UserError;

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("{0}")]
    Invalid(String),
    #[error("account no longer exists")]
    NotSignedIn,
    #[error("category not found")]
    CategoryNotFound,
    #[error("blocked for {retry_after_seconds} seconds")]
    Throttled { retry_after_seconds: u64 },
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

macro_rules! account_error_from_internal {
    ($($internal_error_type:ty),+ $(,)?) => {
        $(impl From<$internal_error_type> for AccountError {
            fn from(internal_error: $internal_error_type) -> Self {
                AccountError::Internal(internal_error.into())
            }
        })+
    };
}

account_error_from_internal!(UserError, sqlx::Error);

impl From<ThrottleError> for AccountError {
    fn from(throttle_error: ThrottleError) -> Self {
        match throttle_error {
            ThrottleError::Blocked {
                retry_after_seconds,
            } => AccountError::Throttled {
                retry_after_seconds,
            },
            ThrottleError::Database(database_error) => {
                AccountError::Internal(database_error.into())
            }
        }
    }
}

impl From<AccountError> for AppError {
    fn from(account_error: AccountError) -> Self {
        match account_error {
            AccountError::Invalid(invalid_message) => AppError::Validation(invalid_message),
            AccountError::NotSignedIn => AppError::Unauthorized,
            AccountError::CategoryNotFound => AppError::NotFound,
            AccountError::Throttled {
                retry_after_seconds,
            } => AppError::TooManyRequests {
                retry_after_seconds,
            },
            AccountError::Internal(internal_error) => AppError::Internal(internal_error),
        }
    }
}
