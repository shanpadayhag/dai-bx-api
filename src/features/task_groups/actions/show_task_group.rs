use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::task_groups::actions::list_task_groups::ListTaskGroups;
use crate::features::task_groups::data_sources::postgres::task_group_source::PostgresTaskGroupSource;
use crate::features::task_groups::entities::task_group::ScheduledTaskGroup;
use crate::features::task_groups::error::TaskGroupError;

pub struct ShowTaskGroup<'a> {
    db_pool: &'a PgPool,
    list_task_groups: ListTaskGroups,
    postgres_task_group_source: PostgresTaskGroupSource,
}

impl<'a> ShowTaskGroup<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            list_task_groups: ListTaskGroups::new(),
            postgres_task_group_source: PostgresTaskGroupSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        task_group_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<ScheduledTaskGroup, TaskGroupError> {
        let mut show_transaction = self.db_pool.begin().await?;
        self.postgres_task_group_source
            .set_hidden_at(&mut *show_transaction, user_id, task_group_id, None)
            .await?;
        let shown_task_group = self
            .list_task_groups
            .execute(
                &mut show_transaction,
                user_id,
                request_time_zone,
                now,
                Some(task_group_id),
            )
            .await?
            .pop()
            .ok_or(TaskGroupError::NotFound)?;
        show_transaction.commit().await?;
        Ok(shown_task_group)
    }
}
