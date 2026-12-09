use crate::core::error::AppError;
use crate::features::accounts_client::entities::id_token::TokenRefusal;

#[derive(Debug, thiserror::Error)]
pub enum AccountsClientError {
    #[error("Accounts could not be reached: {0}")]
    Unreachable(#[from] reqwest::Error),
    #[error("Accounts refused the request with status {status}")]
    Refused { status: u16 },
    #[error("Accounts answered with something unreadable")]
    Malformed,
    #[error("the token was refused: {}", .0.reason())]
    TokenRefused(TokenRefusal),
}

impl AccountsClientError {
    pub fn reason(&self) -> &'static str {
        match self {
            AccountsClientError::Unreachable(_) => "accounts_unreachable",
            AccountsClientError::Refused { .. } => "code_refused",
            AccountsClientError::Malformed => "accounts_answer_malformed",
            AccountsClientError::TokenRefused(token_refusal) => token_refusal.reason(),
        }
    }
}

impl From<AccountsClientError> for AppError {
    fn from(accounts_client_error: AccountsClientError) -> Self {
        AppError::Internal(accounts_client_error.into())
    }
}
