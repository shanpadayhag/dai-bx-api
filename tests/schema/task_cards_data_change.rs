use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::card_triggers_schema::seed_owner;

const COUNT_STATEMENT: &str = include_str!("../../ops/count-task-cards.sql");
const MOVE_STATEMENT: &str = include_str!("../../ops/move-task-cards.sql");
const UNDO_STATEMENT: &str = include_str!("../../ops/undo-task-cards.sql");

const LINKED_ITEMS: &str = r#"
DO $seed$
DECLARE
    person_id uuid := '{person_id}';
    board_id uuid := '{board_id}';
    list_id uuid := '{list_id}';
    group_id uuid := gen_random_uuid();
    parent_id uuid := gen_random_uuid();
    spec_card uuid := gen_random_uuid();
    done_card uuid := gen_random_uuid();
    step_card uuid := gen_random_uuid();
    same_card uuid := gen_random_uuid();
BEGIN
    INSERT INTO task_groups (id, user_id, name) VALUES (group_id, person_id, 'Work');
    INSERT INTO cards (id, user_id, board_id, list_id, position, title, notes, due_date, due_time) VALUES
        (spec_card, person_id, board_id, list_id, 1, 'Spec', 'By hand', '2027-02-01', '18:45'),
        (done_card, person_id, board_id, list_id, 2, 'Old work', '', NULL, NULL),
        (step_card, person_id, board_id, list_id, 3, 'Only a step', '', NULL, NULL),
        (same_card, person_id, board_id, list_id, 4, 'Same name', 'Kept', '2027-03-01', NULL);
    INSERT INTO tasks (id, user_id, group_id, parent_id, position, name, card_id, due_date, due_time, completed_at, created_at) VALUES
        (gen_random_uuid(), person_id, group_id, NULL, 0, 'Older open', spec_card, NULL, NULL, NULL, '2026-11-01'),
        (gen_random_uuid(), person_id, group_id, NULL, 1, 'Newest open', spec_card, '2027-02-02', NULL, NULL, '2026-11-02'),
        (gen_random_uuid(), person_id, group_id, NULL, 2, 'Newest done', spec_card, NULL, NULL, '2026-11-04', '2026-11-03'),
        (gen_random_uuid(), person_id, group_id, NULL, 3, 'First done', done_card, NULL, NULL, '2026-11-04', '2026-11-01'),
        (gen_random_uuid(), person_id, group_id, NULL, 4, 'Last done', done_card, NULL, NULL, '2026-11-03', '2026-11-02'),
        (parent_id, person_id, group_id, NULL, 5, 'Parent', NULL, NULL, NULL, NULL, '2026-11-01'),
        (gen_random_uuid(), person_id, group_id, parent_id, 0, 'Step', step_card, NULL, NULL, NULL, '2026-11-01'),
        (gen_random_uuid(), person_id, group_id, NULL, 6, 'Same name', same_card, NULL, NULL, NULL, '2026-11-01');
    INSERT INTO calendar_events (id, user_id, kind, title, card_id, starts_at, ends_at, finished_at) VALUES
        (gen_random_uuid(), person_id, 'tracked', 'Same name', same_card, '2026-12-01 08:00', '2026-12-01 09:00', '2026-12-01 09:00'),
        (gen_random_uuid(), person_id, 'tracked', 'Same name', same_card, '2026-12-02 08:00', NULL, NULL);
END
$seed$"#;

async fn run_script(db_pool: &PgPool, script: &'static str) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(script).execute(db_pool).await.map(|_| ())
}

async fn seed_linked_items(db_pool: &PgPool) {
    let owner = seed_owner(db_pool, "owner@example.com").await;
    let seed_statement = LINKED_ITEMS
        .replace("{person_id}", &owner.user_id.to_string())
        .replace("{board_id}", &owner.board_id.to_string())
        .replace("{list_id}", &owner.doing_list_id.to_string());
    sqlx::raw_sql(sqlx::AssertSqlSafe(seed_statement))
        .execute(db_pool)
        .await
        .expect("seeding linked items should succeed");
}

async fn read_lines(db_pool: &PgPool, statement: &'static str) -> Vec<String> {
    sqlx::query_scalar(statement)
        .fetch_all(db_pool)
        .await
        .expect("reading should succeed")
}

async fn read_cards(db_pool: &PgPool) -> Vec<String> {
    read_lines(
        db_pool,
        "SELECT concat_ws(' | ', cards.position, cards.title, tasks.name,
                          cards.due_date, cards.due_time, tasks.due_date, tasks.due_time, cards.notes)
         FROM cards LEFT JOIN tasks ON tasks.id = cards.task_id
         WHERE cards.position > 0
         ORDER BY cards.position",
    )
    .await
}

async fn read_links(db_pool: &PgPool) -> Vec<String> {
    read_lines(
        db_pool,
        "SELECT concat_ws(' ', name, card_id, completed_at) FROM tasks ORDER BY name, id",
    )
    .await
}

const LINKED_CARDS: [&str; 4] = [
    "1 | Spec | 2027-02-01 | 18:45:00 | By hand",
    "2 | Old work | ",
    "3 | Only a step | ",
    "4 | Same name | 2027-03-01 | Kept",
];
const MOVED_CARDS: [&str; 4] = [
    "1 | Newest open | 2027-02-02 | Was called: Spec\nWas due: 2027-02-01 18:45\nBy hand",
    "2 | Last done | Was called: Old work",
    "3 | Only a step | ",
    "4 | Same name | 2027-03-01 | Kept",
];

#[sqlx::test]
async fn counts_every_kind_of_link(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;

    let counts: Vec<(String, i64)> =
        sqlx::query_as(COUNT_STATEMENT.trim_end().trim_end_matches(';'))
            .fetch_all(&db_pool)
            .await
            .expect("counting should succeed");

    assert_eq!(
        counts
            .iter()
            .map(|(what, amount)| (what.as_str(), *amount))
            .collect::<Vec<_>>(),
        vec![
            ("groups", 1),
            ("tasks", 8),
            ("cards", 5),
            ("tasks that point at a card", 7),
            ("cards with a task", 4),
            ("cards with several tasks", 2),
            ("cards with only subtasks", 1),
            ("subtasks that point at a card", 1),
            ("pairs with two names", 5),
            ("pairs with two due dates", 1),
            ("pairs where only the card is due", 3),
        ]
    );
}

#[sqlx::test]
async fn links_become_task_cards_and_can_be_undone_and_moved_again(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;
    let links_before = read_links(&db_pool).await;
    assert_eq!(read_cards(&db_pool).await, LINKED_CARDS);

    for _ in 0..2 {
        run_script(&db_pool, MOVE_STATEMENT)
            .await
            .expect("the move should succeed");
        assert_eq!(read_cards(&db_pool).await, MOVED_CARDS);
        assert_eq!(read_links(&db_pool).await, links_before);

        run_script(&db_pool, UNDO_STATEMENT)
            .await
            .expect("the undo should succeed");
        assert_eq!(read_cards(&db_pool).await, LINKED_CARDS);
        assert_eq!(read_links(&db_pool).await, links_before);
    }
}

#[sqlx::test]
async fn moving_twice_changes_nothing_more_and_a_running_clock_goes_to_the_task(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;

    for _ in 0..2 {
        run_script(&db_pool, MOVE_STATEMENT)
            .await
            .expect("the move should succeed");
    }

    assert_eq!(read_cards(&db_pool).await, MOVED_CARDS);
    assert_eq!(
        read_lines(
            &db_pool,
            "SELECT concat_ws(' ', ends_at IS NULL, task_id IS NOT NULL, card_id IS NOT NULL)
             FROM calendar_events ORDER BY starts_at",
        )
        .await,
        ["f f t", "t t f"]
    );
}

#[sqlx::test]
async fn undoing_gives_a_group_s_card_its_name_back(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;
    run_script(&db_pool, MOVE_STATEMENT)
        .await
        .expect("the move should succeed");
    sqlx::query(
        "UPDATE cards SET title = NULL, group_id = (SELECT id FROM task_groups) WHERE position = 3",
    )
    .execute(&db_pool)
    .await
    .expect("the card should become the group");

    run_script(&db_pool, UNDO_STATEMENT)
        .await
        .expect("the undo should succeed");

    assert_eq!(read_cards(&db_pool).await[2], "3 | Work | ");
}

#[sqlx::test]
async fn a_difference_in_the_counts_changes_nothing(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;
    sqlx::raw_sql(
        "CREATE FUNCTION lose_a_task() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             DELETE FROM tasks WHERE name = 'Older open';
             RETURN NULL;
         END
         $$;
         CREATE TRIGGER lose_a_task AFTER UPDATE ON cards FOR EACH STATEMENT EXECUTE FUNCTION lose_a_task();",
    )
    .execute(&db_pool)
    .await
    .expect("the trigger should be created");
    let links_before = read_links(&db_pool).await;

    for script in [MOVE_STATEMENT, UNDO_STATEMENT] {
        let refusal = run_script(&db_pool, script)
            .await
            .expect_err("the script should refuse");
        assert!(refusal.to_string().contains("Nothing was changed"));
        assert_eq!(read_cards(&db_pool).await, LINKED_CARDS);
        assert_eq!(read_links(&db_pool).await, links_before);
    }
}

#[sqlx::test]
async fn the_move_leaves_a_group_s_card_alone(db_pool: PgPool) {
    seed_linked_items(&db_pool).await;
    let group_card_id: Uuid = sqlx::query_scalar(
        "UPDATE cards SET title = NULL, group_id = (SELECT id FROM task_groups) WHERE position = 3
         RETURNING id",
    )
    .fetch_one(&db_pool)
    .await
    .expect("the card should become the group");

    run_script(&db_pool, MOVE_STATEMENT)
        .await
        .expect("the move should succeed");

    let still_a_group: bool = sqlx::query_scalar(
        "SELECT group_id IS NOT NULL AND task_id IS NULL FROM cards WHERE id = $1",
    )
    .bind(group_card_id)
    .fetch_one(&db_pool)
    .await
    .expect("reading should succeed");
    assert!(still_a_group);
}
