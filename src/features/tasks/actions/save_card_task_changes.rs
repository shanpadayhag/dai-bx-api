use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::entities::task::TaskChanges;
use crate::features::tasks::error::TaskError;

#[derive(Default)]
pub struct SaveCardTaskChanges {
    postgres_task_source: PostgresTaskSource,
}

impl SaveCardTaskChanges {
    pub fn new() -> Self {
        Self {
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        task_group_id: Uuid,
        task_id: Uuid,
        task_changes: &TaskChanges,
    ) -> Result<(), TaskError> {
        if self
            .postgres_task_source
            .update(&mut *connection, task_group_id, task_id, task_changes)
            .await?
        {
            Ok(())
        } else {
            Err(TaskError::NotFound)
        }
    }
}
