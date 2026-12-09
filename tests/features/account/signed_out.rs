use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;

use crate::support::{build_test_app, get, patch_json_with_cookies};

#[sqlx::test]
async fn every_account_endpoint_that_needs_a_session_returns_401_without_one(db_pool: PgPool) {
    for request_path in ["/account", "/account/time-tracking"] {
        let response = get(build_test_app(db_pool.clone()), request_path).await;
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "GET {request_path}"
        );
    }
    let patch_response = patch_json_with_cookies(
        build_test_app(db_pool.clone()),
        "/account",
        json!({ "theme": "dark" }),
        "",
    )
    .await;
    assert_eq!(
        patch_response.status(),
        StatusCode::UNAUTHORIZED,
        "PATCH /account"
    );
}
