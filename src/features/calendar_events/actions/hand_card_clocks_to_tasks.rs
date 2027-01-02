use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::data_sources::postgres::calendar_event_source::PostgresCalendarEventSource;
use crate::features::calendar_events::error::CalendarEventError;

#[derive(Default)]
pub struct HandCardClocksToTasks {
    postgres_calendar_event_source: PostgresCalendarEventSource,
}

impl HandCardClocksToTasks {
    pub fn new() -> Self {
        Self {
            postgres_calendar_event_source: PostgresCalendarEventSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_ids: &[Uuid],
    ) -> Result<(), CalendarEventError> {
        self.postgres_calendar_event_source
            .hand_running_to_tasks(&mut *connection, user_id, card_ids)
            .await?;
        Ok(())
    }
}
