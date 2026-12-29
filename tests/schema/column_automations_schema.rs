use sqlx::PgPool;
use sqlx::types::Uuid;

use crate::card_triggers_schema::{SeededOwner, seed_owner};

async fn set_on_enter(db_pool: &PgPool, list_id: Uuid, on_enter: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE board_lists SET on_enter = $2 WHERE id = $1")
        .bind(list_id)
        .bind(on_enter)
        .execute(db_pool)
        .await
        .map(|_| ())
}

async fn insert_move(
    db_pool: &PgPool,
    owner: &SeededOwner,
    reason: &str,
    effects_text: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO card_moves
             (id, user_id, card_id, moved_at, from_list_name, to_list_name, reason, effects)
         VALUES (gen_random_uuid(), $1, $2, now(), 'To Do', 'Doing', $3, $4::text::jsonb)",
    )
    .bind(owner.user_id)
    .bind(owner.card_id)
    .bind(reason)
    .bind(effects_text)
    .execute(db_pool)
    .await
    .map(|_| ())
}

#[sqlx::test]
async fn a_list_starts_with_its_automations_off(db_pool: PgPool) {
    let owner = seed_owner(&db_pool, "owner@example.com").await;

    let list_automations: (Option<String>, bool) =
        sqlx::query_as("SELECT on_enter, stops_clock_on_leave FROM board_lists WHERE id = $1")
            .bind(owner.doing_list_id)
            .fetch_one(&db_pool)
            .await
            .expect("the list should be readable");

    assert_eq!(list_automations, (None, false));
}

#[sqlx::test]
async fn takes_only_the_two_entry_automations(db_pool: PgPool) {
    let owner = seed_owner(&db_pool, "owner@example.com").await;

    for accepted_automation in ["start_clock", "complete_tasks"] {
        assert!(
            set_on_enter(&db_pool, owner.doing_list_id, accepted_automation)
                .await
                .is_ok(),
            "{accepted_automation}"
        );
    }
    for refused_automation in ["", "stop_clock", "startClock"] {
        assert!(
            set_on_enter(&db_pool, owner.doing_list_id, refused_automation)
                .await
                .is_err(),
            "{refused_automation}"
        );
    }
}

#[sqlx::test]
async fn a_move_keeps_its_effects_as_an_object(db_pool: PgPool) {
    let owner = seed_owner(&db_pool, "owner@example.com").await;

    for accepted_effects in [None, Some(r#"{"fromPosition": 2}"#)] {
        assert!(
            insert_move(&db_pool, &owner, "by_hand", accepted_effects)
                .await
                .is_ok(),
            "{accepted_effects:?}"
        );
    }
    for refused_effects in ["[]", "3", "null"] {
        assert!(
            insert_move(&db_pool, &owner, "by_hand", Some(refused_effects))
                .await
                .is_err(),
            "{refused_effects}"
        );
    }
}

#[sqlx::test]
async fn a_move_can_be_an_undone_one(db_pool: PgPool) {
    let owner = seed_owner(&db_pool, "owner@example.com").await;

    assert!(insert_move(&db_pool, &owner, "undone", None).await.is_ok());
    assert!(
        insert_move(&db_pool, &owner, "guessed", None)
            .await
            .is_err()
    );
}
