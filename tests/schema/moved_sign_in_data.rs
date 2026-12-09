use sqlx::PgPool;

use crate::support::{DROP_MOVED_SIGN_IN_DATA_VERSION, migrate_between, seed_user_with_password};

const MOVED_TABLES: [&str; 7] = [
    "invites",
    "email_tokens",
    "auth_challenges",
    "remembered_devices",
    "recovery_codes",
    "known_browsers",
    "pending_sign_in_alerts",
];

const MOVED_USER_COLUMNS: [&str; 7] = [
    "email_verified_at",
    "password_hash",
    "totp_secret_encrypted",
    "totp_last_used_step",
    "mfa_enabled_at",
    "terms_version",
    "terms_presented_at",
];

#[sqlx::test]
async fn holds_no_table_that_moved_to_accounts(db_pool: PgPool) {
    let remaining_tables: Vec<String> = sqlx::query_scalar(
        "SELECT relname::text FROM pg_class
         WHERE relnamespace = 'public'::regnamespace AND relkind = 'r'
           AND relname = ANY($1)
         ORDER BY relname",
    )
    .bind(&MOVED_TABLES[..])
    .fetch_all(&db_pool)
    .await
    .expect("catalog query should succeed");

    assert!(
        remaining_tables.is_empty(),
        "tables that moved to Accounts are still here: {remaining_tables:?}"
    );
}

#[sqlx::test]
async fn keeps_no_credential_on_users(db_pool: PgPool) {
    let remaining_columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name = 'users'
           AND column_name = ANY($1)
         ORDER BY column_name",
    )
    .bind(&MOVED_USER_COLUMNS[..])
    .fetch_all(&db_pool)
    .await
    .expect("catalog query should succeed");

    assert!(
        remaining_columns.is_empty(),
        "user columns that moved to Accounts are still here: {remaining_columns:?}"
    );
}

#[sqlx::test]
async fn leaves_the_invite_operator_no_table(db_pool: PgPool) {
    let invite_operator_grant_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.role_table_grants
         WHERE grantee = 'invite_operator' AND table_schema = 'public'",
    )
    .fetch_one(&db_pool)
    .await
    .expect("catalog query should succeed");

    assert_eq!(invite_operator_grant_count, 0);
}

async fn apply_the_drop(db_pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(include_str!(
        "../../migrations/20261210090000_drop_moved_sign_in_data.sql"
    ))
    .execute(db_pool)
    .await
    .map(|_| ())
}

#[sqlx::test(migrations = false)]
async fn refuses_to_drop_a_password_while_accounts_is_missing(db_pool: PgPool) {
    migrate_between(&db_pool, 0, DROP_MOVED_SIGN_IN_DATA_VERSION).await;
    seed_user_with_password(&db_pool, "owner@example.com").await;

    let drop_error = apply_the_drop(&db_pool)
        .await
        .expect_err("the drop should be refused");

    assert!(
        drop_error
            .to_string()
            .contains("run ops/move-daibx-accounts.sql first")
    );
}

#[sqlx::test(migrations = false)]
async fn refuses_to_drop_a_password_accounts_does_not_hold(db_pool: PgPool) {
    migrate_between(&db_pool, 0, DROP_MOVED_SIGN_IN_DATA_VERSION).await;
    let moved_user_id = seed_user_with_password(&db_pool, "moved@example.com").await;
    seed_user_with_password(&db_pool, "left-behind@example.com").await;
    sqlx::raw_sql("CREATE SCHEMA accounts; CREATE TABLE accounts.users (id uuid PRIMARY KEY)")
        .execute(&db_pool)
        .await
        .expect("a stand-in Accounts table should be created");
    sqlx::query("INSERT INTO accounts.users (id) VALUES ($1)")
        .bind(moved_user_id)
        .execute(&db_pool)
        .await
        .expect("the moved user should be recorded");

    let drop_error = apply_the_drop(&db_pool)
        .await
        .expect_err("the drop should be refused");

    assert!(
        drop_error
            .to_string()
            .contains("1 DaiBX users are not in Accounts yet")
    );
}

#[sqlx::test(migrations = false)]
async fn drops_the_credentials_once_accounts_holds_every_user(db_pool: PgPool) {
    migrate_between(&db_pool, 0, DROP_MOVED_SIGN_IN_DATA_VERSION).await;
    let moved_user_id = seed_user_with_password(&db_pool, "moved@example.com").await;
    sqlx::raw_sql("CREATE SCHEMA accounts; CREATE TABLE accounts.users (id uuid PRIMARY KEY)")
        .execute(&db_pool)
        .await
        .expect("a stand-in Accounts table should be created");
    sqlx::query("INSERT INTO accounts.users (id) VALUES ($1)")
        .bind(moved_user_id)
        .execute(&db_pool)
        .await
        .expect("the moved user should be recorded");

    apply_the_drop(&db_pool)
        .await
        .expect("the drop should apply");

    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT email::text FROM users WHERE id = $1")
            .bind(moved_user_id)
            .fetch_one(&db_pool)
            .await
            .expect("the user should remain"),
        "moved@example.com"
    );
}
