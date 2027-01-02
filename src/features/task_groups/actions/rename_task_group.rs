use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::task_groups::data_sources::postgres::task_group_source::PostgresTaskGroupSource;
use crate::features::task_groups::error::TaskGroupError;

#[derive(Default)]
pub struct RenameTaskGroup {
    postgres_task_group_source: PostgresTaskGroupSource,
}

impl RenameTaskGroup {
    pub fn new() -> Self {
        Self {
            postgres_task_group_source: PostgresTaskGroupSource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_group_id: Uuid,
        task_group_name: &str,
    ) -> Result<(), TaskGroupError> {
        self.postgres_task_group_source
            .rename(executor, user_id, task_group_id, task_group_name)
            .await?;
        Ok(())
    }
}
