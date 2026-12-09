use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use daibx_api::features::security_log::actions::list_security_events_for_subject::ListSecurityEventsForSubject;
use daibx_api::features::security_log::entities::security_event::SecurityEventType;
use p256::ecdsa::SigningKey;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::accounts_support::{
    ACCOUNTS_KEY_ID, AccountsPerson, BACKCHANNEL_LOGOUT_EVENT, FakeAccounts,
    LOGOUT_TOKEN_VALID_FOR_SECONDS, now_unix_seconds, sign_in_through_accounts, urlencode,
};
use crate::support::{build_test_app_with, capture_logs, get_with_cookies, send};

pub async fn post_logout_token(
    db_pool: &PgPool,
    fake_accounts: &FakeAccounts,
    logout_token: &str,
) -> Response<Body> {
    let request = Request::post("/auth/backchannel")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(format!(
            "logout_token={}",
            urlencode(logout_token)
        )))
        .expect("test request should build");
    send(
        build_test_app_with(db_pool.clone(), fake_accounts.app_config()),
        request,
    )
    .await
}

async fn session_status(
    db_pool: &PgPool,
    fake_accounts: &FakeAccounts,
    session_cookies: &str,
) -> StatusCode {
    get_with_cookies(
        build_test_app_with(db_pool.clone(), fake_accounts.app_config()),
        "/auth/session",
        session_cookies,
    )
    .await
    .status()
}

async fn sign_in_on_two_devices(
    db_pool: &PgPool,
    fake_accounts: &FakeAccounts,
    accounts_person: &mut AccountsPerson,
) -> (String, String) {
    let first_cookies = sign_in_through_accounts(db_pool, fake_accounts, accounts_person, "/")
        .await
        .session_cookies;
    let first_sid = accounts_person.accounts_sid;
    accounts_person.accounts_sid = Uuid::now_v7();
    let second_accounts = FakeAccounts::start().await;
    let second_cookies = sign_in_through_accounts(db_pool, &second_accounts, accounts_person, "/")
        .await
        .session_cookies;
    accounts_person.accounts_sid = first_sid;
    (first_cookies, second_cookies)
}

#[sqlx::test]
async fn a_sign_out_with_a_session_id_ends_only_that_session(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let mut accounts_person = AccountsPerson::new();
    let (first_cookies, second_cookies) =
        sign_in_on_two_devices(&db_pool, &fake_accounts, &mut accounts_person).await;

    let response = post_logout_token(
        &db_pool,
        &fake_accounts,
        &fake_accounts.logout_token(
            &accounts_person,
            "message-1",
            BACKCHANNEL_LOGOUT_EVENT,
            Some(accounts_person.accounts_sid),
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        session_status(&db_pool, &fake_accounts, &first_cookies).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        session_status(&db_pool, &fake_accounts, &second_cookies).await,
        StatusCode::OK
    );
}

#[sqlx::test]
async fn a_sign_out_without_a_session_id_ends_every_session(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let mut accounts_person = AccountsPerson::new();
    let (first_cookies, second_cookies) =
        sign_in_on_two_devices(&db_pool, &fake_accounts, &mut accounts_person).await;

    let response = post_logout_token(
        &db_pool,
        &fake_accounts,
        &fake_accounts.logout_token(
            &accounts_person,
            "message-1",
            BACKCHANNEL_LOGOUT_EVENT,
            None,
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    for session_cookies in [first_cookies, second_cookies] {
        assert_eq!(
            session_status(&db_pool, &fake_accounts, &session_cookies).await,
            StatusCode::UNAUTHORIZED
        );
    }
}

#[sqlx::test]
async fn an_erase_removes_the_person_and_keeps_the_security_log(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let accounts_person = AccountsPerson::new();
    sign_in_through_accounts(&db_pool, &fake_accounts, &accounts_person, "/").await;
    let security_ref: Uuid = sqlx::query_scalar("SELECT security_ref FROM users WHERE id = $1")
        .bind(accounts_person.user_id)
        .fetch_one(&db_pool)
        .await
        .expect("the person should exist");

    let response = post_logout_token(
        &db_pool,
        &fake_accounts,
        &fake_accounts.logout_token(
            &accounts_person,
            "message-1",
            &fake_accounts.erase_event(),
            None,
        ),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let remaining_rows: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM users WHERE id = $1) + (SELECT count(*) FROM sessions WHERE user_id = $1)",
    )
    .bind(accounts_person.user_id)
    .fetch_one(&db_pool)
    .await
    .expect("counting should succeed");
    assert_eq!(remaining_rows, 0);
    let security_events = ListSecurityEventsForSubject::new()
        .execute(&db_pool, security_ref)
        .await
        .expect("listing should succeed");
    let erase_event = security_events
        .iter()
        .find(|security_event| security_event.event_type == SecurityEventType::AccountDeleted)
        .expect("the erase should be logged");
    assert_eq!(erase_event.details, json!({ "erased_by": "accounts" }));
}

#[sqlx::test]
async fn a_replayed_message_is_answered_but_not_acted_on_twice(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let accounts_person = AccountsPerson::new();
    sign_in_through_accounts(&db_pool, &fake_accounts, &accounts_person, "/").await;
    let logout_token = fake_accounts.logout_token(
        &accounts_person,
        "message-1",
        BACKCHANNEL_LOGOUT_EVENT,
        None,
    );
    assert_eq!(
        post_logout_token(&db_pool, &fake_accounts, &logout_token)
            .await
            .status(),
        StatusCode::OK
    );
    let signed_in_again = sign_in_through_accounts(
        &db_pool,
        &FakeAccounts::start().await,
        &accounts_person,
        "/",
    )
    .await;

    let replayed_response = post_logout_token(&db_pool, &fake_accounts, &logout_token).await;

    assert_eq!(replayed_response.status(), StatusCode::OK);
    assert_eq!(
        session_status(&db_pool, &fake_accounts, &signed_in_again.session_cookies).await,
        StatusCode::OK
    );
}

#[sqlx::test]
async fn refuses_a_bad_signature_another_audience_or_no_events_with_a_400(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let accounts_person = AccountsPerson::new();
    let issued_at = now_unix_seconds();
    let claims_for = |audience: &str, events: serde_json::Value| {
        json!({
            "iss": fake_accounts.issuer(),
            "aud": audience,
            "iat": issued_at,
            "exp": issued_at + LOGOUT_TOKEN_VALID_FOR_SECONDS,
            "jti": Uuid::new_v4().to_string(),
            "sub": accounts_person.user_id.to_string(),
            "events": events,
        })
    };
    let forged_token = daibx_api::core::security::es256_jwt::sign_es256_jwt(
        &SigningKey::from_slice(&[9; 32]).expect("a constant scalar is a valid key"),
        ACCOUNTS_KEY_ID,
        "logout+jwt",
        &claims_for("daibx", json!({ BACKCHANNEL_LOGOUT_EVENT: {} })),
    );
    let refused_tokens = [
        ("token_bad_signature", forged_token),
        (
            "token_wrong_audience",
            fake_accounts.sign(
                "logout+jwt",
                &claims_for("study-aid", json!({ BACKCHANNEL_LOGOUT_EVENT: {} })),
            ),
        ),
        (
            "token_missing_claim",
            fake_accounts.sign("logout+jwt", &claims_for("daibx", json!({}))),
        ),
    ];

    for (expected_reason, refused_token) in refused_tokens {
        let (captured_logs, _log_guard) = capture_logs();

        let response = post_logout_token(&db_pool, &fake_accounts, &refused_token).await;

        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "{expected_reason}"
        );
        assert!(
            captured_logs.text().contains(expected_reason),
            "{expected_reason}: {}",
            captured_logs.text()
        );
    }
}
