use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use sqlx::PgPool;

use crate::calendar_events::create::event_id;
use crate::card_schedules::create::read_card;
use crate::cards::triggers::{import_linked_tasks, release_board};
use crate::support::{
    SignedInPerson, build_test_app, get_with_cookies, patch_json_with_cookies,
    post_json_with_cookies, response_json, send, sign_in_new_person,
};
use crate::task_groups::create::create_group;
use crate::task_groups::unchecks::{tick_before_the_last_uncheck, uncheck_every_midnight};
use crate::tasks::completion::set_task_done;
use crate::tasks::create::task_id_named;
use crate::tracking::finish::post_finish;
use crate::tracking::start::start_task;

const WRITE_LIMIT_PER_WINDOW: usize = 600;

async fn post_visibility(
    db_pool: &PgPool,
    task_group_id: &str,
    visibility_action: &str,
    session_cookies: &str,
) -> axum::response::Response {
    post_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/task-groups/{task_group_id}/{visibility_action}"),
        json!({}),
        session_cookies,
    )
    .await
}

pub async fn hide_group(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    task_group_id: &str,
) -> serde_json::Value {
    let response = post_visibility(
        db_pool,
        task_group_id,
        "hide",
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

async fn show_group(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    task_group_id: &str,
) -> serde_json::Value {
    let response = post_visibility(
        db_pool,
        task_group_id,
        "show",
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

async fn new_group_id(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    group_name: &str,
) -> String {
    create_group(db_pool, signed_in_person, json!({ "name": group_name })).await["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

async fn list_groups(db_pool: &PgPool, signed_in_person: &SignedInPerson) -> serde_json::Value {
    response_json(
        get_with_cookies(
            build_test_app(db_pool.clone()),
            "/task-groups",
            &signed_in_person.session_cookies,
        )
        .await,
    )
    .await
}

async fn hidden_at_text(db_pool: &PgPool, task_group_id: &str) -> Option<String> {
    sqlx::query_scalar("SELECT hidden_at::text FROM task_groups WHERE id = $1::text::uuid")
        .bind(task_group_id)
        .fetch_one(db_pool)
        .await
        .expect("reading hidden_at should run")
}

#[sqlx::test]
async fn hides_a_group_and_shows_it_again(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let task_group_id = new_group_id(&db_pool, &signed_in_person, "Tax return").await;
    let shown_group = list_groups(&db_pool, &signed_in_person).await[0].clone();

    let hidden_group = hide_group(&db_pool, &signed_in_person, &task_group_id).await;
    let listed_while_hidden = list_groups(&db_pool, &signed_in_person).await;
    let group_shown_again = show_group(&db_pool, &signed_in_person, &task_group_id).await;

    assert_eq!(shown_group["hidden"], false);
    assert_eq!(hidden_group["hidden"], true);
    assert_eq!(hidden_group["name"], "Tax return");
    assert_eq!(listed_while_hidden[0], hidden_group);
    assert_eq!(group_shown_again, shown_group);
}

#[sqlx::test]
async fn hiding_twice_keeps_the_first_moment_and_showing_twice_changes_nothing(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let task_group_id = new_group_id(&db_pool, &signed_in_person, "Tax return").await;

    hide_group(&db_pool, &signed_in_person, &task_group_id).await;
    let first_hidden_at = hidden_at_text(&db_pool, &task_group_id).await;
    let hidden_again = hide_group(&db_pool, &signed_in_person, &task_group_id).await;
    let second_hidden_at = hidden_at_text(&db_pool, &task_group_id).await;
    show_group(&db_pool, &signed_in_person, &task_group_id).await;
    let shown_again = show_group(&db_pool, &signed_in_person, &task_group_id).await;

    assert!(first_hidden_at.is_some());
    assert_eq!(first_hidden_at, second_hidden_at);
    assert_eq!(hidden_again["hidden"], true);
    assert_eq!(shown_again["hidden"], false);
    assert_eq!(hidden_at_text(&db_pool, &task_group_id).await, None);
}

#[sqlx::test]
async fn answers_not_found_for_someone_else_s_an_unknown_or_a_malformed_group(db_pool: PgPool) {
    let owner = sign_in_new_person(&db_pool).await;
    let other_person = sign_in_new_person(&db_pool).await;
    let owner_group_id = new_group_id(&db_pool, &owner, "Mine").await;

    for task_group_id in [
        owner_group_id.as_str(),
        "0190a000-0000-7000-8000-000000000000",
        "not-a-uuid",
    ] {
        for visibility_action in ["hide", "show"] {
            let response = post_visibility(
                &db_pool,
                task_group_id,
                visibility_action,
                &other_person.session_cookies,
            )
            .await;
            assert_eq!(
                response.status(),
                StatusCode::NOT_FOUND,
                "{visibility_action} {task_group_id}"
            );
        }
    }
    assert_eq!(hidden_at_text(&db_pool, &owner_group_id).await, None);
}

#[sqlx::test]
async fn hiding_and_showing_need_a_session_and_a_same_origin_request(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let task_group_id = new_group_id(&db_pool, &signed_in_person, "Tax return").await;

    for visibility_action in ["hide", "show"] {
        let signed_out = post_visibility(&db_pool, &task_group_id, visibility_action, "").await;
        let cross_site_request =
            Request::post(format!("/task-groups/{task_group_id}/{visibility_action}"))
                .header("sec-fetch-site", "cross-site")
                .header("content-type", "application/json")
                .header(header::COOKIE, &signed_in_person.session_cookies)
                .body(Body::from("{}"))
                .expect("test request should build");
        let cross_site = send(build_test_app(db_pool.clone()), cross_site_request).await;

        assert_eq!(signed_out.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(cross_site.status(), StatusCode::FORBIDDEN);
    }
}

#[sqlx::test]
async fn hiding_counts_towards_the_600_writes_in_ten_minutes_limit(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let task_group_id = new_group_id(&db_pool, &signed_in_person, "Tax return").await;

    for _ in 1..WRITE_LIMIT_PER_WINDOW {
        hide_group(&db_pool, &signed_in_person, &task_group_id).await;
    }
    let blocked_response = post_visibility(
        &db_pool,
        &task_group_id,
        "show",
        &signed_in_person.session_cookies,
    )
    .await;

    assert_eq!(blocked_response.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn renaming_a_hidden_group_keeps_it_hidden(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let task_group_id = new_group_id(&db_pool, &signed_in_person, "Tax return").await;
    hide_group(&db_pool, &signed_in_person, &task_group_id).await;

    let response = patch_json_with_cookies(
        build_test_app(db_pool),
        &format!("/task-groups/{task_group_id}"),
        json!({ "name": "Taxes" }),
        &signed_in_person.session_cookies,
    )
    .await;

    let renamed_group = response_json(response).await;
    assert_eq!(renamed_group["name"], "Taxes");
    assert_eq!(renamed_group["hidden"], true);
}

#[sqlx::test]
async fn a_running_task_finishes_and_its_card_still_counts_it_while_hidden(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Draft", "Publish"],
    )
    .await;
    let running_item = start_task(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Draft"),
    )
    .await;
    hide_group(
        &db_pool,
        &signed_in_person,
        group_tasks["group"]["id"].as_str().expect("an id"),
    )
    .await;

    let response = post_finish(
        &db_pool,
        &signed_in_person,
        event_id(&running_item),
        json!({
            "endsAt": jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%S.%3fZ").to_string(),
            "markDone": true,
        }),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let card_detail = read_card(&db_pool, &signed_in_person, &release_board.card_id).await;
    assert_eq!(card_detail["card"]["doneLinkedTaskCount"], 1);
    assert_eq!(
        card_detail["linkedTasks"].as_array().expect("tasks").len(),
        2
    );
}

#[sqlx::test]
async fn unchecks_still_work_while_hidden(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Draft"],
    )
    .await;
    uncheck_every_midnight(&db_pool, &signed_in_person, &group_tasks).await;
    let draft_task_id = task_id_named(&group_tasks, "Draft");
    set_task_done(&db_pool, &signed_in_person, &draft_task_id, true).await;
    let task_group_id = group_tasks["group"]["id"].as_str().expect("an id");

    let after_tick = hide_group(&db_pool, &signed_in_person, task_group_id).await;
    tick_before_the_last_uncheck(&db_pool, &draft_task_id).await;
    let after_uncheck = list_groups(&db_pool, &signed_in_person).await;

    assert_eq!(after_tick["openTaskCount"], 0);
    assert_eq!(after_uncheck[0]["openTaskCount"], 1);
    assert_eq!(after_uncheck[0]["hidden"], true);
}
