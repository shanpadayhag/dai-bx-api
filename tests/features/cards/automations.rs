use axum::http::StatusCode;
use daibx_api::core::utc_instant::UtcInstant;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::activity::feed::{entry_kinds, list_entries};
use crate::calendar_events::create::event_id;
use crate::card_schedules::create::{create_schedule, read_card, schedule_id, weekly_review};
use crate::card_schedules::runs::run_now;
use crate::cards::archive::{archive_card, restore_card};
use crate::cards::create::add_card;
use crate::cards::history::{drag_card, move_shapes, read_history, shape};
use crate::cards::triggers::{ReleaseBoard, import_linked_tasks, release_board, save_triggers};
use crate::support::{
    SignedInPerson, build_test_app, get_with_cookies, patch_json_with_cookies,
    post_json_with_cookies, response_json, sign_in_new_person,
};
use crate::task_groups::hiding::hide_group;
use crate::task_groups::unchecks::{tick_before_the_last_uncheck, uncheck_every_midnight};
use crate::tasks::completion::set_task_done;
use crate::tasks::create::{add_task, find_task_named, task_id_named};
use crate::tracking::closing::find_calendar_event;
use crate::tracking::finish::post_finish;
use crate::tracking::running::list_running;
use crate::tracking::start::{start_card, start_task};

pub async fn set_automations(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    list_id: &str,
    automation_changes: Value,
) {
    let response = patch_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/lists/{list_id}"),
        automation_changes,
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

pub fn effect_counts(moved_board: &Value) -> Value {
    let move_effects = &moved_board["moveEffects"];
    if move_effects.is_null() {
        return Value::Null;
    }
    assert!(move_effects["moveId"].is_string());
    json!([
        move_effects["startedClock"],
        move_effects["stoppedClockCount"],
        move_effects["completedTaskCount"]
    ])
}

pub async fn running_count(db_pool: &PgPool, signed_in_person: &SignedInPerson) -> usize {
    list_running(db_pool, signed_in_person)
        .await
        .as_array()
        .expect("a list of running items")
        .len()
}

pub async fn read_group(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    group_tasks: &Value,
) -> Value {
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

pub fn done_flag(group_tasks: &Value, task_name: &str) -> bool {
    find_task_named(group_tasks, task_name)["isDone"]
        .as_bool()
        .expect("isDone should be a boolean")
}

fn to_do_list_id(release_board: &ReleaseBoard) -> &str {
    crate::board_lists::create::list_id(&release_board.board, "To Do")
}

#[sqlx::test]
async fn entering_a_start_column_starts_the_card_s_clock_once(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock" }),
    )
    .await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;

    assert_eq!(effect_counts(&moved_board), json!([true, 0, 0]));
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(running_items[0]["title"], "Release");
    assert_eq!(
        entry_kinds(&list_entries(&db_pool, &signed_in_person).await),
        ["card_moved", "started"]
    );

    let reordered_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        1,
    )
    .await;
    assert_eq!(effect_counts(&reordered_board), Value::Null);

    for list_id in [to_do_list_id(&release_board), &release_board.doing_list_id] {
        let moved_again_board = drag_card(
            &db_pool,
            &signed_in_person,
            &release_board.card_id,
            list_id,
            0,
        )
        .await;
        assert_eq!(effect_counts(&moved_again_board), Value::Null);
    }
    assert_eq!(running_count(&db_pool, &signed_in_person).await, 1);
}

#[sqlx::test]
async fn entering_a_start_column_does_nothing_while_a_linked_task_runs(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Ship"],
    )
    .await;
    start_task(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Ship"),
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock" }),
    )
    .await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;

    assert_eq!(effect_counts(&moved_board), Value::Null);
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(running_items[0]["title"], "Ship");
}

#[sqlx::test]
async fn leaving_a_stop_column_ends_the_card_s_and_its_tasks_clocks_only(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Ship"],
    )
    .await;
    let ship_event = start_task(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Ship"),
    )
    .await;
    start_task(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Inbox zero"),
    )
    .await;
    let card_event = start_card(&db_pool, &signed_in_person, &release_board.card_id).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        to_do_list_id(&release_board),
        json!({ "stopsClockOnLeave": true }),
    )
    .await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;

    assert_eq!(effect_counts(&moved_board), json!([false, 2, 0]));
    for stopped_event in [&ship_event, &card_event] {
        let calendar_event =
            find_calendar_event(&db_pool, &signed_in_person, event_id(stopped_event)).await;
        assert!(calendar_event["endsAt"].is_string());
        assert_eq!(calendar_event["startsAt"], stopped_event["startsAt"]);
    }
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(running_items[0]["title"], "Inbox zero");
    assert!(!done_flag(
        &read_group(&db_pool, &signed_in_person, &group_tasks).await,
        "Ship"
    ));
    let activity_entries = list_entries(&db_pool, &signed_in_person).await;
    assert_eq!(
        entry_kinds(&activity_entries),
        [
            "card_moved",
            "finished",
            "finished",
            "started",
            "started",
            "started"
        ]
    );
}

#[sqlx::test]
async fn entering_a_done_column_ticks_every_open_linked_task_and_stops_the_clocks(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let visible_group =
        import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship", "Test"]).await;
    let visible_group_id = visible_group["group"]["id"].as_str().expect("an id");
    let ship_task_id = task_id_named(&visible_group, "Ship");
    add_task(
        &db_pool,
        &signed_in_person,
        visible_group_id,
        "Write the notes",
        Some(&ship_task_id),
    )
    .await;
    set_task_done(
        &db_pool,
        &signed_in_person,
        &task_id_named(&visible_group, "Test"),
        true,
    )
    .await;
    let hidden_group =
        import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Announce"]).await;
    hide_group(
        &db_pool,
        &signed_in_person,
        hidden_group["group"]["id"].as_str().expect("an id"),
    )
    .await;
    let repeating_group =
        import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Back up"]).await;
    uncheck_every_midnight(&db_pool, &signed_in_person, &repeating_group).await;
    let back_up_task_id = task_id_named(&repeating_group, "Back up");
    set_task_done(&db_pool, &signed_in_person, &back_up_task_id, true).await;
    tick_before_the_last_uncheck(&db_pool, &back_up_task_id).await;
    start_task(&db_pool, &signed_in_person, &ship_task_id).await;
    start_card(&db_pool, &signed_in_person, card_id).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        card_id,
        &release_board.done_list_id,
        0,
    )
    .await;

    assert_eq!(effect_counts(&moved_board), json!([false, 2, 4]));
    assert_eq!(running_count(&db_pool, &signed_in_person).await, 0);
    let ticked_visible_group = read_group(&db_pool, &signed_in_person, &visible_group).await;
    for task_name in ["Ship", "Test", "Write the notes"] {
        assert!(done_flag(&ticked_visible_group, task_name), "{task_name}");
    }
    assert!(!done_flag(&ticked_visible_group, "Inbox zero"));
    assert!(done_flag(
        &read_group(&db_pool, &signed_in_person, &hidden_group).await,
        "Announce"
    ));
    assert!(done_flag(
        &read_group(&db_pool, &signed_in_person, &repeating_group).await,
        "Back up"
    ));
    let activity_entries = list_entries(&db_pool, &signed_in_person).await;
    assert_eq!(
        entry_kinds(&activity_entries)[..6],
        [
            "card_moved",
            "task_completed",
            "task_completed",
            "task_completed",
            "finished",
            "finished"
        ]
    );
}

#[sqlx::test]
async fn a_done_column_with_nothing_open_or_running_does_nothing(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.done_list_id,
        0,
    )
    .await;

    assert_eq!(moved_board["moveEffects"], Value::Null);
}

#[sqlx::test]
async fn leaving_comes_before_entering(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        to_do_list_id(&release_board),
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
    let first_event = start_card(&db_pool, &signed_in_person, &release_board.card_id).await;

    let moved_board = drag_card(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &release_board.doing_list_id,
        0,
    )
    .await;

    assert_eq!(effect_counts(&moved_board), json!([true, 1, 0]));
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_ne!(event_id(&running_items[0]), event_id(&first_event));
}

#[sqlx::test]
async fn in_progress_then_done_leaves_one_event_and_a_ticked_task(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let group_tasks = import_linked_tasks(
        &db_pool,
        &signed_in_person,
        &release_board.card_id,
        &["Ship"],
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock", "stopsClockOnLeave": true }),
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;

    let mut all_effects = Vec::new();
    for list_id in [&release_board.doing_list_id, &release_board.done_list_id] {
        let moved_board = drag_card(
            &db_pool,
            &signed_in_person,
            &release_board.card_id,
            list_id,
            0,
        )
        .await;
        all_effects.push(effect_counts(&moved_board));
    }

    assert_eq!(all_effects, [json!([true, 0, 0]), json!([false, 1, 1])]);
    assert_eq!(tracked_event_count(&db_pool).await, 1);
    assert_eq!(running_count(&db_pool, &signed_in_person).await, 0);
    assert!(done_flag(
        &read_group(&db_pool, &signed_in_person, &group_tasks).await,
        "Ship"
    ));
}

async fn tracked_event_count(db_pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM calendar_events WHERE kind = 'tracked'")
        .fetch_one(db_pool)
        .await
        .expect("the count should run")
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OtherMove {
    LastTaskFinished,
    ScheduleRan,
    WorkStarted,
    ArchivedByHand,
}

struct OtherMoveOutcome {
    is_clock_stopped: bool,
    running_count: usize,
    is_open_task_ticked: bool,
}

async fn make_other_move(db_pool: &PgPool, other_move: OtherMove) -> OtherMoveOutcome {
    let signed_in_person = sign_in_new_person(db_pool).await;
    let release_board = release_board(db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    set_automations(
        db_pool,
        &signed_in_person,
        to_do_list_id(&release_board),
        json!({ "stopsClockOnLeave": true }),
    )
    .await;
    let group_tasks = import_linked_tasks(db_pool, &signed_in_person, card_id, &["Ship"]).await;
    let ship_task_id = task_id_named(&group_tasks, "Ship");
    let started_event = match other_move {
        OtherMove::WorkStarted => {
            save_triggers(
                db_pool,
                &signed_in_person,
                card_id,
                json!({ "startedListId": release_board.doing_list_id, "finishedListId": null }),
            )
            .await;
            start_task(db_pool, &signed_in_person, &ship_task_id).await
        }
        _ => start_card(db_pool, &signed_in_person, card_id).await,
    };
    match other_move {
        OtherMove::WorkStarted => {}
        OtherMove::LastTaskFinished => {
            save_triggers(
                db_pool,
                &signed_in_person,
                card_id,
                json!({ "startedListId": null, "finishedListId": release_board.doing_list_id }),
            )
            .await;
            set_task_done(db_pool, &signed_in_person, &ship_task_id, true).await;
        }
        OtherMove::ScheduleRan => {
            let card_schedule = create_schedule(
                db_pool,
                &signed_in_person,
                card_id,
                weekly_review(&release_board.doing_list_id),
            )
            .await;
            run_now(db_pool, &signed_in_person, schedule_id(&card_schedule)).await;
        }
        OtherMove::ArchivedByHand => archive_card(db_pool, &signed_in_person, card_id).await,
    }
    let calendar_event =
        find_calendar_event(db_pool, &signed_in_person, event_id(&started_event)).await;
    OtherMoveOutcome {
        is_clock_stopped: calendar_event["endsAt"].is_string(),
        running_count: running_count(db_pool, &signed_in_person).await,
        is_open_task_ticked: done_flag(
            &read_group(db_pool, &signed_in_person, &group_tasks).await,
            "Ship",
        ),
    }
}

#[sqlx::test]
async fn other_ways_of_leaving_a_stop_column(db_pool: PgPool) {
    for (other_move, stops_the_clock) in [
        (OtherMove::LastTaskFinished, true),
        (OtherMove::ScheduleRan, true),
        (OtherMove::WorkStarted, false),
        (OtherMove::ArchivedByHand, true),
    ] {
        let outcome = make_other_move(&db_pool, other_move).await;

        assert_eq!(outcome.is_clock_stopped, stops_the_clock, "{other_move:?}");
        assert_eq!(
            outcome.running_count,
            usize::from(!stops_the_clock),
            "{other_move:?}"
        );
        assert_eq!(
            outcome.is_open_task_ticked,
            other_move == OtherMove::LastTaskFinished,
            "{other_move:?}"
        );
    }
}

#[sqlx::test]
async fn a_schedule_never_starts_a_clock_or_ticks_a_task(db_pool: PgPool) {
    for (on_enter, is_clock_stopped) in [("startClock", false), ("completeTasks", true)] {
        let signed_in_person = sign_in_new_person(&db_pool).await;
        let release_board = release_board(&db_pool, &signed_in_person).await;
        let card_id = release_board.card_id.as_str();
        let group_tasks =
            import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
        set_automations(
            &db_pool,
            &signed_in_person,
            &release_board.doing_list_id,
            json!({ "onEnter": on_enter }),
        )
        .await;
        let card_schedule = create_schedule(
            &db_pool,
            &signed_in_person,
            card_id,
            weekly_review(&release_board.doing_list_id),
        )
        .await;

        run_now(&db_pool, &signed_in_person, schedule_id(&card_schedule)).await;

        assert_eq!(
            running_count(&db_pool, &signed_in_person).await,
            0,
            "{on_enter}"
        );
        assert!(!done_flag(
            &read_group(&db_pool, &signed_in_person, &group_tasks).await,
            "Ship"
        ));

        drag_card(
            &db_pool,
            &signed_in_person,
            card_id,
            to_do_list_id(&release_board),
            0,
        )
        .await;
        start_task(
            &db_pool,
            &signed_in_person,
            &task_id_named(&group_tasks, "Ship"),
        )
        .await;
        run_now(&db_pool, &signed_in_person, schedule_id(&card_schedule)).await;

        assert_eq!(
            running_count(&db_pool, &signed_in_person).await,
            usize::from(!is_clock_stopped),
            "{on_enter}"
        );
    }
}

#[sqlx::test]
async fn work_started_or_a_card_restored_does_nothing_when_it_enters(db_pool: PgPool) {
    for on_enter in ["startClock", "completeTasks"] {
        let signed_in_person = sign_in_new_person(&db_pool).await;
        let release_board = release_board(&db_pool, &signed_in_person).await;
        let card_id = release_board.card_id.as_str();
        let group_tasks =
            import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
        save_triggers(
            &db_pool,
            &signed_in_person,
            card_id,
            json!({ "startedListId": release_board.doing_list_id, "finishedListId": null }),
        )
        .await;
        set_automations(
            &db_pool,
            &signed_in_person,
            &release_board.doing_list_id,
            json!({ "onEnter": on_enter }),
        )
        .await;

        let ship_event = start_task(
            &db_pool,
            &signed_in_person,
            &task_id_named(&group_tasks, "Ship"),
        )
        .await;

        assert_eq!(running_count(&db_pool, &signed_in_person).await, 1);
        assert!(!done_flag(
            &read_group(&db_pool, &signed_in_person, &group_tasks).await,
            "Ship"
        ));

        let response = post_finish(
            &db_pool,
            &signed_in_person,
            event_id(&ship_event),
            json!({ "endsAt": UtcInstant::now().to_iso_text(), "markDone": false }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        archive_card(&db_pool, &signed_in_person, card_id).await;
        restore_card(&db_pool, &signed_in_person, card_id).await;

        assert_eq!(running_count(&db_pool, &signed_in_person).await, 0);
        assert!(!done_flag(
            &read_group(&db_pool, &signed_in_person, &group_tasks).await,
            "Ship"
        ));
    }
}

#[sqlx::test]
async fn triggers_and_automations_together_move_once_and_leave_one_event(db_pool: PgPool) {
    for starts_by_moving in [true, false] {
        for finishes_by_moving in [true, false] {
            let signed_in_person = sign_in_new_person(&db_pool).await;
            let release_board = release_board(&db_pool, &signed_in_person).await;
            let card_id = release_board.card_id.as_str();
            let group_tasks =
                import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
            let ship_task_id = task_id_named(&group_tasks, "Ship");
            save_triggers(
                &db_pool,
                &signed_in_person,
                card_id,
                json!({
                    "startedListId": release_board.doing_list_id,
                    "finishedListId": release_board.done_list_id
                }),
            )
            .await;
            set_automations(
                &db_pool,
                &signed_in_person,
                &release_board.doing_list_id,
                json!({ "onEnter": "startClock", "stopsClockOnLeave": true }),
            )
            .await;
            set_automations(
                &db_pool,
                &signed_in_person,
                &release_board.done_list_id,
                json!({ "onEnter": "completeTasks" }),
            )
            .await;
            let event_count_before = tracked_event_count(&db_pool).await;

            if starts_by_moving {
                drag_card(
                    &db_pool,
                    &signed_in_person,
                    card_id,
                    &release_board.doing_list_id,
                    0,
                )
                .await;
            } else {
                start_task(&db_pool, &signed_in_person, &ship_task_id).await;
            }
            assert_eq!(running_count(&db_pool, &signed_in_person).await, 1);
            if finishes_by_moving {
                drag_card(
                    &db_pool,
                    &signed_in_person,
                    card_id,
                    &release_board.done_list_id,
                    0,
                )
                .await;
            } else {
                set_task_done(&db_pool, &signed_in_person, &ship_task_id, true).await;
            }

            let combination = format!("moving {starts_by_moving} then {finishes_by_moving}");
            assert_eq!(
                running_count(&db_pool, &signed_in_person).await,
                0,
                "{combination}"
            );
            assert_eq!(
                tracked_event_count(&db_pool).await - event_count_before,
                1,
                "{combination}"
            );
            assert!(
                done_flag(
                    &read_group(&db_pool, &signed_in_person, &group_tasks).await,
                    "Ship"
                ),
                "{combination}"
            );
            let card_history = read_history(&db_pool, &signed_in_person, card_id).await;
            assert_eq!(move_shapes(&card_history).len(), 2, "{combination}");
            if starts_by_moving && finishes_by_moving {
                assert_eq!(
                    move_shapes(&card_history),
                    [
                        shape("Doing", "Done", "byHand"),
                        shape("To Do", "Doing", "byHand")
                    ]
                );
            }
        }
    }
}

#[sqlx::test]
async fn a_task_unticked_later_leaves_the_card_in_done(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let group_tasks = import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;
    drag_card(
        &db_pool,
        &signed_in_person,
        card_id,
        &release_board.done_list_id,
        0,
    )
    .await;

    set_task_done(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Ship"),
        false,
    )
    .await;

    let card_detail = read_card(&db_pool, &signed_in_person, card_id).await;
    assert_eq!(
        card_detail["card"]["listId"],
        json!(release_board.done_list_id)
    );
}

#[sqlx::test]
async fn a_move_into_done_and_a_tick_at_once_both_succeed(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let group_tasks =
        import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship", "Test"]).await;
    let ship_task_id = task_id_named(&group_tasks, "Ship");
    let test_task_id = task_id_named(&group_tasks, "Test");
    save_triggers(
        &db_pool,
        &signed_in_person,
        card_id,
        json!({ "startedListId": null, "finishedListId": release_board.doing_list_id }),
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.done_list_id,
        json!({ "onEnter": "completeTasks" }),
    )
    .await;

    for _ in 0..20 {
        drag_card(
            &db_pool,
            &signed_in_person,
            card_id,
            to_do_list_id(&release_board),
            0,
        )
        .await;
        for task_id in [&ship_task_id, &test_task_id] {
            set_task_done(&db_pool, &signed_in_person, task_id, false).await;
        }

        let move_path = format!("/cards/{card_id}/move");
        let complete_path = format!("/tasks/{ship_task_id}/complete");
        let (move_response, tick_response) = tokio::join!(
            post_json_with_cookies(
                build_test_app(db_pool.clone()),
                &move_path,
                json!({ "listId": release_board.done_list_id, "position": 0 }),
                &signed_in_person.session_cookies,
            ),
            post_json_with_cookies(
                build_test_app(db_pool.clone()),
                &complete_path,
                json!({}),
                &signed_in_person.session_cookies,
            ),
        );

        assert_eq!(move_response.status(), StatusCode::OK);
        assert_eq!(tick_response.status(), StatusCode::OK);
        let ticked_group = read_group(&db_pool, &signed_in_person, &group_tasks).await;
        assert!(done_flag(&ticked_group, "Ship") && done_flag(&ticked_group, "Test"));
    }
}

#[sqlx::test]
async fn finishing_the_last_task_or_creating_a_card_starts_no_clock(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let release_board = release_board(&db_pool, &signed_in_person).await;
    let card_id = release_board.card_id.as_str();
    let group_tasks = import_linked_tasks(&db_pool, &signed_in_person, card_id, &["Ship"]).await;
    save_triggers(
        &db_pool,
        &signed_in_person,
        card_id,
        json!({ "startedListId": null, "finishedListId": release_board.doing_list_id }),
    )
    .await;
    set_automations(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        json!({ "onEnter": "startClock" }),
    )
    .await;

    set_task_done(
        &db_pool,
        &signed_in_person,
        &task_id_named(&group_tasks, "Ship"),
        true,
    )
    .await;
    add_card(
        &db_pool,
        &signed_in_person,
        &release_board.doing_list_id,
        "New",
    )
    .await;

    assert_eq!(running_count(&db_pool, &signed_in_person).await, 0);
    assert_eq!(
        move_shapes(&read_history(&db_pool, &signed_in_person, card_id).await).len(),
        1
    );
}
