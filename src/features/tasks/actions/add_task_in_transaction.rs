use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::entities::task::{MAX_TASK_DEPTH, NewTask};
use crate::features::tasks::error::TaskError;

#[derive(Default)]
pub struct AddTaskInTransaction {
    postgres_task_source: PostgresTaskSource,
}

impl AddTaskInTransaction {
    pub fn new() -> Self {
        Self {
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        task_group_id: Uuid,
        task_name: &str,
        parent_task_id: Option<Uuid>,
        uncheck_cutoff_millis: Option<i64>,
    ) -> Result<Uuid, TaskError> {
        if let Some(parent_task_id) = parent_task_id {
            let parent_depth = self
                .postgres_task_source
                .find_depth(&mut *connection, task_group_id, parent_task_id)
                .await?
                .ok_or(TaskError::NotFound)?;
            if parent_depth >= MAX_TASK_DEPTH {
                return Err(TaskError::Invalid(String::from(
                    "tasks nest at most 32 levels deep",
                )));
            }
        }
        let next_position = self
            .postgres_task_source
            .next_position(&mut *connection, task_group_id, parent_task_id)
            .await?;
        let new_task = NewTask {
            id: Uuid::now_v7(),
            user_id,
            group_id: task_group_id,
            parent_id: parent_task_id,
            position: next_position,
            name: task_name.to_owned(),
        };
        self.postgres_task_source
            .insert(&mut *connection, &new_task)
            .await?;
        if let Some(parent_task_id) = parent_task_id {
            self.postgres_task_source
                .reopen_task_and_ancestors(
                    &mut *connection,
                    task_group_id,
                    parent_task_id,
                    uncheck_cutoff_millis,
                )
                .await?;
        }
        Ok(new_task.id)
    }
}
