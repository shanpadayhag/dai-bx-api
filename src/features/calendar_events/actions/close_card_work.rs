use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::data_sources::postgres::calendar_event_source::PostgresCalendarEventSource;
use crate::features::calendar_events::entities::calendar_event::ClosedEvent;
use crate::features::calendar_events::error::CalendarEventError;

#[derive(Default)]
pub struct CloseCardWork {
    postgres_calendar_event_source: PostgresCalendarEventSource,
}

impl CloseCardWork {
    pub fn new() -> Self {
        Self {
            postgres_calendar_event_source: PostgresCalendarEventSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        locked_group_ids: &[Uuid],
    ) -> Result<Vec<ClosedEvent>, CalendarEventError> {
        Ok(self
            .postgres_calendar_event_source
            .close_card_work(&mut *connection, user_id, card_id, locked_group_ids)
            .await?)
    }
}
