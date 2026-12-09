use crate::core::error::AppError;

#[derive(Debug, thiserror::Error)]
pub enum SignInRequestError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl From<SignInRequestError> for AppError {
    fn from(sign_in_request_error: SignInRequestError) -> Self {
        match sign_in_request_error {
            SignInRequestError::Database(database_error) => {
                AppError::Internal(database_error.into())
            }
        }
    }
}
