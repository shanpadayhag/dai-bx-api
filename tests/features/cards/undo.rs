use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::activity::feed::{entry_kinds, list_entries};
use crate::board_lists::create::list_id;
use crate::calendar_events::create::event_id;
use crate::card_schedules::reads::read_board;
use crate::cards::automations::{done_flag, read_group, running_count, set_automations};
use crate::cards::create::{add_card, card, card_titles_by_list};
use crate::cards::history::{drag_card, move_shapes, read_history, shape};
use crate::cards::triggers::{ReleaseBoard, import_linked_tasks, release_board};
use crate::support::{
    SignedInPerson, build_test_app, delete_with_cookies, post_json_with_cookies, response_json,
    sign_in_new_person,
};
use crate::task_groups::unchecks::{tick_before_the_last_uncheck, uncheck_every_midnight};
use crate::tasks::completion::set_task_done;
use crate::tasks::create::{add_task, task_id_named};
use crate::tracking::closing::find_calendar_event;
use crate::tracking::running::list_running;
use crate::tracking::start::{start_card, start_task};

async fn post_undo(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    move_id: &str,
) -> axum::response::Response {
    post_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/cards/{card_id}/moves/{move_id}/undo"),
        json!({}),
        &signed_in_person.session_cookies,
    )
    .await
}

async fn undo(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    moved_board: &Value,
) -> Value {
    let response = post_undo(db_pool, signed_in_person, card_id, move_id(moved_board)).await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

fn move_id(moved_board: &Value) -> &str {
    moved_board["moveEffects"]["moveId"]
        .as_str()
        .expect("the move should have done something")
}

async fn assert_refused(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    move_id: &str,
    message: &str,
) {
    let response = post_undo(db_pool, signed_in_person, card_id, move_id).await;
    assert_eq!(response.status(), StatusCode::CONFLICT, "{message}");
    assert_eq!(response_json(response).await, json!({ "error": message }));
}

struct UndoScene {
    signed_in_person: SignedInPerson,
    release_board: ReleaseBoard,
    group_tasks: Value,
    ship_event: Value,
    moved_board: Value,
}

impl UndoScene {
    fn task_id(&self, task_name: &str) -> String {
        task_id_named(&self.group_tasks, task_name)
    }

    async fn undo(&self, db_pool: &PgPool) -> Value {
        undo(
            db_pool,
            &self.signed_in_person,
            &self.release_board.card_id,
            &self.moved_board,
        )
        .await
    }
}

async fn move_running_card_into_done(db_pool: &PgPool) -> UndoScene {
    let signed_in_person = sign_in_new_person(db_pool).await;
    let release_board = release_board(db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let to_do_list_id = list_id(&release_board.board, "To Do");
    add_card(db_pool, &signed_in_person, to_do_list_id, "After").await;
    let imported_tasks =
        import_linked_tasks(db_pool, &signed_in_person, card_id, &["Ship", "Test"]).await;
    let ship_task_id = task_id_named(&imported_tasks, "Ship");
    let group_tasks = add_task(
        db_pool,
        &signed_in_person,
        imported_tasks["group"]["id"].as_str().expect("an id"),
        "Write the notes",
        Some(&ship_task_id),
    )
    .await;
    set_task_done(
        db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Test"),
        true,
    )
    .await;
    let ship_event = start_task(db_pool, &signed_in_person, &ship_task_id).await;
    set_automations(
        db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;
    let moved_board = drag_card(
        db_pool,
        &signed_in_person,
        card_id,
        &release_board.done_list_id,
        0,
    )
    .await;
    UndoScene {
        signed_in_person,
        release_board,
        group_tasks,
        ship_event,
        moved_board,
    }
}

#[sqlx::test]
async fn puts_the_card_its_clock_and_only_its_own_ticks_back(db_pool: PgPool) {
    let undo_scene = move_running_card_into_done(&db_pool).await;
    let signed_in_person = &undo_scene.signed_in_person;
    assert_eq!(running_count(&db_pool, signed_in_person).await, 0);

    let undone_board = undo_scene.undo(&db_pool).await;

    assert_eq!(
        card_titles_by_list(&undone_board, "To Do"),
        ["Release", "After"]
    );
    assert_eq!(card(&undone_board, "Release")["position"], 0);
    assert!(card_titles_by_list(&undone_board, "Done").is_empty());
    let running_items = list_running(&db_pool, signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(
        event_id(&running_items[0]),
        event_id(&undo_scene.ship_event)
    );
    assert_eq!(
        running_items[0]["startsAt"],
        undo_scene.ship_event["startsAt"]
    );
    let reopened_group = read_group(&db_pool, signed_in_person, &undo_scene.group_tasks).await;
    assert!(!done_flag(&reopened_group, "Ship"));
    assert!(!done_flag(&reopened_group, "Write the notes"));
    assert!(done_flag(&reopened_group, "Test"));
    let card_history = read_history(
        &db_pool,
        signed_in_person,
        &undo_scene.release_board.card_id,
    )
    .await;
    assert_eq!(
        move_shapes(&card_history),
        [
            shape("Done", "To Do", "undone"),
            shape("To Do", "Done", "byHand")
        ]
    );
    assert_eq!(card_history["moves"][0]["moveEffects"], Value::Null);
    assert_eq!(
        card_history["moves"][1]["moveEffects"],
        undo_scene.moved_board["moveEffects"]
    );
    let activity_entries = list_entries(&db_pool, signed_in_person).await;
    assert_eq!(
        entry_kinds(&activity_entries)[..2],
        ["card_moved", "task_reopened"]
    );
    assert_eq!(activity_entries[0]["details"]["reason"], "undone");
}

#[sqlx::test]
async fn removes_the_clock_it_started_and_lets_the_stopped_one_run_on(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    set_automations(
        &db_pool,
        &signed_in_person,
        list_id(&release_board.board, "To Do"),
        json!({ "stopsClockOnLeave": true }),
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock" }),
    )
    .await;
    let first_event = start_card(&db_pool, &signed_in_person, card_id).await;
    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        card_id,
        &release_board.doing_list_id,
        1,
    )
    .await;

    let undone_board = undo(&db_pool, &signed_in_person, card_id, &moved_board).await;

    assert_eq!(card_titles_by_list(&undone_board, "To Do"), ["Release"]);
    assert_eq!(card_titles_by_list(&undone_board, "Doing"), ["Other"]);
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(event_id(&running_items[0]), event_id(&first_event));
    let event_count: i64 = sqlx::query_scalar("SELECT count(*) FROM calendar_events")
        .fetch_one(&db_pool)
        .await
        .expect("the count should run");
    assert_eq!(event_count, 1);
}

#[sqlx::test]
async fn leaves_what_changed_since_and_puts_the_rest_back(db_pool: PgPool) {
    let restarted_scene = move_running_card_into_done(&db_pool).await;
    let signed_in_person = &restarted_scene.signed_in_person;
    set_task_done(
        &db_pool,
        signed_in_person,
        &restarted_scene.task_id("Ship"),
        false,
    )
    .await;
    let second_event =
        start_task(&db_pool, signed_in_person, &restarted_scene.task_id("Ship")).await;

    restarted_scene.undo(&db_pool).await;

    let running_items = list_running(&db_pool, signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(event_id(&running_items[0]), event_id(&second_event));
    assert!(
        find_calendar_event(
            &db_pool,
            signed_in_person,
            event_id(&restarted_scene.ship_event)
        )
        .await["endsAt"]
            .is_string()
    );
    let group_tasks = read_group(&db_pool, signed_in_person, &restarted_scene.group_tasks).await;
    assert!(!done_flag(&group_tasks, "Ship"));
    assert!(!done_flag(&group_tasks, "Write the notes"));

    let retimed_scene = move_running_card_into_done(&db_pool).await;
    sqlx::query(
        "UPDATE calendar_events
         SET ends_at = starts_at + interval '1 minute', finished_at = starts_at + interval '1 minute'
         WHERE id = $1::text::uuid",
    )
    .bind(event_id(&retimed_scene.ship_event))
    .execute(&db_pool)
    .await
    .expect("changing the event should run");

    retimed_scene.undo(&db_pool).await;

    assert_eq!(
        running_count(&db_pool, &retimed_scene.signed_in_person).await,
        0
    );
    assert!(!done_flag(
        &read_group(
            &db_pool,
            &retimed_scene.signed_in_person,
            &retimed_scene.group_tasks
        )
        .await,
        "Ship"
    ));

    let deleted_scene = move_running_card_into_done(&db_pool).await;
    for deleted_path in [
        format!("/tasks/{}", deleted_scene.task_id("Ship")),
        format!("/calendar/events/{}", event_id(&deleted_scene.ship_event)),
    ] {
        let response = delete_with_cookies(
            build_test_app(db_pool.clone()),
            &deleted_path,
            &deleted_scene.signed_in_person.session_cookies,
        )
        .await;
        assert!(response.status().is_success(), "{deleted_path}");
    }

    let undone_board = deleted_scene.undo(&db_pool).await;

    assert_eq!(
        card_titles_by_list(&undone_board, "To Do"),
        ["Release", "After"]
    );
    assert_eq!(
        running_count(&db_pool, &deleted_scene.signed_in_person).await,
        0
    );
}

#[sqlx::test]
async fn puts_the_card_last_when_its_old_place_is_gone(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let to_do_list_id = list_id(&release_board.board, "To Do");
    for card_title in ["Second", "Third"] {
        add_card(&db_pool, &signed_in_person, to_do_list_id, card_title).await;
    }
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock" }),
    )
    .await;
    let full_board = read_board(&db_pool, &signed_in_person, &release_board.board).await;
    let third_card_id = card(&full_board, "Third")["id"].as_str().expect("an id");
    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        third_card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;
    drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.done_list_id,
        0,
    )
    .await;

    let undone_board = undo(&db_pool, &signed_in_person, third_card_id, &moved_board).await;

    assert_eq!(
        card_titles_by_list(&undone_board, "To Do"),
        ["Second", "Third"]
    );
    assert_eq!(card(&undone_board, "Third")["position"], 1);
}

#[sqlx::test]
async fn refuses_a_second_undo_or_one_after_another_move(db_pool: PgPool) {
    let moved_again_scene = move_running_card_into_done(&db_pool).await;
    let card_id = moved_again_scene.release_board.card_id.as_str();
    drag_card(
        &db_pool,
        &moved_again_scene.signed_in_person,
        card_id,
        &moved_again_scene.release_board.doing_list_id,
        0,
    )
    .await;
    assert_refused(
        &db_pool,
        &moved_again_scene.signed_in_person,
        card_id,
        move_id(&moved_again_scene.moved_board),
        "This card has moved again.",
    )
    .await;
    assert_eq!(
        running_count(&db_pool, &moved_again_scene.signed_in_person).await,
        0
    );

    let undone_scene = move_running_card_into_done(&db_pool).await;
    undone_scene.undo(&db_pool).await;
    assert_refused(
        &db_pool,
        &undone_scene.signed_in_person,
        &undone_scene.release_board.card_id,
        move_id(&undone_scene.moved_board),
        "This card has moved again.",
    )
    .await;
}

#[sqlx::test]
async fn refuses_after_two_minutes_or_without_the_old_column(db_pool: PgPool) {
    let late_scene = move_running_card_into_done(&db_pool).await;
    sqlx::query(
        "UPDATE card_moves SET moved_at = moved_at - interval '121 seconds'
         WHERE id = $1::text::uuid",
    )
    .bind(move_id(&late_scene.moved_board))
    .execute(&db_pool)
    .await
    .expect("ageing the move should run");
    assert_refused(
        &db_pool,
        &late_scene.signed_in_person,
        &late_scene.release_board.card_id,
        move_id(&late_scene.moved_board),
        "It’s too late to undo this move.",
    )
    .await;

    let columnless_scene = move_running_card_into_done(&db_pool).await;
    let delete_response = delete_with_cookies(
        build_test_app(db_pool.clone()),
        &format!(
            "/lists/{}",
            list_id(&columnless_scene.release_board.board, "To Do")
        ),
        &columnless_scene.signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(delete_response.status(), StatusCode::OK);
    assert_refused(
        &db_pool,
        &columnless_scene.signed_in_person,
        &columnless_scene.release_board.card_id,
        move_id(&columnless_scene.moved_board),
        "The column it came from was deleted.",
    )
    .await;
    assert!(done_flag(
        &read_group(
            &db_pool,
            &columnless_scene.signed_in_person,
            &columnless_scene.group_tasks
        )
        .await,
        "Ship"
    ));
}

#[sqlx::test]
async fn refuses_a_move_that_did_nothing(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;
    let card_history = read_history(&db_pool, &signed_in_person, &release_board.card_id).await;

    assert_refused(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        card_history["moves"][0]["id"].as_str().expect("a move id"),
        "This move has nothing to undo.",
    )
    .await;
}

#[sqlx::test]
async fn answers_not_found_for_a_foreign_or_unknown_card_or_move(db_pool: PgPool) {
    let undo_scene = move_running_card_into_done(&db_pool).await;
    let other_person = sign_in_new_person(&db_pool).await;
    let card_id = undo_scene.release_board.card_id.as_str();
    let move_id = move_id(&undo_scene.moved_board);
    let other_card_id = card(&undo_scene.release_board.board, "Other")["id"]
        .as_str()
        .expect("an id");
    let unknown_id = Uuid::now_v7().to_string();

    for (person, requested_card_id, requested_move_id) in [
        (&other_person, card_id, move_id),
        (&undo_scene.signed_in_person, other_card_id, move_id),
        (&undo_scene.signed_in_person, card_id, unknown_id.as_str()),
        (&undo_scene.signed_in_person, unknown_id.as_str(), move_id),
        (&undo_scene.signed_in_person, card_id, "not-a-uuid"),
        (&undo_scene.signed_in_person, "not-a-uuid", move_id),
    ] {
        let response = post_undo(&db_pool, person, requested_card_id, requested_move_id).await;
        assert_eq!(
            response.status(),
            StatusCode::NOT_FOUND,
            "{requested_card_id} {requested_move_id}"
        );
    }
}

#[sqlx::test]
async fn opens_a_repeating_task_again_and_starts_nothing_in_the_old_column(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let group_tasks = import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
    let ship_task_id = task_id_named(&group_tasks, "Ship");
    uncheck_every_midnight(&db_pool, &signed_in_person, &group_tasks).await;
    set_task_done(&db_pool, &signed_in_person, &ship_task_id, true).await;
    tick_before_the_last_uncheck(&db_pool, &ship_task_id).await;
    for (list_id, on_enter) in [
        (list_id(&release_board.board, "To Do"), "startClock"),
        (release_board.done_list_id.as_str(), "completeTasks"),
    ] {
        set_automations(
            &db_pool,
            &signed_in_person,
            list_id,
            json!({ "onEnter": on_enter }),
        )
        .await;
    }
    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        card_id,
        &release_board.done_list_id,
        0,
    )
    .await;
    assert!(done_flag(
        &read_group(&db_pool, &signed_in_person, &group_tasks).await,
        "Ship"
    ));

    undo(&db_pool, &signed_in_person, card_id, &moved_board).await;

    assert!(!done_flag(
        &read_group(&db_pool, &signed_in_person, &group_tasks).await,
        "Ship"
    ));
    assert_eq!(running_count(&db_pool, &signed_in_person).await, 0);
}
