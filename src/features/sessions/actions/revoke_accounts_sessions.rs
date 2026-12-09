use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::sessions::data_sources::postgres::session_source::PostgresSessionSource;
use crate::features::sessions::entities::session::RevokedReason;
use crate::features::sessions::error::SessionError;

#[derive(Default)]
pub struct RevokeAccountsSessions {
    postgres_session_source: PostgresSessionSource,
}

impl RevokeAccountsSessions {
    pub fn new() -> Self {
        Self {
            postgres_session_source: PostgresSessionSource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        accounts_sid: Option<Uuid>,
    ) -> Result<u64, SessionError> {
        let revoked_reason = RevokedReason::EndedFromAccounts.as_str();
        Ok(match accounts_sid {
            Some(accounts_sid) => {
                self.postgres_session_source
                    .revoke_for_accounts_sid(executor, user_id, accounts_sid, revoked_reason)
                    .await?
            }
            None => {
                self.postgres_session_source
                    .revoke_all_for_user(executor, user_id, revoked_reason)
                    .await?
            }
        })
    }
}
