use axum::body::Body;
use axum::http::{Response, StatusCode};
use daibx_api::features::security_log::entities::security_event::SecurityEventType;
use serde_json::json;
use sqlx::PgPool;

use crate::support::{
    build_test_app, find_set_cookie, get_with_cookies, post_json_with_cookies,
    recorded_event_types, response_json, set_cookie_headers, sign_in_elsewhere, sign_in_new_person,
};

async fn post_with_cookies(
    db_pool: &PgPool,
    request_path: &str,
    cookie_header: &str,
) -> Response<Body> {
    post_json_with_cookies(
        build_test_app(db_pool.clone()),
        request_path,
        json!({}),
        cookie_header,
    )
    .await
}

async fn session_status(db_pool: &PgPool, cookie_header: &str) -> StatusCode {
    get_with_cookies(
        build_test_app(db_pool.clone()),
        "/auth/session",
        cookie_header,
    )
    .await
    .status()
}

#[sqlx::test]
async fn sign_out_revokes_this_session_only(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let other_session_cookies = sign_in_elsewhere(&db_pool, &signed_in_person).await;

    let response = post_with_cookies(&db_pool, "/auth/sign-out", &other_session_cookies).await;

    assert_eq!(response.status(), StatusCode::OK);
    let set_cookies = set_cookie_headers(&response);
    for cookie_name in ["__Host-daibx_access", "__Host-daibx_refresh"] {
        assert!(find_set_cookie(&set_cookies, cookie_name).contains("Max-Age=0"));
    }
    let redirect = response_json(response).await["redirect"]
        .as_str()
        .expect("sign-out should answer with a redirect")
        .to_owned();
    assert!(
        redirect.starts_with("http://127.0.0.1:9/oauth/end-session?id_token_hint="),
        "sign-out should continue at Accounts, got {redirect}"
    );
    assert_eq!(
        session_status(&db_pool, &other_session_cookies).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post_with_cookies(&db_pool, "/auth/refresh", &other_session_cookies)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        session_status(&db_pool, &signed_in_person.session_cookies).await,
        StatusCode::OK,
        "only this session ends"
    );
    assert!(
        recorded_event_types(&db_pool, &signed_in_person.email)
            .await
            .contains(&SecurityEventType::SessionRevoked)
    );
}

#[sqlx::test]
async fn sign_out_returns_401_without_a_session(db_pool: PgPool) {
    assert_eq!(
        post_with_cookies(&db_pool, "/auth/sign-out", "")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}
