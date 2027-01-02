use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use sqlx::PgPool;

use crate::board_lists::create::list_id;
use crate::boards::create::board_id;
use crate::card_schedules::create::read_card;
use crate::card_schedules::reads::read_board;
use crate::cards::archive::{archive_card, restore_card};
use crate::cards::cases::{put_group_on_board, put_task_on_board};
use crate::cards::create::{board_with_cards, card, card_id, card_titles_by_list};
use crate::cards::history::{move_shapes, read_history};
use crate::cards::triggers::{import_linked_tasks, release_board, save_triggers};
use crate::support::{
    SignedInPerson, build_test_app, get_with_cookies, patch_json_with_cookies, response_json, send,
    sign_in_new_person,
};
use crate::task_groups::create::create_group;
use crate::tasks::completion::set_task_done;
use crate::tasks::create::{add_task, find_task_named, task_id_named};
use crate::tasks::import::list_group_names;
use crate::tracking::start::add_top_level_task;

fn every_day() -> serde_json::Value {
    json!({ "frequency": "daily", "interval": 1, "ends": { "never": true } })
}

pub async fn uncheck_every_midnight(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    group_tasks: &serde_json::Value,
) {
    let group = &group_tasks["group"];
    let response = patch_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/task-groups/{}", group["id"].as_str().expect("an id")),
        json!({
            "name": group["name"],
            "unchecks": { "repeat": every_day(), "time": "00:00" }
        }),
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

pub async fn tick_before_the_last_uncheck(db_pool: &PgPool, task_id: &str) {
    sqlx::query(
        "UPDATE tasks SET completed_at = now() - interval '2 days' WHERE id = $1::text::uuid",
    )
    .bind(task_id)
    .execute(db_pool)
    .await
    .expect("moving the tick back should run");
}

async fn read_group_tasks(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    group_tasks: &serde_json::Value,
) -> serde_json::Value {
    let response = get_with_cookies(
        build_test_app(db_pool.clone()),
        &format!(
            "/task-groups/{}/tasks",
            group_tasks["group"]["id"].as_str().expect("an id")
        ),
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

async fn open_count_of_group(db_pool: &PgPool, signed_in_person: &SignedInPerson) -> i64 {
    let response = get_with_cookies(
        build_test_app(db_pool.clone()),
        "/task-groups",
        &signed_in_person.session_cookies,
    )
    .await;
    response_json(response).await[0]["openTaskCount"]
        .as_i64()
        .expect("an open count")
}

struct DoneReadings {
    task_is_done: bool,
    group_open_count: i64,
    card_linked_task_is_done: bool,
    card_done_count: i64,
    board_done_count: i64,
}

async fn read_done_everywhere(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    group_tasks: &serde_json::Value,
    board: &serde_json::Value,
    card_id: &str,
) -> DoneReadings {
    let card_detail = read_card(db_pool, signed_in_person, card_id).await;
    let read_board_json = read_board(db_pool, signed_in_person, board).await;
    DoneReadings {
        task_is_done: find_task_named(
            &read_group_tasks(db_pool, signed_in_person, group_tasks).await,
            "Draft",
        )["isDone"]
            .as_bool()
            .expect("isDone"),
        group_open_count: open_count_of_group(db_pool, signed_in_person).await,
        card_linked_task_is_done: card_detail["linkedTasks"][0]["isDone"]
            .as_bool()
            .expect("isDone"),
        card_done_count: card_detail["card"]["doneLinkedTaskCount"]
            .as_i64()
            .expect("a done count"),
        board_done_count: card(&read_board_json, "Release")["doneLinkedTaskCount"]
            .as_i64()
            .expect("a done count"),
    }
}

#[sqlx::test]
async fn a_tick_from_before_the_uncheck_reads_open_on_every_screen(db_pool: PgPool) {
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

    let fresh_readings = read_done_everywhere(
        &db_pool,
        &signed_in_person,
        &group_tasks,
        &release_board.board,
        &release_board.card_id,
    )
    .await;
    tick_before_the_last_uncheck(&db_pool, &draft_task_id).await;
    let stale_readings = read_done_everywhere(
        &db_pool,
        &signed_in_person,
        &group_tasks,
        &release_board.board,
        &release_board.card_id,
    )
    .await;

    assert!(fresh_readings.task_is_done);
    assert_eq!(fresh_readings.group_open_count, 0);
    assert!(fresh_readings.card_linked_task_is_done);
    assert_eq!(fresh_readings.card_done_count, 1);
    assert_eq!(fresh_readings.board_done_count, 1);
    assert!(!stale_readings.task_is_done);
    assert_eq!(stale_readings.group_open_count, 1);
    assert!(!stale_readings.card_linked_task_is_done);
    assert_eq!(stale_readings.card_done_count, 0);
    assert_eq!(stale_readings.board_done_count, 0);
}

#[sqlx::test]
async fn ticking_a_stale_last_linked_task_refreshes_it_and_finishes_the_card(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    save_triggers(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        json!({ "finishedListId": release_board.done_list_id }),
    )
    .await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Draft", "Review"],
    )
    .await;
    uncheck_every_midnight(&db_pool, &signed_in_person, &group_tasks).await;
    let draft_task_id = task_id_named(&group_tasks, "Draft");
    set_task_done(&db_pool, &signed_in_person, &draft_task_id, true).await;
    tick_before_the_last_uncheck(&db_pool, &draft_task_id).await;

    set_task_done(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Review"),
        true,
    )
    .await;
    let titles_while_draft_is_stale = card_titles_by_list(
        &read_board(&db_pool, &signed_in_person, &release_board.board).await,
        "Done",
    );
    let ticked_group = set_task_done(&db_pool, &signed_in_person, &draft_task_id, true).await;

    assert!(titles_while_draft_is_stale.is_empty());
    assert_eq!(find_task_named(&ticked_group, "Draft")["isDone"], true);
    assert_eq!(
        card_titles_by_list(
            &read_board(&db_pool, &signed_in_person, &release_board.board).await,
            "Done"
        ),
        vec!["Release"]
    );
    assert_eq!(
        move_shapes(&read_history(&db_pool, &signed_in_person, &release_board.card_id).await),
        vec![json!({ "from": "To Do", "to": "Done", "reason": "finished", "taskTitle": "Draft" })]
    );
}

#[sqlx::test]
async fn ticking_a_parent_refreshes_its_stale_subtasks(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let daily_group = create_group(
        &db_pool,
        &signed_in_person,
        json!({ "name": "Daily", "unchecks": { "repeat": every_day(), "time": "00:00" } }),
    )
    .await;
    let daily_group_id = daily_group["id"].as_str().expect("an id");
    let parent_tasks = add_task(&db_pool, &signed_in_person, daily_group_id, "Workout", None).await;
    let parent_task_id = task_id_named(&parent_tasks, "Workout");
    let child_tasks = add_task(
        &db_pool,
        &signed_in_person,
        daily_group_id,
        "Stretch",
        Some(&parent_task_id),
    )
    .await;
    let child_task_id = task_id_named(&child_tasks, "Stretch");
    set_task_done(&db_pool, &signed_in_person, &child_task_id, true).await;
    tick_before_the_last_uncheck(&db_pool, &child_task_id).await;

    let ticked_group = set_task_done(&db_pool, &signed_in_person, &parent_task_id, true).await;

    assert_eq!(find_task_named(&ticked_group, "Workout")["isDone"], true);
    assert_eq!(find_task_named(&ticked_group, "Stretch")["isDone"], true);
    assert_eq!(ticked_group["openCount"], 0);
}

async fn read_board_in(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    board: &serde_json::Value,
    time_zone_name: &str,
) -> serde_json::Value {
    let request = Request::get(format!("/boards/{}", board_id(board)))
        .header(header::COOKIE, &signed_in_person.session_cookies)
        .header("x-time-zone", time_zone_name)
        .body(Body::empty())
        .expect("test request should build");
    let response = send(build_test_app(db_pool.clone()), request).await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

#[sqlx::test]
async fn a_repeating_group_s_cards_open_again_in_place_in_every_time_zone(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = board_with_cards(
        &db_pool,
        &signed_in_person,
        &[("Monday", &[]), ("Tuesday", &["Plan"])],
    )
    .await;
    let daily_group = create_group(
        &db_pool,
        &signed_in_person,
        json!({ "name": "Daily", "unchecks": { "repeat": every_day(), "time": "00:00" } }),
    )
    .await;
    let daily_group_id = daily_group["id"].as_str().expect("an id");
    let group_tasks = add_task(&db_pool, &signed_in_person, daily_group_id, "Sweep", None).await;
    let sweep_task_id = task_id_named(&group_tasks, "Sweep");
    put_task_on_board(
        &db_pool,
        &signed_in_person,
        &sweep_task_id,
        list_id(&board, "Monday"),
    )
    .await;
    let board = put_group_on_board(
        &db_pool,
        &signed_in_person,
        daily_group_id,
        list_id(&board, "Tuesday"),
    )
    .await;
    set_task_done(&db_pool, &signed_in_person, &sweep_task_id, true).await;
    let sweep_card_id = card_id(&board, "Sweep").to_owned();

    for time_zone_name in ["Asia/Manila", "America/Los_Angeles"] {
        let board_after_tick =
            read_board_in(&db_pool, &signed_in_person, &board, time_zone_name).await;
        for card_title in ["Sweep", "Daily"] {
            assert_eq!(card(&board_after_tick, card_title)["isDone"], true);
        }
        assert!(board_after_tick["recheckAt"].is_string());
    }
    tick_before_the_last_uncheck(&db_pool, &sweep_task_id).await;
    for time_zone_name in ["Asia/Manila", "America/Los_Angeles"] {
        let board_after_uncheck =
            read_board_in(&db_pool, &signed_in_person, &board, time_zone_name).await;
        for card_title in ["Sweep", "Daily"] {
            assert_eq!(card(&board_after_uncheck, card_title)["isDone"], false);
            assert_eq!(
                card(&board_after_uncheck, card_title)["listId"],
                card(&board, card_title)["listId"]
            );
        }
    }
    assert!(
        move_shapes(&read_history(&db_pool, &signed_in_person, &sweep_card_id).await).is_empty()
    );

    let response = patch_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/task-groups/{daily_group_id}"),
        json!({ "name": "Daily", "unchecks": null }),
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let board_without_rule = read_board(&db_pool, &signed_in_person, &board).await;
    assert_eq!(card(&board_without_rule, "Daily")["isDone"], true);
    assert_eq!(board_without_rule["recheckAt"], serde_json::Value::Null);
}

#[sqlx::test]
async fn a_group_whose_card_is_archived_leaves_the_groups_list_and_up_next(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Ship"],
    )
    .await;
    add_top_level_task(&db_pool, &signed_in_person, "Read").await;

    archive_card(&db_pool, &signed_in_person, &release_board.card_id).await;

    let up_next_response = get_with_cookies(
        build_test_app(db_pool.clone()),
        "/today/up-next",
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(up_next_response.status(), StatusCode::OK);
    let up_next_text = response_json(up_next_response).await.to_string();
    assert!(!up_next_text.contains("Ship"));
    assert!(!up_next_text.contains("Release"));
    assert_eq!(
        list_group_names(&db_pool, &signed_in_person).await,
        vec!["Today"]
    );

    restore_card(&db_pool, &signed_in_person, &release_board.card_id).await;

    assert_eq!(list_group_names(&db_pool, &signed_in_person).await.len(), 2);
}
