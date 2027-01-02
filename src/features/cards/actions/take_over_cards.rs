use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::actions::hand_card_clocks_to_tasks::HandCardClocksToTasks;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card_item::CardTakeover;
use crate::features::cards::error::CardError;

#[derive(Default)]
pub struct TakeOverCards {
    hand_card_clocks_to_tasks: HandCardClocksToTasks,
    postgres_card_item_source: PostgresCardItemSource,
}

impl TakeOverCards {
    pub fn new() -> Self {
        Self {
            hand_card_clocks_to_tasks: HandCardClocksToTasks::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        board_ids: &[Uuid],
        card_takeovers: &[CardTakeover],
    ) -> Result<(), CardError> {
        self.postgres_card_item_source
            .lock_boards(&mut *connection, user_id, board_ids)
            .await?;
        let taken_card_ids = self
            .postgres_card_item_source
            .take_over_lone_cards(&mut *connection, user_id, card_takeovers)
            .await?;
        self.hand_card_clocks_to_tasks
            .execute(&mut *connection, user_id, &taken_card_ids)
            .await?;
        Ok(())
    }
}
