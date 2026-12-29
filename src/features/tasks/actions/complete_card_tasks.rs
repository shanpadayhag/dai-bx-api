use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::task_groups::actions::find_uncheck_cutoffs::FindUncheckCutoffs;
use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::entities::task::ChangedCardTask;
use crate::features::tasks::error::TaskError;

#[derive(Default)]
pub struct CompleteCardTasks {
    find_uncheck_cutoffs: FindUncheckCutoffs,
    postgres_task_source: PostgresTaskSource,
}

impl CompleteCardTasks {
    pub fn new() -> Self {
        Self {
            find_uncheck_cutoffs: FindUncheckCutoffs::new(),
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        locked_group_ids: &[Uuid],
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Vec<ChangedCardTask>, TaskError> {
        if locked_group_ids.is_empty() {
            return Ok(Vec::new());
        }
        let uncheck_cutoffs = self
            .find_uncheck_cutoffs
            .execute(&mut *connection, user_id, request_time_zone, now)
            .await?;
        Ok(self
            .postgres_task_source
            .complete_card_tasks(
                &mut *connection,
                card_id,
                locked_group_ids,
                &uncheck_cutoffs,
            )
            .await?)
    }
}
