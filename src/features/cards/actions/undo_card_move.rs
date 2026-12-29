use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::activity::actions::record_activity::RecordActivity;
use crate::features::activity::entities::activity_entry::{
    ActivityDetails, ActivitySubject, NewActivityEntry,
};
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::boards::actions::lock_board::LockBoard;
use crate::features::boards::entities::board::Board;
use crate::features::calendar_events::actions::reverse_card_work::ReverseCardWork;
use crate::features::calendar_events::entities::calendar_event::ReversedCardWork;
use crate::features::cards::actions::record_card_move::RecordCardMove;
use crate::features::cards::data_sources::postgres::card_move_source::PostgresCardMoveSource;
use crate::features::cards::data_sources::postgres::card_source::PostgresCardSource;
use crate::features::cards::entities::card::CardPlace;
use crate::features::cards::entities::card_move::{CardMoveReason, MoveCause, NewCardMove};
use crate::features::cards::entities::move_effects::MoveEffects;
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::find_uncheck_cutoffs::FindUncheckCutoffs;
use crate::features::task_groups::actions::lock_task_groups::LockTaskGroups;
use crate::features::tasks::actions::reopen_card_tasks::ReopenCardTasks;

pub struct UndoCardMove<'a> {
    db_pool: &'a PgPool,
    lock_task_groups: LockTaskGroups,
    lock_board: LockBoard,
    find_uncheck_cutoffs: FindUncheckCutoffs,
    reopen_card_tasks: ReopenCardTasks,
    reverse_card_work: ReverseCardWork,
    record_activity: RecordActivity,
    record_card_move: RecordCardMove,
    build_board: BuildBoard,
    postgres_card_source: PostgresCardSource,
    postgres_card_move_source: PostgresCardMoveSource,
}

impl<'a> UndoCardMove<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_task_groups: LockTaskGroups::new(),
            lock_board: LockBoard::new(),
            find_uncheck_cutoffs: FindUncheckCutoffs::new(),
            reopen_card_tasks: ReopenCardTasks::new(),
            reverse_card_work: ReverseCardWork::new(),
            record_activity: RecordActivity::new(),
            record_card_move: RecordCardMove::new(),
            build_board: BuildBoard::new(),
            postgres_card_source: PostgresCardSource,
            postgres_card_move_source: PostgresCardMoveSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        move_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Board, CardError> {
        let mut undo_transaction = self.db_pool.begin().await?;
        let undo_candidate = self
            .postgres_card_move_source
            .find_undo_candidate(&mut *undo_transaction, user_id, card_id, move_id)
            .await?
            .ok_or(CardError::NotFound)?;
        let board_id = undo_candidate.board_id;
        let move_effects = undo_candidate.into_undoable_effects(now)?;
        let undo_group_ids = self
            .postgres_card_move_source
            .list_undo_group_ids(&mut *undo_transaction, user_id, card_id, &move_effects)
            .await?;
        let locked_group_ids = self
            .lock_task_groups
            .execute(&mut *undo_transaction, user_id, &undo_group_ids)
            .await?;
        let board_summary = self
            .lock_board
            .execute(&mut *undo_transaction, user_id, board_id)
            .await?;
        self.postgres_card_move_source
            .find_undo_candidate(&mut *undo_transaction, user_id, card_id, move_id)
            .await?
            .ok_or(CardError::NotFound)?
            .into_undoable_effects(now)?;
        let uncheck_cutoffs = self
            .find_uncheck_cutoffs
            .execute(&mut *undo_transaction, user_id, request_time_zone, now)
            .await?;
        let reversed_card_work = ReversedCardWork {
            user_id,
            card_id,
            started_event_id: move_effects.started_event_id,
            stopped_events: &move_effects.stopped_events,
            locked_group_ids: &locked_group_ids,
            uncheck_cutoffs: &uncheck_cutoffs,
        };
        self.reopen_tasks(
            &mut undo_transaction,
            reversed_card_work,
            &move_effects.completed_task_ids,
            now,
        )
        .await?;
        self.reverse_card_work
            .execute(&mut undo_transaction, reversed_card_work)
            .await?;
        self.put_card_back(&mut undo_transaction, board_id, card_id, &move_effects, now)
            .await?;
        let board = self
            .build_board
            .execute(
                &mut undo_transaction,
                user_id,
                board_summary,
                request_time_zone,
                now,
            )
            .await?;
        undo_transaction.commit().await?;
        Ok(board)
    }

    async fn reopen_tasks(
        &self,
        connection: &mut PgConnection,
        reversed_card_work: ReversedCardWork<'_>,
        completed_task_ids: &[Uuid],
        now: UtcInstant,
    ) -> Result<(), CardError> {
        let reopened_tasks = self
            .reopen_card_tasks
            .execute(
                &mut *connection,
                reversed_card_work.card_id,
                completed_task_ids,
                reversed_card_work.locked_group_ids,
                reversed_card_work.uncheck_cutoffs,
            )
            .await?;
        for linked_task in reopened_tasks.iter().filter(|task| task.is_linked) {
            self.record_activity
                .execute(
                    &mut *connection,
                    NewActivityEntry {
                        user_id: reversed_card_work.user_id,
                        occurred_at: now,
                        subject: ActivitySubject::Task(linked_task.id),
                        details: ActivityDetails::TaskReopened {
                            is_subtask: linked_task.is_subtask,
                        },
                    },
                )
                .await?;
        }
        Ok(())
    }

    async fn put_card_back(
        &self,
        connection: &mut PgConnection,
        board_id: Uuid,
        card_id: Uuid,
        move_effects: &MoveEffects,
        now: UtcInstant,
    ) -> Result<(), CardError> {
        let from_list_id = move_effects.from_list_id;
        let current_place = self
            .postgres_card_source
            .find_place(&mut *connection, board_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        let from_list_card_count = self
            .postgres_card_source
            .count_in_list(&mut *connection, board_id, from_list_id)
            .await?
            .ok_or_else(|| {
                CardError::Conflict(String::from("The column it came from was deleted."))
            })?;
        self.postgres_card_source
            .move_to_other_list(
                &mut *connection,
                card_id,
                current_place,
                CardPlace {
                    list_id: from_list_id,
                    position: move_effects.from_position.min(from_list_card_count),
                },
            )
            .await?;
        self.record_card_move
            .execute(
                &mut *connection,
                &NewCardMove {
                    card_id,
                    from_list_id: Some(current_place.list_id),
                    to_list_id: Some(from_list_id),
                    cause: &MoveCause::without_task(CardMoveReason::Undone, now),
                    effects: None,
                },
            )
            .await?;
        Ok(())
    }
}
