use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::card_triggers_schema::seed_owner;
use crate::support::count_rows;

type CardItemRow = (Uuid, String, String, Option<String>, Option<String>);

struct SeededItems {
    user_id: Uuid,
    board_id: Uuid,
    list_id: Uuid,
    lone_card_id: Uuid,
    group_id: Uuid,
    task_id: Uuid,
}

async fn seed_items(db_pool: &PgPool, email: &str) -> SeededItems {
    let owner = seed_owner(db_pool, email).await;
    let group_id: Uuid = sqlx::query_scalar(
        "INSERT INTO task_groups (id, user_id, name) VALUES (gen_random_uuid(), $1, 'Go to BDO')
         RETURNING id",
    )
    .bind(owner.user_id)
    .fetch_one(db_pool)
    .await
    .expect("seed group insert should succeed");
    let task_id: Uuid = sqlx::query_scalar(
        "INSERT INTO tasks (id, user_id, group_id, position, name, due_date, due_time)
         VALUES (gen_random_uuid(), $1, $2, 0, 'Bring two IDs', '2027-01-05', '09:30')
         RETURNING id",
    )
    .bind(owner.user_id)
    .bind(group_id)
    .fetch_one(db_pool)
    .await
    .expect("seed task insert should succeed");
    SeededItems {
        user_id: owner.user_id,
        board_id: owner.board_id,
        list_id: owner.doing_list_id,
        lone_card_id: owner.card_id,
        group_id,
        task_id,
    }
}

async fn add_item_card(
    db_pool: &PgPool,
    seeded_items: &SeededItems,
    title: Option<&str>,
    task_id: Option<Uuid>,
    group_id: Option<Uuid>,
    due_date: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO cards (id, user_id, board_id, list_id, position, title, notes, task_id, group_id, due_date)
         VALUES (gen_random_uuid(), $1, $2, $3, 1, $4, '', $5, $6, $7::date)
         RETURNING id",
    )
    .bind(seeded_items.user_id)
    .bind(seeded_items.board_id)
    .bind(seeded_items.list_id)
    .bind(title)
    .bind(task_id)
    .bind(group_id)
    .bind(due_date)
    .fetch_one(db_pool)
    .await
}

async fn delete_by_id(db_pool: &PgPool, delete_statement: &'static str, id: Uuid) {
    sqlx::query(delete_statement)
        .bind(id)
        .execute(db_pool)
        .await
        .expect("the delete should succeed");
}

#[sqlx::test]
async fn refuses_a_card_that_is_both_a_task_and_a_group(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;

    let insert_result = add_item_card(
        &db_pool,
        &seeded_items,
        None,
        Some(seeded_items.task_id),
        Some(seeded_items.group_id),
        None,
    )
    .await;

    assert!(insert_result.is_err());
}

#[sqlx::test]
async fn keeps_a_name_in_one_place_only(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    let (task_id, group_id) = (seeded_items.task_id, seeded_items.group_id);

    for (title, task_id, group_id) in [
        (Some("A second name"), Some(task_id), None),
        (Some("A second name"), None, Some(group_id)),
        (None, None, None),
    ] {
        let insert_result =
            add_item_card(&db_pool, &seeded_items, title, task_id, group_id, None).await;

        assert!(insert_result.is_err(), "{title:?} {task_id:?} {group_id:?}");
    }
}

#[sqlx::test]
async fn keeps_a_due_date_on_the_task_but_on_a_group_s_card(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    let due_date = Some("2027-01-09");

    let task_card = add_item_card(
        &db_pool,
        &seeded_items,
        None,
        Some(seeded_items.task_id),
        None,
        due_date,
    )
    .await;
    let group_card = add_item_card(
        &db_pool,
        &seeded_items,
        None,
        None,
        Some(seeded_items.group_id),
        due_date,
    )
    .await;

    assert!(task_card.is_err());
    assert!(group_card.is_ok());
}

#[sqlx::test]
async fn refuses_a_second_card_for_one_task_or_group(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;

    for (task_id, group_id) in [
        (Some(seeded_items.task_id), None),
        (None, Some(seeded_items.group_id)),
    ] {
        let first_card =
            add_item_card(&db_pool, &seeded_items, None, task_id, group_id, None).await;
        let second_card =
            add_item_card(&db_pool, &seeded_items, None, task_id, group_id, None).await;

        assert!(first_card.is_ok());
        assert!(second_card.is_err());
    }
}

#[sqlx::test]
async fn refuses_a_card_for_another_person_s_task_or_group(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    let other_items = seed_items(&db_pool, "other@example.com").await;

    for (task_id, group_id) in [
        (Some(other_items.task_id), None),
        (None, Some(other_items.group_id)),
    ] {
        let insert_result =
            add_item_card(&db_pool, &seeded_items, None, task_id, group_id, None).await;

        assert!(insert_result.is_err());
    }
}

#[sqlx::test]
async fn deleting_a_task_a_group_or_a_person_leaves_no_card_behind(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    let task_id = Some(seeded_items.task_id);
    let group_id = Some(seeded_items.group_id);

    add_item_card(&db_pool, &seeded_items, None, task_id, None, None)
        .await
        .expect("the task card should be added");
    delete_by_id(
        &db_pool,
        "DELETE FROM tasks WHERE id = $1",
        seeded_items.task_id,
    )
    .await;
    assert_eq!(count_rows(&db_pool, "cards").await, 1);

    add_item_card(&db_pool, &seeded_items, None, None, group_id, None)
        .await
        .expect("the group card should be added");
    delete_by_id(
        &db_pool,
        "DELETE FROM task_groups WHERE id = $1",
        seeded_items.group_id,
    )
    .await;
    assert_eq!(count_rows(&db_pool, "cards").await, 1);

    delete_by_id(
        &db_pool,
        "DELETE FROM users WHERE id = $1",
        seeded_items.user_id,
    )
    .await;
    assert_eq!(count_rows(&db_pool, "cards").await, 0);
}

#[sqlx::test]
async fn deleting_a_card_keeps_its_task_and_its_group(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    for (task_id, group_id) in [
        (Some(seeded_items.task_id), None),
        (None, Some(seeded_items.group_id)),
    ] {
        let card_id = add_item_card(&db_pool, &seeded_items, None, task_id, group_id, None)
            .await
            .expect("the card should be added");

        delete_by_id(&db_pool, "DELETE FROM cards WHERE id = $1", card_id).await;
    }

    assert_eq!(count_rows(&db_pool, "tasks").await, 1);
    assert_eq!(count_rows(&db_pool, "task_groups").await, 1);
}

#[sqlx::test]
async fn names_each_kind_of_card_from_where_its_name_lives(db_pool: PgPool) {
    let seeded_items = seed_items(&db_pool, "owner@example.com").await;
    let task_card_id = add_item_card(
        &db_pool,
        &seeded_items,
        None,
        Some(seeded_items.task_id),
        None,
        None,
    )
    .await
    .expect("the task card should be added");
    let group_card_id = add_item_card(
        &db_pool,
        &seeded_items,
        None,
        None,
        Some(seeded_items.group_id),
        Some("2027-01-09"),
    )
    .await
    .expect("the group card should be added");

    let mut card_items: Vec<CardItemRow> =
        sqlx::query_as(
            "SELECT id, kind, title, to_char(due_date + coalesce(due_time, '00:00'), 'YYYY-MM-DD HH24:MI'), group_name
             FROM card_items",
        )
        .fetch_all(&db_pool)
        .await
        .expect("the view should be readable");
    card_items.sort_by(|left, right| left.1.cmp(&right.1));

    let group_name = Some(String::from("Go to BDO"));
    assert_eq!(
        card_items,
        vec![
            (
                seeded_items.lone_card_id,
                String::from("card"),
                String::from("Write the intro"),
                None,
                None
            ),
            (
                group_card_id,
                String::from("group"),
                String::from("Go to BDO"),
                Some(String::from("2027-01-09 00:00")),
                group_name.clone()
            ),
            (
                task_card_id,
                String::from("task"),
                String::from("Bring two IDs"),
                Some(String::from("2027-01-05 09:30")),
                group_name
            ),
        ]
    );
}

#[sqlx::test]
async fn views_are_read_by_the_app_role_alone_and_follow_its_row_rules(db_pool: PgPool) {
    let open_views: Vec<String> = sqlx::query_scalar(
        "SELECT view_class.relname::text
         FROM pg_class AS view_class
         WHERE view_class.relnamespace = 'public'::regnamespace
           AND view_class.relkind IN ('v', 'm')
           AND (
               NOT coalesce('security_invoker=true' = ANY (view_class.reloptions), false)
               OR EXISTS (
                   SELECT FROM aclexplode(view_class.relacl) AS view_grant
                   WHERE view_grant.grantee <> view_class.relowner
                     AND (
                         view_grant.grantee <> 'daibx_app'::regrole
                         OR view_grant.privilege_type <> 'SELECT'
                     )
               )
           )
         ORDER BY 1",
    )
    .fetch_all(&db_pool)
    .await
    .expect("catalog query should succeed");
    let readable_view_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class
         WHERE relnamespace = 'public'::regnamespace
           AND relkind = 'v'
           AND has_table_privilege('daibx_app', oid, 'SELECT')",
    )
    .fetch_one(&db_pool)
    .await
    .expect("catalog query should succeed");

    assert!(
        open_views.is_empty(),
        "views open to others: {open_views:?}"
    );
    assert_eq!(readable_view_count, 2);
}
