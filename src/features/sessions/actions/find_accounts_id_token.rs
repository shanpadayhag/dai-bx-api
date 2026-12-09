use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::sessions::data_sources::postgres::session_source::PostgresSessionSource;
use crate::features::sessions::error::SessionError;

#[derive(Default)]
pub struct FindAccountsIdToken {
    postgres_session_source: PostgresSessionSource,
}

impl FindAccountsIdToken {
    pub fn new() -> Self {
        Self {
            postgres_session_source: PostgresSessionSource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        session_id: Uuid,
    ) -> Result<Option<String>, SessionError> {
        Ok(self
            .postgres_session_source
            .find_accounts_id_token(executor, session_id)
            .await?)
    }
}
