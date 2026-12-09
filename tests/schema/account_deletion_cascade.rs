use sqlx::PgPool;

use crate::support::{count_rows, random_hash, seed_session, seed_user};

const USER_OWNED_TABLES: [&str; 3] = ["sessions", "session_tokens", "users"];

#[sqlx::test]
async fn deleting_a_user_removes_every_row_they_own(db_pool: PgPool) {
    let user_id = seed_user(&db_pool, "owner@example.com").await;
    let session_id = seed_session(&db_pool, user_id, "1 minute").await;
    sqlx::query(
        "INSERT INTO session_tokens (id, session_id, kind, token_hash, expires_at)
         VALUES (gen_random_uuid(), $1, 'refresh', $2, now() + interval '7 days')",
    )
    .bind(session_id)
    .bind(random_hash())
    .execute(&db_pool)
    .await
    .expect("session token insert should succeed");

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&db_pool)
        .await
        .expect("user delete should succeed");

    for user_owned_table in USER_OWNED_TABLES {
        assert_eq!(
            count_rows(&db_pool, user_owned_table).await,
            0,
            "{user_owned_table} should be empty after the user is deleted"
        );
    }
}

#[sqlx::test]
async fn refuses_two_accounts_with_the_same_email_in_any_case(db_pool: PgPool) {
    seed_user(&db_pool, "Person@Example.com").await;

    let duplicate_insert = sqlx::query(
        "INSERT INTO users (id, security_ref, name, email)
         VALUES (gen_random_uuid(), gen_random_uuid(), 'Copy', 'person@example.com')",
    )
    .execute(&db_pool)
    .await;

    assert!(duplicate_insert.is_err());
}
