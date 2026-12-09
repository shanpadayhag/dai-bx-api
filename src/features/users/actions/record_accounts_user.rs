use sqlx::PgExecutor;

use crate::features::users::data_sources::postgres::user_source::PostgresUserSource;
use crate::features::users::entities::user::{AccountsUser, RecordedUser};
use crate::features::users::error::UserError;

#[derive(Default)]
pub struct RecordAccountsUser {
    postgres_user_source: PostgresUserSource,
}

impl RecordAccountsUser {
    pub fn new() -> Self {
        Self {
            postgres_user_source: PostgresUserSource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        accounts_user: &AccountsUser<'_>,
    ) -> Result<RecordedUser, UserError> {
        Ok(self
            .postgres_user_source
            .upsert_from_accounts(executor, accounts_user)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    #[sqlx::test]
    async fn creates_the_person_once_and_refreshes_their_name_and_email(db_pool: PgPool) {
        let accounts_id = Uuid::now_v7();
        let record_accounts_user = RecordAccountsUser::new();

        let created_user = record_accounts_user
            .execute(
                &db_pool,
                &AccountsUser {
                    id: accounts_id,
                    name: "Ada",
                    email: "ada@example.com",
                },
            )
            .await
            .expect("creating should succeed");
        let refreshed_user = record_accounts_user
            .execute(
                &db_pool,
                &AccountsUser {
                    id: accounts_id,
                    name: "Ada Lovelace",
                    email: "ada.lovelace@example.com",
                },
            )
            .await
            .expect("refreshing should succeed");

        assert_eq!(created_user.id, accounts_id);
        assert!(created_user.is_new);
        assert!(!refreshed_user.is_new);
        assert_eq!(refreshed_user.security_ref, created_user.security_ref);
        assert_eq!(refreshed_user.name, "Ada Lovelace");
        assert_eq!(refreshed_user.email, "ada.lovelace@example.com");
    }
}
