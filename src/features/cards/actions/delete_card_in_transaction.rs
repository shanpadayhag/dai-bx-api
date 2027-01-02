use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::calendar_events::actions::close_running_events::CloseRunningEvents;
use crate::features::calendar_events::entities::calendar_event::ClosingScope;
use crate::features::card_schedules::actions::end_blocks_of_deleted_cards::EndBlocksOfDeletedCards;
use crate::features::card_schedules::entities::card_schedule::DeletedCards;
use crate::features::cards::data_sources::postgres::card_source::PostgresCardSource;
use crate::features::cards::entities::card_item::ItemCard;
use crate::features::cards::error::CardError;

#[derive(Default)]
pub struct DeleteCardInTransaction {
    close_running_events: CloseRunningEvents,
    end_blocks_of_deleted_cards: EndBlocksOfDeletedCards,
    postgres_card_source: PostgresCardSource,
}

impl DeleteCardInTransaction {
    pub fn new() -> Self {
        Self {
            close_running_events: CloseRunningEvents::new(),
            end_blocks_of_deleted_cards: EndBlocksOfDeletedCards::new(),
            postgres_card_source: PostgresCardSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        item_card: ItemCard,
        now: UtcInstant,
    ) -> Result<(), CardError> {
        let ItemCard { card_id, board_id } = item_card;
        self.close_running_events
            .execute(&mut *connection, user_id, ClosingScope::Card(card_id))
            .await?;
        self.end_blocks_of_deleted_cards
            .execute(&mut *connection, user_id, DeletedCards::Card(card_id), now)
            .await?;
        let removed_place = self
            .postgres_card_source
            .delete(&mut *connection, board_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        if let Some(removed_place) = removed_place {
            self.postgres_card_source
                .close_position_gap(&mut *connection, removed_place)
                .await?;
        }
        Ok(())
    }
}
