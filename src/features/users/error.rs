use crate::core::error::AppError;

#[derive(Debug, thiserror::Error)]
pub enum UserError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl From<UserError> for AppError {
    fn from(user_error: UserError) -> Self {
        match user_error {
            UserError::Database(database_error) => AppError::Internal(database_error.into()),
        }
    }
}
