use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::boards::entities::board::Board;
use crate::features::cards::actions::delete_card_in_transaction::DeleteCardInTransaction;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::entities::card_item::{CardSubject, ItemCard};
use crate::features::cards::error::CardError;

pub struct TakeOffBoard<'a> {
    db_pool: &'a PgPool,
    lock_card_item: LockCardItem,
    delete_card_in_transaction: DeleteCardInTransaction,
    build_board: BuildBoard,
}

impl<'a> TakeOffBoard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_item: LockCardItem::new(),
            delete_card_in_transaction: DeleteCardInTransaction::new(),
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
        let mut take_off_transaction = self.db_pool.begin().await?;
        let locked_card_item = self
            .lock_card_item
            .execute(&mut take_off_transaction, user_id, card_id)
            .await?;
        if locked_card_item.subject == CardSubject::Alone {
            return Err(CardError::Conflict(String::from(
                "This card is only on the board. Put it in a group first, or delete it.",
            )));
        }
        self.delete_card_in_transaction
            .execute(
                &mut take_off_transaction,
                user_id,
                ItemCard {
                    card_id,
                    board_id: locked_card_item.board_summary.id,
                },
                now,
            )
            .await?;
        let board = self
            .build_board
            .execute(
                &mut take_off_transaction,
                user_id,
                locked_card_item.board_summary,
                request_time_zone,
                now,
            )
            .await?;
        take_off_transaction.commit().await?;
        Ok(board)
    }
}
