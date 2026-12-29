use sqlx::PgConnection;

use crate::features::calendar_events::data_sources::postgres::calendar_event_source::PostgresCalendarEventSource;
use crate::features::calendar_events::entities::calendar_event::ReversedCardWork;
use crate::features::calendar_events::error::CalendarEventError;

#[derive(Default)]
pub struct ReverseCardWork {
    postgres_calendar_event_source: PostgresCalendarEventSource,
}

impl ReverseCardWork {
    pub fn new() -> Self {
        Self {
            postgres_calendar_event_source: PostgresCalendarEventSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        reversed_card_work: ReversedCardWork<'_>,
    ) -> Result<(), CalendarEventError> {
        if let Some(started_event_id) = reversed_card_work.started_event_id {
            self.postgres_calendar_event_source
                .delete_running(
                    &mut *connection,
                    reversed_card_work.user_id,
                    started_event_id,
                )
                .await?;
        }
        if !reversed_card_work.stopped_events.is_empty() {
            self.postgres_calendar_event_source
                .resume_stopped(&mut *connection, reversed_card_work)
                .await?;
        }
        Ok(())
    }
}
