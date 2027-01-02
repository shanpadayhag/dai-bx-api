use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::data_sources::postgres::calendar_event_source::PostgresCalendarEventSource;
use crate::features::calendar_events::entities::calendar_event::{
    NewRunningEvent, RunningOpen, TrackedSubject,
};
use crate::features::calendar_events::error::CalendarEventError;

#[derive(Default)]
pub struct OpenCardWork {
    postgres_calendar_event_source: PostgresCalendarEventSource,
}

impl OpenCardWork {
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
        tracked_subject: TrackedSubject,
        title: String,
    ) -> Result<Option<Uuid>, CalendarEventError> {
        if self
            .postgres_calendar_event_source
            .is_card_work_running(&mut *connection, card_id)
            .await?
        {
            return Ok(None);
        }
        let new_running_event = NewRunningEvent {
            id: Uuid::now_v7(),
            user_id,
            title,
            subject: tracked_subject,
        };
        let running_open = self
            .postgres_calendar_event_source
            .open_running(&mut *connection, &new_running_event)
            .await?;
        Ok((running_open == RunningOpen::Opened).then_some(new_running_event.id))
    }
}
