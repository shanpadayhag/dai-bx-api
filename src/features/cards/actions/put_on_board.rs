use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::board_lists::actions::lock_board_of_list::LockBoardOfList;
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::boards::entities::board::Board;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card::NEW_CARD_NOTES;
use crate::features::cards::entities::card_item::{BoardItem, NewItemCard};
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::lock_task_group::LockTaskGroup;
use crate::features::tasks::actions::lock_group_of_task::LockGroupOfTask;

pub struct PutOnBoard<'a> {
    db_pool: &'a PgPool,
    lock_task_group: LockTaskGroup,
    lock_group_of_task: LockGroupOfTask,
    lock_board_of_list: LockBoardOfList,
    build_board: BuildBoard,
    postgres_card_item_source: PostgresCardItemSource,
}

impl<'a> PutOnBoard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_task_group: LockTaskGroup::new(),
            lock_group_of_task: LockGroupOfTask::new(),
            lock_board_of_list: LockBoardOfList::new(),
            build_board: BuildBoard::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        board_item: BoardItem,
        list_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Board, CardError> {
        let mut put_transaction = self.db_pool.begin().await?;
        match board_item {
            BoardItem::Task(task_id) => {
                self.lock_group_of_task
                    .execute(&mut put_transaction, user_id, task_id)
                    .await?;
                let is_top_level = self
                    .postgres_card_item_source
                    .is_top_level_task(&mut *put_transaction, user_id, task_id)
                    .await?
                    .ok_or(CardError::NotFound)?;
                if !is_top_level {
                    return Err(CardError::Conflict(String::from(
                        "A step can't be on the board by itself. Move it out to its group first.",
                    )));
                }
            }
            BoardItem::Group(task_group_id) => {
                self.lock_task_group
                    .execute(&mut *put_transaction, user_id, task_group_id)
                    .await?;
            }
        }
        let board_summary = self
            .lock_board_of_list
            .execute(&mut put_transaction, user_id, list_id)
            .await?;
        if self
            .postgres_card_item_source
            .is_on_a_board(&mut *put_transaction, board_item)
            .await?
        {
            return Err(CardError::Conflict(String::from(match board_item {
                BoardItem::Task(_) => "This task is already on a board.",
                BoardItem::Group(_) => "This group is already on a board.",
            })));
        }
        self.postgres_card_item_source
            .open_top_place(&mut *put_transaction, list_id)
            .await?;
        self.postgres_card_item_source
            .insert_on_top(
                &mut *put_transaction,
                NewItemCard {
                    id: Uuid::now_v7(),
                    user_id,
                    board_id: board_summary.id,
                    list_id,
                    board_item,
                },
                NEW_CARD_NOTES,
            )
            .await?;
        let board = self
            .build_board
            .execute(
                &mut put_transaction,
                user_id,
                board_summary,
                request_time_zone,
                now,
            )
            .await?;
        put_transaction.commit().await?;
        Ok(board)
    }
}
