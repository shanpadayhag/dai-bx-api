use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::boards::create::{board_id, create_board};
use crate::support::{
    build_test_app, capture_logs, get, get_with_cookies, patch_json_with_cookies, send,
    sign_in_new_person,
};

async fn read_security_ref(db_pool: &PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT security_ref FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(db_pool)
        .await
        .expect("reading the security reference should succeed")
}

#[sqlx::test]
async fn another_accounts_record_logs_the_route_and_account_without_the_id(db_pool: PgPool) {
    let board_owner = sign_in_new_person(&db_pool).await;
    let other_person = sign_in_new_person(&db_pool).await;
    let created_board = create_board(&db_pool, &board_owner, "Private").await;
    let owned_board_id = board_id(&created_board);
    let other_security_ref = read_security_ref(&db_pool, &other_person.email).await;
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = patch_json_with_cookies(
        build_test_app(db_pool),
        &format!("/boards/{owned_board_id}"),
        json!({ "name": "Taken" }),
        &other_person.session_cookies,
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let request_lines = captured_logs.request_lines();
    assert_eq!(request_lines.len(), 1);
    assert_eq!(request_lines[0]["route"], "/boards/{board_id}");
    assert_eq!(request_lines[0]["method"], "PATCH");
    assert_eq!(request_lines[0]["status"], 404);
    assert_eq!(
        request_lines[0]["security_ref"],
        other_security_ref.to_string()
    );
    let log_text = captured_logs.text();
    assert!(!log_text.contains(&owned_board_id.to_string()));
    assert!(!log_text.contains("Taken"));
}

#[sqlx::test]
async fn a_signed_out_request_logs_no_account(db_pool: PgPool) {
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = get(build_test_app(db_pool), "/account").await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let request_lines = captured_logs.request_lines();
    assert_eq!(request_lines.len(), 1);
    assert_eq!(request_lines[0]["route"], "/account");
    assert_eq!(request_lines[0]["status"], 401);
    assert!(request_lines[0].get("security_ref").is_none());
}

#[sqlx::test]
async fn an_unknown_path_is_logged_without_the_path(db_pool: PgPool) {
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = get(
        build_test_app(db_pool),
        "/no-such/private-value?token=hidden",
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(captured_logs.request_lines()[0]["route"], "unmatched");
    let log_text = captured_logs.text();
    assert!(!log_text.contains("private-value"));
    assert!(!log_text.contains("hidden"));
}

#[sqlx::test]
async fn a_cross_site_request_is_logged(db_pool: PgPool) {
    let (captured_logs, _subscriber_guard) = capture_logs();
    let request = Request::post("/auth/sign-out")
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "cross-site")
        .body(Body::from("{}"))
        .expect("test request should build");

    let response = send(build_test_app(db_pool), request).await;

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let request_lines = captured_logs.request_lines();
    assert_eq!(request_lines[0]["route"], "/auth/sign-out");
    assert_eq!(request_lines[0]["status"], 403);
}

#[sqlx::test]
async fn an_answered_request_logs_its_route_and_time_and_no_account(db_pool: PgPool) {
    let board_owner = sign_in_new_person(&db_pool).await;
    let created_board = create_board(&db_pool, &board_owner, "Private").await;
    let owned_board_id = board_id(&created_board);
    let security_ref = read_security_ref(&db_pool, &board_owner.email).await;
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = patch_json_with_cookies(
        build_test_app(db_pool),
        &format!("/boards/{owned_board_id}?note=hidden"),
        json!({ "name": "Renamed" }),
        &board_owner.session_cookies,
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let request_lines = captured_logs.request_lines();
    assert_eq!(request_lines.len(), 1);
    assert_eq!(request_lines[0]["level"], "INFO");
    assert_eq!(request_lines[0]["method"], "PATCH");
    assert_eq!(request_lines[0]["route"], "/boards/{board_id}");
    assert_eq!(request_lines[0]["status"], 200);
    assert!(request_lines[0]["request_id"].is_string());
    let log_text = captured_logs.text();
    for private_text in [
        owned_board_id.to_string(),
        security_ref.to_string(),
        String::from("hidden"),
        String::from("Renamed"),
        board_owner.email,
    ] {
        assert!(!log_text.contains(&private_text), "{private_text}");
    }
}

#[sqlx::test]
async fn a_server_error_is_an_error_line_that_shares_its_id_with_the_cause(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    db_pool.close().await;
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = get_with_cookies(
        build_test_app(db_pool),
        "/account?note=hidden",
        &signed_in_person.session_cookies,
    )
    .await;

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let request_lines = captured_logs.request_lines();
    assert_eq!(request_lines.len(), 1);
    assert_eq!(request_lines[0]["level"], "ERROR");
    assert_eq!(request_lines[0]["route"], "/account");
    assert_eq!(request_lines[0]["status"], 500);
    let cause_line = captured_logs
        .lines()
        .into_iter()
        .find(|log_line| log_line["error"].is_string())
        .expect("the cause should have its own line");
    assert_eq!(cause_line["level"], "ERROR");
    assert_eq!(
        cause_line["span"]["request_id"],
        request_lines[0]["request_id"]
    );
    assert!(!captured_logs.text().contains("hidden"));
}
