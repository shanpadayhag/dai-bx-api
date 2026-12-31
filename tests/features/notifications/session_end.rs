use axum::http::StatusCode;
use daibx_api::features::security_log::entities::security_event::SecurityEventType;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::accounts_support::{BACKCHANNEL_LOGOUT_EVENT, FakeAccounts};
use crate::auth::backchannel::post_logout_token;
use crate::notifications::devices::device_body;
use crate::support::{
    build_test_app, get_with_cookies, post_json_with_cookies, recorded_event_types, response_json,
    sign_in_elsewhere, sign_in_new_person,
};

async fn register_from(db_pool: &PgPool, session_cookies: &str, endpoint_suffix: &str) {
    let response = post_json_with_cookies(
        build_test_app(db_pool.clone()),
        "/push-devices",
        device_body(endpoint_suffix),
        session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
}

async fn listed_device_count(db_pool: &PgPool, session_cookies: &str) -> usize {
    let response = get_with_cookies(
        build_test_app(db_pool.clone()),
        "/account/notifications",
        session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await["devices"]
        .as_array()
        .map(Vec::len)
        .unwrap_or_default()
}

async fn post_from(
    db_pool: &PgPool,
    request_path: &str,
    request_body: Value,
    session_cookies: &str,
) -> StatusCode {
    post_json_with_cookies(
        build_test_app(db_pool.clone()),
        request_path,
        request_body,
        session_cookies,
    )
    .await
    .status()
}

#[sqlx::test]
async fn signing_out_removes_only_the_devices_of_that_session(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let other_session_cookies = sign_in_elsewhere(&db_pool, &signed_in_person).await;
    register_from(&db_pool, &signed_in_person.session_cookies, "laptop").await;
    register_from(&db_pool, &other_session_cookies, "phone").await;

    let sign_out_status = post_from(
        &db_pool,
        "/auth/sign-out",
        json!({}),
        &other_session_cookies,
    )
    .await;

    assert_eq!(sign_out_status, StatusCode::OK);
    assert_eq!(
        listed_device_count(&db_pool, &signed_in_person.session_cookies).await,
        1
    );
    assert!(
        recorded_event_types(&db_pool, &signed_in_person.email)
            .await
            .contains(&SecurityEventType::PushDeviceRemoved)
    );
}

#[sqlx::test]
async fn signing_out_everywhere_in_accounts_removes_every_device(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let other_session_cookies = sign_in_elsewhere(&db_pool, &signed_in_person).await;
    register_from(&db_pool, &signed_in_person.session_cookies, "laptop").await;
    register_from(&db_pool, &other_session_cookies, "phone").await;
    let fake_accounts = FakeAccounts::start().await;

    let logout_response = post_logout_token(
        &db_pool,
        &fake_accounts,
        &fake_accounts.logout_token(
            &signed_in_person.accounts_person,
            "message-1",
            BACKCHANNEL_LOGOUT_EVENT,
            None,
        ),
    )
    .await;
    let remaining_device_count: i64 = sqlx::query_scalar("SELECT count(*) FROM push_devices")
        .fetch_one(&db_pool)
        .await
        .expect("device count should succeed");

    assert_eq!(logout_response.status(), StatusCode::OK);
    assert_eq!(remaining_device_count, 0);
}

#[sqlx::test]
async fn signing_out_everywhere_also_removes_a_device_whose_session_is_gone(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let other_person = sign_in_new_person(&db_pool).await;
    register_from(&db_pool, &signed_in_person.session_cookies, "phone").await;
    register_from(&db_pool, &other_person.session_cookies, "other").await;
    sqlx::query("DELETE FROM sessions")
        .execute(&db_pool)
        .await
        .expect("purging sessions should succeed");
    let fake_accounts = FakeAccounts::start().await;

    let logout_response = post_logout_token(
        &db_pool,
        &fake_accounts,
        &fake_accounts.logout_token(
            &signed_in_person.accounts_person,
            "message-1",
            BACKCHANNEL_LOGOUT_EVENT,
            None,
        ),
    )
    .await;

    assert_eq!(logout_response.status(), StatusCode::OK);
    let remaining_owner_emails: Vec<String> = sqlx::query_scalar(
        "SELECT users.email::text FROM push_devices JOIN users ON users.id = push_devices.user_id",
    )
    .fetch_all(&db_pool)
    .await
    .expect("listing devices should succeed");
    assert_eq!(remaining_owner_emails, vec![other_person.email.clone()]);
    assert!(
        recorded_event_types(&db_pool, &signed_in_person.email)
            .await
            .contains(&SecurityEventType::PushDeviceRemoved)
    );
}
