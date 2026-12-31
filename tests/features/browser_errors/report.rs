use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{
    build_test_app, capture_logs, post_json, post_json_with_cookies, sign_in_new_person,
};

fn crash_report() -> Value {
    json!({
        "kind": "TypeError",
        "page": "/board",
        "version": "3.14.0",
        "frames": [{ "file": "/_next/static/chunks/ab12.js", "line": 1, "column": 4821 }]
    })
}

#[sqlx::test]
async fn a_good_report_answers_204_and_writes_one_warning(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let (captured_logs, _subscriber_guard) = capture_logs();

    let response = post_json_with_cookies(
        build_test_app(db_pool),
        "/client-errors",
        crash_report(),
        &signed_in_person.session_cookies,
    )
    .await;

    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let warning_lines: Vec<Value> = captured_logs
        .lines()
        .into_iter()
        .filter(|log_line| log_line["level"] == "WARN")
        .collect();
    assert_eq!(warning_lines.len(), 1);
    assert_eq!(warning_lines[0]["message"], "browser error");
    assert_eq!(warning_lines[0]["kind"], "TypeError");
    assert_eq!(warning_lines[0]["page"], "/board");
    assert_eq!(warning_lines[0]["version"], "3.14.0");
    assert_eq!(
        warning_lines[0]["frames"],
        "/_next/static/chunks/ab12.js:1:4821"
    );
    assert!(!captured_logs.text().contains("security_ref"));
}

#[sqlx::test]
async fn a_report_without_a_session_is_refused(db_pool: PgPool) {
    let response = post_json(build_test_app(db_pool), "/client-errors", crash_report()).await;

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn a_report_with_anything_unexpected_is_refused_and_not_logged(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let (captured_logs, _subscriber_guard) = capture_logs();
    let frame_with_text = json!([{
        "file": "/_next/static/chunks/ab12.js", "line": 1, "column": 1, "text": "private words"
    }]);
    for (changed_field, unexpected_value) in [
        ("page", json!("/private-words")),
        ("version", json!("private words")),
        ("message", json!("private words")),
        (
            "frames",
            json!([{ "file": "https://private.test/a.js", "line": 1, "column": 1 }]),
        ),
        ("frames", frame_with_text),
    ] {
        let mut unexpected_report = crash_report();
        unexpected_report[changed_field] = unexpected_value;

        let response = post_json_with_cookies(
            build_test_app(db_pool.clone()),
            "/client-errors",
            unexpected_report,
            &signed_in_person.session_cookies,
        )
        .await;

        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{changed_field}"
        );
    }
    assert!(!captured_logs.text().contains("browser error"));
    assert!(!captured_logs.text().contains("private"));
}

#[sqlx::test]
async fn the_twenty_first_report_in_an_hour_is_refused(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let mut statuses = Vec::with_capacity(21);
    for _ in 0..21 {
        let response = post_json_with_cookies(
            build_test_app(db_pool.clone()),
            "/client-errors",
            crash_report(),
            &signed_in_person.session_cookies,
        )
        .await;
        statuses.push(response.status());
    }

    assert!(
        statuses[..20]
            .iter()
            .all(|status| *status == StatusCode::NO_CONTENT)
    );
    assert_eq!(statuses[20], StatusCode::TOO_MANY_REQUESTS);
}
