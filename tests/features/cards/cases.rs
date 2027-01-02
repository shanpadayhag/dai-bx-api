use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::board_lists::create::list_id;
use crate::boards::create::board_id;
use crate::card_schedules::create::read_card;
use crate::card_schedules::reads::read_board;
use crate::cards::create::{NEW_CARD_NOTES, board_with_cards, card, card_id, card_titles_by_list};
use crate::cards::history::{drag_card, move_shapes, read_history, shape};
use crate::support::{
    SignedInPerson, build_test_app, delete_with_cookies, get_with_cookies, patch_json_with_cookies,
    post_json_with_cookies, put_json_with_cookies, response_json, sign_in_new_person,
};
use crate::task_groups::create::create_group;
use crate::tasks::completion::set_task_done;
use crate::tasks::create::{add_task, create_group_id, find_task_named, task_id_named};
use crate::tasks::import::list_group_names;
use crate::tasks::moving::move_task;
use crate::tracking::running::list_running;
use crate::tracking::start::{add_top_level_task, start_card, start_task};

const MISSING_ID: &str = "01900000-0000-7000-8000-000000000000";

pub async fn read_group_tasks(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    task_group_id: &str,
) -> Value {
    let response = get_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/task-groups/{task_group_id}/tasks"),
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

async fn post_step(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    step_name: &str,
) -> axum::response::Response {
    post_json_with_cookies(
        build_test_app(db_pool.clone()),
        &format!("/cards/{card_id}/steps"),
        json!({ "name": step_name }),
        &signed_in_person.session_cookies,
    )
    .await
}

pub async fn add_step(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    step_name: &str,
) -> Value {
    let response = post_step(db_pool, signed_in_person, card_id, step_name).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    response_json(response).await
}

async fn put(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    request_path: &str,
    request_body: Value,
) -> axum::response::Response {
    put_json_with_cookies(
        build_test_app(db_pool.clone()),
        request_path,
        request_body,
        &signed_in_person.session_cookies,
    )
    .await
}

async fn delete(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    request_path: &str,
) -> axum::response::Response {
    delete_with_cookies(
        build_test_app(db_pool.clone()),
        request_path,
        &signed_in_person.session_cookies,
    )
    .await
}

pub async fn put_card_in_group(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    card_id: &str,
    task_group_id: &str,
) -> Value {
    let response = put(
        db_pool,
        signed_in_person,
        &format!("/cards/{card_id}/group"),
        json!({ "groupId": task_group_id }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

pub async fn put_task_on_board(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    task_id: &str,
    list_id: &str,
) -> Value {
    let response = put(
        db_pool,
        signed_in_person,
        &format!("/tasks/{task_id}/card"),
        json!({ "listId": list_id }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

pub async fn put_group_on_board(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    task_group_id: &str,
    list_id: &str,
) -> Value {
    let response = put(
        db_pool,
        signed_in_person,
        &format!("/task-groups/{task_group_id}/card"),
        json!({ "listId": list_id }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

async fn assert_conflict(response: axum::response::Response, expected_message: &str) {
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        response_json(response).await,
        json!({ "error": expected_message })
    );
}

async fn weekday_board(db_pool: &PgPool, signed_in_person: &SignedInPerson) -> Value {
    board_with_cards(
        db_pool,
        signed_in_person,
        &[("Monday", &["Plan"]), ("Tuesday", &[])],
    )
    .await
}

async fn patch(
    db_pool: &PgPool,
    signed_in_person: &SignedInPerson,
    request_path: &str,
    request_body: Value,
) -> Value {
    let response = patch_json_with_cookies(
        build_test_app(db_pool.clone()),
        request_path,
        request_body,
        &signed_in_person.session_cookies,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    response_json(response).await
}

#[sqlx::test]
async fn a_task_put_on_the_board_shares_its_name_due_date_steps_and_done(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    for step_name in ["Tag", "Announce"] {
        add_task(
            &db_pool,
            &signed_in_person,
            &group_id,
            step_name,
            Some(&task_id),
        )
        .await;
    }
    patch(
        &db_pool,
        &signed_in_person,
        &format!("/tasks/{task_id}"),
        json!({ "due": { "date": "2027-02-01", "time": "23:59" } }),
    )
    .await;

    let board = put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;

    assert_eq!(card_titles_by_list(&board, "Monday"), vec!["Ship", "Plan"]);
    let ship_card = card(&board, "Ship");
    assert_eq!(ship_card["kind"], "task");
    assert_eq!(ship_card["taskId"], task_id.as_str());
    assert_eq!(ship_card["groupId"], group_id.as_str());
    assert_eq!(ship_card["groupName"], "Today");
    assert_eq!(ship_card["dueDate"], "2027-02-01");
    assert_eq!(ship_card["dueTime"], "23:59");
    assert_eq!(ship_card["linkedTaskCount"], 2);
    assert_eq!(ship_card["isDone"], false);
    let ship_card_id = card_id(&board, "Ship").to_owned();
    let card_detail = read_card(&db_pool, &signed_in_person, &ship_card_id).await;
    assert_eq!(card_detail["notes"], NEW_CARD_NOTES);
    assert_eq!(card_detail["linkedTasks"][1]["name"], "Announce");
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    assert_eq!(
        find_task_named(&group_tasks, "Ship")["card"],
        json!({
            "id": ship_card_id,
            "title": "Ship",
            "boardId": board_id(&board),
            "boardName": board["board"]["name"],
            "listId": list_id(&board, "Monday"),
            "listName": "Monday",
            "isArchived": false,
        })
    );

    set_task_done(&db_pool, &signed_in_person, &task_id, true).await;

    let board = read_board(&db_pool, &signed_in_person, &board).await;
    assert_eq!(card(&board, "Ship")["isDone"], true);
    assert_eq!(card(&board, "Ship")["doneLinkedTaskCount"], 2);
    assert_eq!(card(&board, "Plan")["isDone"], false);
}

#[sqlx::test]
async fn renaming_or_dating_the_card_changes_the_task_and_the_other_way_round(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    let board = put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;
    let ship_card_id = card_id(&board, "Ship").to_owned();

    patch(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{ship_card_id}"),
        json!({ "title": "Ship it", "notes": "By hand", "dueDate": "2027-02-01", "dueTime": "18:45" }),
    )
    .await;

    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    let ship_task = find_task_named(&group_tasks, "Ship it");
    assert_eq!(
        ship_task["due"],
        json!({ "date": "2027-02-01", "time": "18:45" })
    );

    patch(
        &db_pool,
        &signed_in_person,
        &format!("/tasks/{task_id}"),
        json!({ "name": "Ship v2", "due": null }),
    )
    .await;

    let card_detail = read_card(&db_pool, &signed_in_person, &ship_card_id).await;
    assert_eq!(card_detail["card"]["title"], "Ship v2");
    assert_eq!(card_detail["card"]["dueDate"], Value::Null);
    assert_eq!(card_detail["notes"], "By hand");
}

#[sqlx::test]
async fn a_group_on_the_board_is_done_when_every_task_is_and_an_empty_one_never_is(
    db_pool: PgPool,
) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    let empty_group = create_group(&db_pool, &signed_in_person, json!({ "name": "Empty" })).await;
    put_group_on_board(
        &db_pool,
        &signed_in_person,
        &group_id,
        list_id(&board, "Tuesday"),
    )
    .await;
    let board = put_group_on_board(
        &db_pool,
        &signed_in_person,
        empty_group["id"].as_str().expect("an id"),
        list_id(&board, "Tuesday"),
    )
    .await;
    assert_eq!(
        card_titles_by_list(&board, "Tuesday"),
        vec!["Empty", "Today"]
    );
    assert_eq!(card(&board, "Today")["kind"], "group");
    assert_eq!(card(&board, "Today")["isDone"], false);

    set_task_done(&db_pool, &signed_in_person, &task_id, true).await;

    let board = read_board(&db_pool, &signed_in_person, &board).await;
    assert_eq!(card(&board, "Today")["isDone"], true);
    assert_eq!(card(&board, "Empty")["isDone"], false);

    let today_card_id = card_id(&board, "Today").to_owned();
    patch(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{today_card_id}"),
        json!({ "title": "Launch", "dueDate": "2027-02-01" }),
    )
    .await;
    let groups = response_json(
        get_with_cookies(
            build_test_app(db_pool.clone()),
            "/task-groups",
            &signed_in_person.session_cookies,
        )
        .await,
    )
    .await;
    let launch_group = groups["taskGroups"]
        .as_array()
        .or_else(|| groups.as_array())
        .expect("a list of groups")
        .iter()
        .find(|task_group| task_group["name"] == "Launch")
        .expect("the group should carry the card's new name")
        .clone();
    assert_eq!(launch_group["card"]["listName"], "Tuesday");
    assert_eq!(
        launch_group["card"]["due"],
        json!({ "date": "2027-02-01", "time": null })
    );
}

#[sqlx::test]
async fn a_card_put_in_a_group_gives_its_name_due_date_and_running_clock_to_the_task(
    db_pool: PgPool,
) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let plan_card_id = card_id(&board, "Plan").to_owned();
    patch(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{plan_card_id}"),
        json!({ "notes": "Kept", "dueDate": "2027-02-01", "dueTime": "09:07" }),
    )
    .await;
    start_card(&db_pool, &signed_in_person, &plan_card_id).await;
    drag_card(
        &db_pool,
        &signed_in_person,
        &plan_card_id,
        list_id(&board, "Tuesday"),
        0,
    )
    .await;
    let group_id = create_group_id(&db_pool, &signed_in_person).await;

    let card_detail =
        put_card_in_group(&db_pool, &signed_in_person, &plan_card_id, &group_id).await;

    assert_eq!(card_detail["card"]["kind"], "task");
    assert_eq!(card_detail["card"]["title"], "Plan");
    assert_eq!(card_detail["notes"], "Kept");
    assert_eq!(card_detail["card"]["dueDate"], "2027-02-01");
    assert_eq!(card_detail["card"]["dueTime"], "09:07");
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    let plan_task = find_task_named(&group_tasks, "Plan");
    assert_eq!(
        plan_task["due"],
        json!({ "date": "2027-02-01", "time": "09:07" })
    );
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_eq!(running_items[0]["source"]["id"], plan_task["id"]);
    assert_eq!(running_items[0]["title"], "Plan");
    assert_eq!(
        move_shapes(&read_history(&db_pool, &signed_in_person, &plan_card_id).await),
        vec![shape("Monday", "Tuesday", "byHand")]
    );
}

#[sqlx::test]
async fn a_step_added_to_a_lone_card_makes_it_a_group_that_can_be_undone_while_empty(
    db_pool: PgPool,
) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let plan_card_id = card_id(&board, "Plan").to_owned();
    patch(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{plan_card_id}"),
        json!({ "notes": "Kept", "dueDate": "2027-02-01" }),
    )
    .await;

    let card_detail = add_step(&db_pool, &signed_in_person, &plan_card_id, "Outline").await;

    assert_eq!(card_detail["card"]["kind"], "group");
    assert_eq!(card_detail["card"]["title"], "Plan");
    assert_eq!(card_detail["card"]["groupName"], "Plan");
    assert_eq!(card_detail["card"]["dueDate"], "2027-02-01");
    assert_eq!(card_detail["linkedTasks"][0]["name"], "Outline");
    assert_conflict(
        delete(
            &db_pool,
            &signed_in_person,
            &format!("/cards/{plan_card_id}/group"),
        )
        .await,
        "This group still has tasks. Delete or move them first.",
    )
    .await;

    let outline_id = card_detail["linkedTasks"][0]["id"].as_str().expect("an id");
    let response = delete(&db_pool, &signed_in_person, &format!("/tasks/{outline_id}")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{plan_card_id}/group"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let card_detail = response_json(response).await;
    assert_eq!(card_detail["card"]["kind"], "card");
    assert_eq!(card_detail["card"]["title"], "Plan");
    assert_eq!(card_detail["notes"], "Kept");
    assert_eq!(card_detail["card"]["dueDate"], "2027-02-01");
    assert_eq!(
        list_group_names(&db_pool, &signed_in_person).await,
        Vec::<String>::new()
    );
}

#[sqlx::test]
async fn taking_an_item_off_the_board_keeps_it_and_the_task_s_running_clock(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    let board = put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;
    let ship_card_id = card_id(&board, "Ship").to_owned();
    start_task(&db_pool, &signed_in_person, &task_id).await;

    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{ship_card_id}/place"),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let board = response_json(response).await;
    assert_eq!(card_titles_by_list(&board, "Monday"), vec!["Plan"]);
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    assert_eq!(find_task_named(&group_tasks, "Ship")["card"], Value::Null);
    let running_items = list_running(&db_pool, &signed_in_person).await;
    assert_eq!(running_items.as_array().expect("a list").len(), 1);
    assert_conflict(
        delete(
            &db_pool,
            &signed_in_person,
            &format!("/cards/{}/place", card_id(&board, "Plan")),
        )
        .await,
        "This card is only on the board. Put it in a group first, or delete it.",
    )
    .await;
}

#[sqlx::test]
async fn starting_a_task_card_runs_the_task_s_clock_and_a_group_card_its_own(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;
    let board = put_group_on_board(
        &db_pool,
        &signed_in_person,
        &group_id,
        list_id(&board, "Monday"),
    )
    .await;

    let task_run = start_card(&db_pool, &signed_in_person, card_id(&board, "Ship")).await;
    let group_run = start_card(&db_pool, &signed_in_person, card_id(&board, "Today")).await;

    assert_eq!(task_run["source"]["id"], task_id.as_str());
    assert_eq!(group_run["source"]["id"], card_id(&board, "Today"));
    let board = read_board(&db_pool, &signed_in_person, &board).await;
    let ship_detail = read_card(&db_pool, &signed_in_person, card_id(&board, "Ship")).await;
    assert_eq!(ship_detail["trackedEventCount"], 1);
}

#[sqlx::test]
async fn deleting_either_side_deletes_the_whole_item(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let group_id = create_group_id(&db_pool, &signed_in_person).await;
    for task_name in ["First", "Second", "Third"] {
        let group_tasks = add_task(&db_pool, &signed_in_person, &group_id, task_name, None).await;
        put_task_on_board(
            &db_pool,
            &signed_in_person,
            &task_id_named(&group_tasks, task_name),
            list_id(&board, "Monday"),
        )
        .await;
    }
    let board = put_group_on_board(
        &db_pool,
        &signed_in_person,
        &group_id,
        list_id(&board, "Tuesday"),
    )
    .await;

    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{}", card_id(&board, "Second")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/tasks/{}", task_id_named(&group_tasks, "First")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let board = read_board(&db_pool, &signed_in_person, &board).await;
    assert_eq!(card_titles_by_list(&board, "Monday"), vec!["Third", "Plan"]);
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    assert_eq!(group_tasks["tasks"].as_array().expect("a list").len(), 1);

    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/cards/{}", card_id(&board, "Today")),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let board = response_json(response).await;
    assert_eq!(card_titles_by_list(&board, "Monday"), vec!["Plan"]);
    assert_eq!(card_titles_by_list(&board, "Tuesday"), Vec::<String>::new());
    assert_eq!(
        list_group_names(&db_pool, &signed_in_person).await,
        Vec::<String>::new()
    );
}

#[sqlx::test]
async fn deleting_a_column_only_takes_linked_items_off_the_board(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;

    let response = delete(
        &db_pool,
        &signed_in_person,
        &format!("/lists/{}", list_id(&board, "Monday")),
    )
    .await;

    assert_eq!(response.status(), StatusCode::OK);
    let group_tasks = read_group_tasks(&db_pool, &signed_in_person, &group_id).await;
    assert_eq!(find_task_named(&group_tasks, "Ship")["card"], Value::Null);
}

#[sqlx::test]
async fn refuses_each_impossible_change_with_its_own_sentence(db_pool: PgPool) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let monday = json!({ "listId": list_id(&board, "Monday") });
    let (task_id, group_id) = add_top_level_task(&db_pool, &signed_in_person, "Ship").await;
    add_task(
        &db_pool,
        &signed_in_person,
        &group_id,
        "Tag",
        Some(&task_id),
    )
    .await;
    let group_tasks = add_task(&db_pool, &signed_in_person, &group_id, "Rest", None).await;
    let board = put_task_on_board(
        &db_pool,
        &signed_in_person,
        &task_id,
        list_id(&board, "Monday"),
    )
    .await;
    put_group_on_board(
        &db_pool,
        &signed_in_person,
        &group_id,
        list_id(&board, "Monday"),
    )
    .await;
    let board = read_board(&db_pool, &signed_in_person, &board).await;
    let ship_card_id = card_id(&board, "Ship");

    for (request_path, request_body, expected_message) in [
        (
            format!("/tasks/{}/card", task_id_named(&group_tasks, "Tag")),
            &monday,
            "A step can't be on the board by itself. Move it out to its group first.",
        ),
        (
            format!("/tasks/{task_id}/card"),
            &monday,
            "This task is already on a board.",
        ),
        (
            format!("/task-groups/{group_id}/card"),
            &monday,
            "This group is already on a board.",
        ),
        (
            format!("/cards/{ship_card_id}/group"),
            &json!({ "groupId": group_id }),
            "This card is already in a group.",
        ),
        (
            format!("/cards/{}/group", card_id(&board, "Today")),
            &json!({ "groupId": group_id }),
            "This card is already a group of its own.",
        ),
    ] {
        assert_conflict(
            put(
                &db_pool,
                &signed_in_person,
                &request_path,
                request_body.clone(),
            )
            .await,
            expected_message,
        )
        .await;
    }
    assert_conflict(
        delete(
            &db_pool,
            &signed_in_person,
            &format!("/cards/{ship_card_id}/group"),
        )
        .await,
        "Only a card that is a group can do this.",
    )
    .await;
    assert_conflict(
        move_task(
            &db_pool,
            &signed_in_person,
            &task_id,
            json!({
                "groupId": group_id,
                "parentId": task_id_named(&group_tasks, "Rest"),
                "position": 0,
            }),
        )
        .await,
        "This task is on the board, so it can't become a step. Take it off the board first.",
    )
    .await;
    for invalid_name in [String::from("  "), "a".repeat(501)] {
        let response = post_step(&db_pool, &signed_in_person, ship_card_id, &invalid_name).await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[sqlx::test]
async fn another_person_s_id_on_either_end_is_not_found(db_pool: PgPool) {
    let owner = sign_in_new_person(&db_pool).await;
    let other_person = sign_in_new_person(&db_pool).await;
    let owner_board = weekday_board(&db_pool, &owner).await;
    let other_board = weekday_board(&db_pool, &other_person).await;
    let (owner_task_id, owner_group_id) = add_top_level_task(&db_pool, &owner, "Ship").await;
    let (other_task_id, other_group_id) =
        add_top_level_task(&db_pool, &other_person, "Secret").await;
    let owner_list = json!({ "listId": list_id(&owner_board, "Monday") });
    let other_list = json!({ "listId": list_id(&other_board, "Monday") });
    let owner_card_id = card_id(&owner_board, "Plan");
    let other_card_id = card_id(&other_board, "Plan");

    for (request_path, request_body) in [
        (format!("/tasks/{other_task_id}/card"), &owner_list),
        (format!("/tasks/{owner_task_id}/card"), &other_list),
        (format!("/tasks/{MISSING_ID}/card"), &owner_list),
        (format!("/task-groups/{other_group_id}/card"), &owner_list),
        (format!("/task-groups/{owner_group_id}/card"), &other_list),
        (
            format!("/cards/{other_card_id}/group"),
            &json!({ "groupId": owner_group_id }),
        ),
        (
            format!("/cards/{owner_card_id}/group"),
            &json!({ "groupId": other_group_id }),
        ),
        (
            format!("/cards/{owner_card_id}/group"),
            &json!({ "groupId": "not-an-id" }),
        ),
    ] {
        let response = put(&db_pool, &owner, &request_path, request_body.clone()).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{request_path}");
    }
    for request_path in [
        format!("/cards/{other_card_id}/place"),
        format!("/cards/{other_card_id}/group"),
    ] {
        let response = delete(&db_pool, &owner, &request_path).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{request_path}");
    }
    let response = post_step(&db_pool, &owner, other_card_id, "Step").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let untouched_board = read_board(&db_pool, &other_person, &other_board).await;
    assert_eq!(untouched_board, other_board);
}

#[sqlx::test]
async fn putting_a_task_on_the_board_while_it_becomes_a_step_never_leaves_a_step_on_it(
    db_pool: PgPool,
) {
    let signed_in_person = sign_in_new_person(&db_pool).await;
    let board = weekday_board(&db_pool, &signed_in_person).await;
    let monday_list_id = list_id(&board, "Monday");
    let group_id = create_group_id(&db_pool, &signed_in_person).await;
    let group_tasks = add_task(&db_pool, &signed_in_person, &group_id, "Parent", None).await;
    let parent_task_id = task_id_named(&group_tasks, "Parent");

    for attempt in 0..20 {
        let task_name = format!("Task {attempt}");
        let group_tasks = add_task(&db_pool, &signed_in_person, &group_id, &task_name, None).await;
        let task_id = task_id_named(&group_tasks, &task_name);
        let card_path = format!("/tasks/{task_id}/card");
        let (put_response, move_response) = tokio::join!(
            put(
                &db_pool,
                &signed_in_person,
                &card_path,
                json!({ "listId": monday_list_id }),
            ),
            move_task(
                &db_pool,
                &signed_in_person,
                &task_id,
                json!({ "groupId": group_id, "parentId": parent_task_id, "position": 0 }),
            ),
        );

        let mut statuses = [put_response.status(), move_response.status()];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    }
    let step_card_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM cards JOIN tasks ON tasks.id = cards.task_id
         WHERE tasks.parent_id IS NOT NULL",
    )
    .fetch_one(&db_pool)
    .await
    .expect("the count should run");
    assert_eq!(step_card_count, 0);
}
