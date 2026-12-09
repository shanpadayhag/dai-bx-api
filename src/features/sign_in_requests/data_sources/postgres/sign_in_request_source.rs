use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::sign_in_requests::entities::sign_in_request::TakenSignInRequest;

#[derive(Default)]
pub struct PostgresSignInRequestSource;

pub struct NewSignInRequestRow<'a> {
    pub id: Uuid,
    pub state_hash: &'a [u8],
    pub nonce: &'a str,
    pub code_verifier_sealed: &'a [u8],
    pub return_path: &'a str,
    pub valid_for_seconds: i64,
}

impl PostgresSignInRequestSource {
    pub async fn insert(
        &self,
        executor: impl PgExecutor<'_>,
        new_row: &NewSignInRequestRow<'_>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "INSERT INTO sign_in_requests (id, state_hash, nonce, code_verifier_sealed, return_path, expires_at)
             VALUES ($1, $2, $3, $4, $5, now() + make_interval(secs => $6::float8))",
            new_row.id,
            new_row.state_hash,
            new_row.nonce,
            new_row.code_verifier_sealed,
            new_row.return_path,
            new_row.valid_for_seconds as f64,
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn take_by_state_hash(
        &self,
        executor: impl PgExecutor<'_>,
        state_hash: &[u8],
    ) -> Result<Option<TakenSignInRequest>, sqlx::Error> {
        sqlx::query_as!(
            TakenSignInRequest,
            r#"DELETE FROM sign_in_requests
               WHERE state_hash = $1
               RETURNING id, nonce, code_verifier_sealed, return_path, expires_at > now() AS "is_live!""#,
            state_hash,
        )
        .fetch_optional(executor)
        .await
    }
}
