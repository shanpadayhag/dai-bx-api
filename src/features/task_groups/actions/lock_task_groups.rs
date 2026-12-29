use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::task_groups::data_sources::postgres::task_group_source::PostgresTaskGroupSource;
use crate::features::task_groups::error::TaskGroupError;

#[derive(Default)]
pub struct LockTaskGroups {
    postgres_task_group_source: PostgresTaskGroupSource,
}

impl LockTaskGroups {
    pub fn new() -> Self {
        Self {
            postgres_task_group_source: PostgresTaskGroupSource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        user_id: Uuid,
        task_group_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, TaskGroupError> {
        if task_group_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .postgres_task_group_source
            .lock_in_id_order(executor, user_id, task_group_ids)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::features::task_groups::data_sources::postgres::task_group_source::tests::{
        seed_task_group, seed_user_id,
    };

    #[sqlx::test]
    async fn locks_the_owner_s_groups_in_id_order(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let other_person_id = seed_user_id(&db_pool, "other@example.com").await;
        let first_group = seed_task_group(&db_pool, owner_id, "First").await;
        let second_group = seed_task_group(&db_pool, owner_id, "Second").await;
        let foreign_group = seed_task_group(&db_pool, other_person_id, "Foreign").await;

        let locked_group_ids = LockTaskGroups::new()
            .execute(
                &db_pool,
                owner_id,
                &[second_group.id, foreign_group.id, first_group.id],
            )
            .await
            .expect("the groups should lock");

        assert_eq!(locked_group_ids, vec![first_group.id, second_group.id]);
    }
}
