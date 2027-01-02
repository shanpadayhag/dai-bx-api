use sqlx::PgExecutor;
use sqlx::types::Json;
use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::cards::entities::card_move::{
    CardMove, CardMoveReason, NewCardMove, RecordedCardMove, UndoCandidate,
};
use crate::features::cards::entities::move_effects::MoveEffects;

#[derive(Default)]
pub struct PostgresCardMoveSource;

impl PostgresCardMoveSource {
    pub async fn record(
        &self,
        executor: impl PgExecutor<'_>,
        new_card_move: &NewCardMove<'_>,
    ) -> Result<Option<RecordedCardMove>, sqlx::Error> {
        let recorded_row = sqlx::query!(
            "WITH moved_card AS (
                 UPDATE cards
                 SET last_moved_at = 'epoch'::timestamptz + $5::bigint * interval '1 millisecond'
                 WHERE id = $2
                 RETURNING id, user_id
             )
             INSERT INTO card_moves
                 (id, user_id, card_id, moved_at, from_list_name, to_list_name, reason, task_title, effects)
             SELECT $1,
                    moved_card.user_id,
                    moved_card.id,
                    'epoch'::timestamptz + $5::bigint * interval '1 millisecond',
                    (SELECT name FROM board_lists WHERE id = $3),
                    (SELECT name FROM board_lists WHERE id = $4),
                    $6,
                    $7,
                    $8
             FROM moved_card
             RETURNING id, user_id, from_list_name, to_list_name",
            Uuid::now_v7(),
            new_card_move.card_id,
            new_card_move.from_list_id,
            new_card_move.to_list_id,
            new_card_move.cause.moved_at.unix_millis(),
            new_card_move.cause.reason.as_str(),
            new_card_move.cause.task_title.as_deref(),
            new_card_move.effects.map(Json) as Option<Json<&MoveEffects>>,
        )
        .fetch_optional(executor)
        .await?;
        Ok(recorded_row.map(|recorded_row| RecordedCardMove {
            id: recorded_row.id,
            user_id: recorded_row.user_id,
            from_list_name: recorded_row.from_list_name,
            to_list_name: recorded_row.to_list_name,
        }))
    }

    pub async fn find_undo_candidate(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_id: Uuid,
        move_id: Uuid,
    ) -> Result<Option<UndoCandidate>, sqlx::Error> {
        let move_row = sqlx::query!(
            r#"SELECT cards.board_id,
                      (extract(epoch FROM card_moves.moved_at) * 1000)::bigint AS "moved_at_millis!",
                      card_moves.reason,
                      card_moves.effects AS "effects: Json<MoveEffects>",
                      NOT EXISTS (
                          SELECT FROM card_moves AS newer_moves
                          WHERE newer_moves.card_id = $2 AND newer_moves.id > $3
                      ) AS "is_newest!"
               FROM card_moves
               JOIN cards ON cards.id = card_moves.card_id
               WHERE card_moves.id = $3 AND card_moves.card_id = $2 AND card_moves.user_id = $1"#,
            user_id,
            card_id,
            move_id,
        )
        .fetch_optional(executor)
        .await?;
        Ok(move_row.map(|move_row| UndoCandidate {
            board_id: move_row.board_id,
            moved_at: UtcInstant::from_unix_millis(move_row.moved_at_millis),
            effects: move_row
                .effects
                .filter(|_| move_row.reason == CardMoveReason::ByHand.as_str())
                .map(|Json(effects)| effects),
            is_newest: move_row.is_newest,
        }))
    }

    pub async fn list_undo_group_ids(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        card_id: Uuid,
        effects: &MoveEffects,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        let stopped_event_ids: Vec<Uuid> = effects
            .stopped_events
            .iter()
            .map(|stopped_event| stopped_event.event_id)
            .collect();
        sqlx::query_scalar!(
            "SELECT DISTINCT tasks.group_id
             FROM tasks
             WHERE tasks.user_id = $1
               AND (tasks.id IN (SELECT card_tasks.task_id FROM card_tasks WHERE card_tasks.card_id = $2)
                    OR tasks.id = ANY($3)
                    OR tasks.id IN (
                        SELECT calendar_events.task_id
                        FROM calendar_events
                        WHERE calendar_events.id = ANY($4)
                    ))",
            user_id,
            card_id,
            &effects.completed_task_ids,
            &stopped_event_ids,
        )
        .fetch_all(executor)
        .await
    }

    pub async fn list_for_card(
        &self,
        executor: impl PgExecutor<'_>,
        card_id: Uuid,
        before_move_id: Option<Uuid>,
        row_limit: i64,
    ) -> Result<Vec<CardMove>, sqlx::Error> {
        let move_rows = sqlx::query!(
            r#"SELECT id,
                      (extract(epoch FROM moved_at) * 1000)::bigint AS "moved_at_millis!",
                      from_list_name,
                      to_list_name,
                      reason,
                      task_title,
                      effects AS "effects: Json<MoveEffects>"
               FROM card_moves
               WHERE card_id = $1 AND ($2::uuid IS NULL OR id < $2)
               ORDER BY id DESC
               LIMIT $3"#,
            card_id,
            before_move_id,
            row_limit,
        )
        .fetch_all(executor)
        .await?;
        move_rows
            .into_iter()
            .map(|move_row| {
                let reason = CardMoveReason::from_stored(&move_row.reason)
                    .ok_or_else(|| sqlx::Error::Decode("an unknown move reason".into()))?;
                Ok(CardMove {
                    id: move_row.id,
                    moved_at: UtcInstant::from_unix_millis(move_row.moved_at_millis),
                    from_list_name: move_row.from_list_name,
                    to_list_name: move_row.to_list_name,
                    reason,
                    task_title: move_row.task_title,
                    effects: move_row.effects.map(|Json(effects)| effects),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::features::cards::data_sources::postgres::card_source::tests::{
        seed_board_with_lists, seed_card, seed_user_id,
    };
    use crate::features::cards::entities::card_move::MoveCause;

    #[sqlx::test]
    async fn records_a_move_with_its_column_names_and_sets_the_card_s_clock(db_pool: PgPool) {
        let user_id = seed_user_id(&db_pool, "owner@example.com").await;
        let board = seed_board_with_lists(&db_pool, user_id, &["To Do", "Doing"]).await;
        let card_id = seed_card(&db_pool, user_id, board.board.id, board.lists[0].id, "Plan").await;
        let moved_at = UtcInstant::from_unix_millis(1_893_456_000_000);
        let started_cause = MoveCause {
            reason: CardMoveReason::Started,
            task_title: Some(String::from("Ship")),
            moved_at,
        };
        let by_hand_cause = MoveCause::without_task(CardMoveReason::ByHand, moved_at);

        for (from_list_id, to_list_id, move_cause) in [
            (board.lists[0].id, board.lists[1].id, &started_cause),
            (board.lists[1].id, board.lists[0].id, &by_hand_cause),
        ] {
            PostgresCardMoveSource
                .record(
                    &db_pool,
                    &NewCardMove {
                        card_id,
                        from_list_id: Some(from_list_id),
                        to_list_id: Some(to_list_id),
                        cause: move_cause,
                        effects: None,
                    },
                )
                .await
                .expect("the move should record");
        }
        let newest_first = PostgresCardMoveSource
            .list_for_card(&db_pool, card_id, None, 50)
            .await
            .expect("the read should run");
        let older_page = PostgresCardMoveSource
            .list_for_card(&db_pool, card_id, Some(newest_first[0].id), 50)
            .await
            .expect("the read should run");
        let last_moved_millis: i64 = sqlx::query_scalar(
            "SELECT (extract(epoch FROM last_moved_at) * 1000)::bigint FROM cards WHERE id = $1",
        )
        .bind(card_id)
        .fetch_one(&db_pool)
        .await
        .expect("the clock should read");

        let shapes: Vec<_> = newest_first
            .iter()
            .map(|card_move| {
                (
                    card_move.from_list_name.as_deref(),
                    card_move.to_list_name.as_deref(),
                    card_move.reason,
                    card_move.task_title.as_deref(),
                    card_move.moved_at,
                )
            })
            .collect();
        assert_eq!(
            shapes,
            vec![
                (
                    Some("Doing"),
                    Some("To Do"),
                    CardMoveReason::ByHand,
                    None,
                    moved_at
                ),
                (
                    Some("To Do"),
                    Some("Doing"),
                    CardMoveReason::Started,
                    Some("Ship"),
                    moved_at
                ),
            ]
        );
        assert_eq!(older_page.len(), 1);
        assert_eq!(older_page[0].reason, CardMoveReason::Started);
        assert_eq!(last_moved_millis, moved_at.unix_millis());
    }
}
