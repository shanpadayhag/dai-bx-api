use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::task_groups::entities::uncheck_cutoffs::UncheckCutoffs;
use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::entities::task::ChangedCardTask;
use crate::features::tasks::error::TaskError;

#[derive(Default)]
pub struct ReopenCardTasks {
    postgres_task_source: PostgresTaskSource,
}

impl ReopenCardTasks {
    pub fn new() -> Self {
        Self {
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        card_id: Uuid,
        task_ids: &[Uuid],
        locked_group_ids: &[Uuid],
        uncheck_cutoffs: &UncheckCutoffs,
    ) -> Result<Vec<ChangedCardTask>, TaskError> {
        if task_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .postgres_task_source
            .reopen_card_tasks(
                &mut *connection,
                card_id,
                task_ids,
                locked_group_ids,
                uncheck_cutoffs,
            )
            .await?)
    }
}
