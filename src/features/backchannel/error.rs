use crate::core::error::AppError;
use crate::features::accounts_client::error::AccountsClientError;
use crate::features::notifications::error::NotificationError;
use crate::features::security_log::entities::security_event::ForbiddenDetail;
use crate::features::security_log::error::SecurityLogError;
use crate::features::sessions::error::SessionError;
use crate::features::users::error::UserError;

#[derive(Debug, thiserror::Error)]
pub enum BackchannelError {
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

macro_rules! backchannel_error_from_internal {
    ($($internal_error_type:ty),+ $(,)?) => {
        $(impl From<$internal_error_type> for BackchannelError {
            fn from(internal_error: $internal_error_type) -> Self {
                BackchannelError::Internal(internal_error.into())
            }
        })+
    };
}

backchannel_error_from_internal!(
    AccountsClientError,
    ForbiddenDetail,
    NotificationError,
    SecurityLogError,
    SessionError,
    UserError,
    sqlx::Error,
);

impl From<BackchannelError> for AppError {
    fn from(backchannel_error: BackchannelError) -> Self {
        match backchannel_error {
            BackchannelError::Internal(internal_error) => AppError::Internal(internal_error),
        }
    }
}
