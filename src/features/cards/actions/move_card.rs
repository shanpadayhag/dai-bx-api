use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::cards::actions::lock_card_for_move::LockCardForMove;
use crate::features::cards::actions::record_card_move::RecordCardMove;
use crate::features::cards::actions::run_column_automations::RunColumnAutomations;
use crate::features::cards::data_sources::postgres::card_source::PostgresCardSource;
use crate::features::cards::entities::card::CardPlace;
use crate::features::cards::entities::card_crossing::{CardCrossing, LockedCard};
use crate::features::cards::entities::card_move::{
    CardMoveReason, MoveCause, MovedCard, NewCardMove,
};
use crate::features::cards::error::CardError;

pub struct MoveCard<'a> {
    db_pool: &'a PgPool,
    lock_card_for_move: LockCardForMove,
    build_board: BuildBoard,
    postgres_card_source: PostgresCardSource,
    record_card_move: RecordCardMove,
    run_column_automations: RunColumnAutomations,
}

impl<'a> MoveCard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_for_move: LockCardForMove::new(),
            build_board: BuildBoard::new(),
            postgres_card_source: PostgresCardSource,
            record_card_move: RecordCardMove::new(),
            run_column_automations: RunColumnAutomations::new(),
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        requested_place: CardPlace,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<MovedCard, CardError> {
        let mut move_transaction = self.db_pool.begin().await?;
        let LockedCard {
            board_summary,
            locked_group_ids,
        } = self
            .lock_card_for_move
            .execute(&mut move_transaction, user_id, card_id)
            .await?;
        let current_place = self
            .postgres_card_source
            .find_place(&mut *move_transaction, board_summary.id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        let target_card_count = self
            .postgres_card_source
            .count_in_list(
                &mut *move_transaction,
                board_summary.id,
                requested_place.list_id,
            )
            .await?
            .ok_or_else(|| {
                CardError::Invalid(String::from("a card moves only within its board"))
            })?;
        let mut move_effects = None;
        let is_moved = if requested_place.list_id == current_place.list_id {
            let target_position = requested_place.position.min(target_card_count - 1);
            let is_reordered = target_position != current_place.position;
            if is_reordered {
                self.postgres_card_source
                    .move_within_list(
                        &mut *move_transaction,
                        card_id,
                        current_place,
                        target_position,
                    )
                    .await?;
            }
            is_reordered
        } else {
            let target_place = CardPlace {
                list_id: requested_place.list_id,
                position: requested_place.position.min(target_card_count),
            };
            self.postgres_card_source
                .move_to_other_list(&mut *move_transaction, card_id, current_place, target_place)
                .await?;
            move_effects = self
                .run_column_automations
                .execute(
                    &mut move_transaction,
                    CardCrossing {
                        card_id,
                        from_place: current_place,
                        to_list_id: Some(requested_place.list_id),
                        reason: CardMoveReason::ByHand,
                        locked_group_ids: locked_group_ids.as_deref(),
                    },
                    request_time_zone,
                    now,
                )
                .await?;
            true
        };
        let mut effect_counts = None;
        if is_moved {
            let recorded_card_move = self
                .record_card_move
                .execute(
                    &mut move_transaction,
                    &NewCardMove {
                        card_id,
                        from_list_id: Some(current_place.list_id),
                        to_list_id: Some(requested_place.list_id),
                        cause: &MoveCause::without_task(CardMoveReason::ByHand, now),
                        effects: move_effects.as_ref(),
                    },
                )
                .await?;
            effect_counts =
                recorded_card_move
                    .zip(move_effects)
                    .map(|(recorded_card_move, move_effects)| {
                        move_effects.counts(recorded_card_move.id)
                    });
        }
        let board = self
            .build_board
            .execute(
                &mut move_transaction,
                user_id,
                board_summary,
                request_time_zone,
                now,
            )
            .await?;
        move_transaction.commit().await?;
        Ok(MovedCard {
            board,
            effect_counts,
        })
    }
}
