use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::calendar_events::actions::close_running_events::CloseRunningEvents;
use crate::features::calendar_events::entities::calendar_event::ClosingScope;
use crate::features::task_groups::data_sources::postgres::task_group_source::PostgresTaskGroupSource;
use crate::features::task_groups::error::TaskGroupError;

#[derive(Default)]
pub struct RemoveTaskGroup {
    close_running_events: CloseRunningEvents,
    postgres_task_group_source: PostgresTaskGroupSource,
}

impl RemoveTaskGroup {
    pub fn new() -> Self {
        Self {
            close_running_events: CloseRunningEvents::new(),
            postgres_task_group_source: PostgresTaskGroupSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        task_group_id: Uuid,
    ) -> Result<(), TaskGroupError> {
        self.close_running_events
            .execute(
                &mut *connection,
                user_id,
                ClosingScope::TaskGroup(task_group_id),
            )
            .await?;
        self.postgres_task_group_source
            .delete(&mut *connection, user_id, task_group_id)
            .await?;
        Ok(())
    }
}
