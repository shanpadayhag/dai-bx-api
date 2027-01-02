use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::boards::entities::board::Board;
use crate::features::cards::actions::delete_card_in_transaction::DeleteCardInTransaction;
use crate::features::cards::actions::delete_item_cards::DeleteItemCards;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::entities::card_item::{
    BoardItem, CardSubject, ItemCard, LockedCardItem,
};
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::remove_task_group::RemoveTaskGroup;
use crate::features::tasks::actions::remove_task::RemoveTask;

pub struct DeleteCard<'a> {
    db_pool: &'a PgPool,
    lock_card_item: LockCardItem,
    delete_card_in_transaction: DeleteCardInTransaction,
    delete_item_cards: DeleteItemCards,
    remove_task: RemoveTask,
    remove_task_group: RemoveTaskGroup,
    build_board: BuildBoard,
}

impl<'a> DeleteCard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_item: LockCardItem::new(),
            delete_card_in_transaction: DeleteCardInTransaction::new(),
            delete_item_cards: DeleteItemCards::new(),
            remove_task: RemoveTask::new(),
            remove_task_group: RemoveTaskGroup::new(),
            build_board: BuildBoard::new(),
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Board, CardError> {
        let mut delete_transaction = self.db_pool.begin().await?;
        let LockedCardItem {
            board_summary,
            subject,
        } = self
            .lock_card_item
            .execute(&mut delete_transaction, user_id, card_id)
            .await?;
        let item_card = ItemCard {
            card_id,
            board_id: board_summary.id,
        };
        match subject {
            CardSubject::Alone => {
                self.delete_card_in_transaction
                    .execute(&mut delete_transaction, user_id, item_card, now)
                    .await?;
            }
            CardSubject::Task {
                task_id,
                task_group_id,
            } => {
                self.delete_card_in_transaction
                    .execute(&mut delete_transaction, user_id, item_card, now)
                    .await?;
                self.remove_task
                    .execute(&mut delete_transaction, user_id, task_group_id, task_id)
                    .await?;
            }
            CardSubject::Group { task_group_id } => {
                self.delete_item_cards
                    .execute(
                        &mut delete_transaction,
                        user_id,
                        BoardItem::Group(task_group_id),
                        now,
                    )
                    .await?;
                self.remove_task_group
                    .execute(&mut delete_transaction, user_id, task_group_id)
                    .await?;
            }
        }
        let board = self
            .build_board
            .execute(
                &mut delete_transaction,
                user_id,
                board_summary,
                request_time_zone,
                now,
            )
            .await?;
        delete_transaction.commit().await?;
        Ok(board)
    }
}
