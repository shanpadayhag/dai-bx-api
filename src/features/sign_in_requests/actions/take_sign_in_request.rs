use sqlx::PgPool;
use zeroize::Zeroizing;

use crate::core::security::opaque_token::hash_opaque_token;
use crate::core::security::totp_secret_cipher::TotpKeyring;
use crate::features::sign_in_requests::data_sources::postgres::sign_in_request_source::PostgresSignInRequestSource;
use crate::features::sign_in_requests::error::SignInRequestError;

#[derive(Debug, PartialEq, Eq)]
pub enum TakenRequest {
    Unknown,
    Expired,
    Unreadable,
    Live(LiveSignInRequest),
}

#[derive(Debug, PartialEq, Eq)]
pub struct LiveSignInRequest {
    pub nonce: String,
    pub code_verifier: Zeroizing<String>,
    pub return_path: String,
}

pub struct TakeSignInRequest<'a> {
    db_pool: &'a PgPool,
    totp_keyring: &'a TotpKeyring,
    postgres_sign_in_request_source: PostgresSignInRequestSource,
}

impl<'a> TakeSignInRequest<'a> {
    pub fn new(db_pool: &'a PgPool, totp_keyring: &'a TotpKeyring) -> Self {
        Self {
            db_pool,
            totp_keyring,
            postgres_sign_in_request_source: PostgresSignInRequestSource,
        }
    }

    pub async fn execute(&self, state: &str) -> Result<TakenRequest, SignInRequestError> {
        let Some(taken_request) = self
            .postgres_sign_in_request_source
            .take_by_state_hash(self.db_pool, &hash_opaque_token(state))
            .await?
        else {
            return Ok(TakenRequest::Unknown);
        };
        if !taken_request.is_live {
            return Ok(TakenRequest::Expired);
        }
        let Some(code_verifier) = self
            .totp_keyring
            .open(taken_request.id, &taken_request.code_verifier_sealed)
            .ok()
            .and_then(|verifier_bytes| String::from_utf8(verifier_bytes.to_vec()).ok())
        else {
            return Ok(TakenRequest::Unreadable);
        };
        Ok(TakenRequest::Live(LiveSignInRequest {
            nonce: taken_request.nonce,
            code_verifier: Zeroizing::new(code_verifier),
            return_path: taken_request.return_path,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::sign_in_requests::actions::start_sign_in_request::StartSignInRequest;
    use crate::features::sign_in_requests::entities::sign_in_request::pkce_challenge_for;

    fn test_keyring() -> TotpKeyring {
        TotpKeyring::parse("v1:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=", "v1")
            .expect("the test keyring should parse")
    }

    #[sqlx::test]
    async fn gives_back_the_verifier_behind_the_challenge_once(db_pool: PgPool) {
        let totp_keyring = test_keyring();
        let started_request = StartSignInRequest::new(&db_pool, &totp_keyring)
            .execute(Some("/boards"))
            .await
            .expect("starting should succeed");
        let take_sign_in_request = TakeSignInRequest::new(&db_pool, &totp_keyring);

        let TakenRequest::Live(live_request) = take_sign_in_request
            .execute(&started_request.state)
            .await
            .expect("taking should succeed")
        else {
            panic!("the request should be live");
        };

        assert_eq!(live_request.nonce, started_request.nonce);
        assert_eq!(live_request.return_path, "/boards");
        assert_eq!(
            pkce_challenge_for(&live_request.code_verifier),
            started_request.code_challenge
        );
        assert_eq!(
            take_sign_in_request
                .execute(&started_request.state)
                .await
                .expect("taking again should succeed"),
            TakenRequest::Unknown
        );
    }

    #[sqlx::test]
    async fn refuses_an_expired_request_and_stores_no_plain_secret(db_pool: PgPool) {
        let totp_keyring = test_keyring();
        let started_request = StartSignInRequest::new(&db_pool, &totp_keyring)
            .execute(Some("https://evil.example"))
            .await
            .expect("starting should succeed");
        let (stored_return_path, stored_state_hash): (String, Vec<u8>) =
            sqlx::query_as("SELECT return_path, state_hash FROM sign_in_requests")
                .fetch_one(&db_pool)
                .await
                .expect("the row should exist");
        assert_eq!(stored_return_path, "/");
        assert_ne!(stored_state_hash, started_request.state.as_bytes());
        sqlx::query("UPDATE sign_in_requests SET expires_at = now() - interval '1 second'")
            .execute(&db_pool)
            .await
            .expect("expiring should succeed");

        assert_eq!(
            TakeSignInRequest::new(&db_pool, &totp_keyring)
                .execute(&started_request.state)
                .await
                .expect("taking should succeed"),
            TakenRequest::Expired
        );
    }
}
