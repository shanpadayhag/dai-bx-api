use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::users::entities::user::{AccountsUser, NewUser, RecordedUser, User};

#[derive(Default)]
pub struct PostgresUserSource;

impl PostgresUserSource {
    pub async fn insert_if_email_free(
        &self,
        executor: impl PgExecutor<'_>,
        new_user: &NewUser,
    ) -> Result<Option<User>, sqlx::Error> {
        sqlx::query_as!(
            User,
            r#"INSERT INTO users (id, security_ref, name, email)
               VALUES ($1, $2, $3, $4::text::citext)
               ON CONFLICT (email) DO NOTHING
               RETURNING id, security_ref, name, email::text AS "email!""#,
            Uuid::now_v7(),
            Uuid::new_v4(),
            new_user.name,
            new_user.email,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn upsert_from_accounts(
        &self,
        executor: impl PgExecutor<'_>,
        accounts_user: &AccountsUser<'_>,
    ) -> Result<RecordedUser, sqlx::Error> {
        sqlx::query_as!(
            RecordedUser,
            r#"INSERT INTO users (id, security_ref, name, email)
               VALUES ($1, $2, $3, $4::text::citext)
               ON CONFLICT (id) DO UPDATE
               SET name = EXCLUDED.name, email = EXCLUDED.email, updated_at = now()
               RETURNING id, security_ref, name, email::text AS "email!", (xmax = 0) AS "is_new!""#,
            accounts_user.id,
            Uuid::new_v4(),
            accounts_user.name,
            accounts_user.email,
        )
        .fetch_one(executor)
        .await
    }

    pub async fn find_by_id(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
    ) -> Result<Option<User>, sqlx::Error> {
        sqlx::query_as!(
            User,
            r#"SELECT id, security_ref, name, email::text AS "email!"
               FROM users
               WHERE id = $1"#,
            user_id,
        )
        .fetch_optional(executor)
        .await
    }

    pub async fn delete(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query!("DELETE FROM users WHERE id = $1", user_id)
            .execute(executor)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use sqlx::PgPool;

    use super::*;

    pub(crate) fn new_user_with_email(email: &str) -> NewUser {
        NewUser {
            name: String::from("Shan Padayhag"),
            email: email.to_owned(),
        }
    }

    #[sqlx::test]
    async fn creates_a_user_with_its_own_security_ref(db_pool: PgPool) {
        let created_user = PostgresUserSource
            .insert_if_email_free(&db_pool, &new_user_with_email("person@example.com"))
            .await
            .expect("insert should succeed")
            .expect("the email should be free");

        assert_eq!(created_user.id.get_version_num(), 7);
        assert_ne!(created_user.security_ref, created_user.id);
    }

    #[sqlx::test]
    async fn refuses_an_email_that_is_taken_in_any_case(db_pool: PgPool) {
        PostgresUserSource
            .insert_if_email_free(&db_pool, &new_user_with_email("person@example.com"))
            .await
            .expect("insert should succeed");

        let repeated_insert = PostgresUserSource
            .insert_if_email_free(&db_pool, &new_user_with_email("PERSON@Example.com"))
            .await
            .expect("insert should run");

        assert_eq!(repeated_insert, None);
    }

    #[sqlx::test]
    async fn finds_a_user_by_id_and_deletes_it(db_pool: PgPool) {
        let created_user = PostgresUserSource
            .insert_if_email_free(&db_pool, &new_user_with_email("person@example.com"))
            .await
            .expect("insert should succeed")
            .expect("the email should be free");

        let found_user = PostgresUserSource
            .find_by_id(&db_pool, created_user.id)
            .await
            .expect("lookup should succeed");
        PostgresUserSource
            .delete(&db_pool, created_user.id)
            .await
            .expect("delete should succeed");

        assert_eq!(found_user, Some(created_user.clone()));
        assert_eq!(
            PostgresUserSource
                .find_by_id(&db_pool, created_user.id)
                .await
                .expect("lookup should succeed"),
            None
        );
    }
}
