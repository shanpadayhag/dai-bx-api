use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::actions::close_running_events::CloseRunningEvents;
use crate::features::calendar_events::entities::calendar_event::ClosingScope;
use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::error::TaskError;

#[derive(Default)]
pub struct RemoveTask {
    close_running_events: CloseRunningEvents,
    postgres_task_source: PostgresTaskSource,
}

impl RemoveTask {
    pub fn new() -> Self {
        Self {
            close_running_events: CloseRunningEvents::new(),
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        task_group_id: Uuid,
        task_id: Uuid,
    ) -> Result<(), TaskError> {
        self.close_running_events
            .execute(&mut *connection, user_id, ClosingScope::Task(task_id))
            .await?;
        let task_place = self
            .postgres_task_source
            .delete(&mut *connection, task_group_id, task_id)
            .await?
            .ok_or(TaskError::NotFound)?;
        self.postgres_task_source
            .close_position_gap(&mut *connection, task_group_id, task_place)
            .await?;
        Ok(())
    }
}
