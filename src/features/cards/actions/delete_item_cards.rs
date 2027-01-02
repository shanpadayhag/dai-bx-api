use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::delete_card_in_transaction::DeleteCardInTransaction;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card_item::BoardItem;
use crate::features::cards::error::CardError;

#[derive(Default)]
pub struct DeleteItemCards {
    delete_card_in_transaction: DeleteCardInTransaction,
    postgres_card_item_source: PostgresCardItemSource,
}

impl DeleteItemCards {
    pub fn new() -> Self {
        Self {
            delete_card_in_transaction: DeleteCardInTransaction::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        board_item: BoardItem,
        now: UtcInstant,
    ) -> Result<(), CardError> {
        let item_cards = self
            .postgres_card_item_source
            .list_item_cards(&mut *connection, user_id, board_item)
            .await?;
        if item_cards.is_empty() {
            return Ok(());
        }
        let board_ids: Vec<Uuid> = item_cards
            .iter()
            .map(|item_card| item_card.board_id)
            .collect();
        self.postgres_card_item_source
            .lock_boards(&mut *connection, user_id, &board_ids)
            .await?;
        for item_card in item_cards {
            self.delete_card_in_transaction
                .execute(&mut *connection, user_id, item_card, now)
                .await?;
        }
        Ok(())
    }
}
