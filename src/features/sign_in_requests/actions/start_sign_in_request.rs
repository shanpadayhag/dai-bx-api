use sqlx::PgPool;
use uuid::Uuid;

use crate::core::security::opaque_token::hash_opaque_token;
use crate::core::security::totp_secret_cipher::TotpKeyring;
use crate::features::sign_in_requests::data_sources::postgres::sign_in_request_source::{
    NewSignInRequestRow, PostgresSignInRequestSource,
};
use crate::features::sign_in_requests::entities::sign_in_request::{
    SIGN_IN_REQUEST_VALID_FOR_SECONDS, StartedSignInRequest, generate_sign_in_secret,
    pkce_challenge_for, safe_return_path,
};
use crate::features::sign_in_requests::error::SignInRequestError;

pub struct StartSignInRequest<'a> {
    db_pool: &'a PgPool,
    totp_keyring: &'a TotpKeyring,
    postgres_sign_in_request_source: PostgresSignInRequestSource,
}

impl<'a> StartSignInRequest<'a> {
    pub fn new(db_pool: &'a PgPool, totp_keyring: &'a TotpKeyring) -> Self {
        Self {
            db_pool,
            totp_keyring,
            postgres_sign_in_request_source: PostgresSignInRequestSource,
        }
    }

    pub async fn execute(
        &self,
        requested_return_path: Option<&str>,
    ) -> Result<StartedSignInRequest, SignInRequestError> {
        let request_id = Uuid::now_v7();
        let state = generate_sign_in_secret();
        let nonce = generate_sign_in_secret();
        let code_verifier = generate_sign_in_secret();
        self.postgres_sign_in_request_source
            .insert(
                self.db_pool,
                &NewSignInRequestRow {
                    id: request_id,
                    state_hash: &hash_opaque_token(&state),
                    nonce: &nonce,
                    code_verifier_sealed: &self
                        .totp_keyring
                        .seal(request_id, code_verifier.as_bytes()),
                    return_path: safe_return_path(requested_return_path),
                    valid_for_seconds: SIGN_IN_REQUEST_VALID_FOR_SECONDS,
                },
            )
            .await?;
        Ok(StartedSignInRequest {
            state,
            nonce: nonce.to_string(),
            code_challenge: pkce_challenge_for(&code_verifier),
        })
    }
}
