use sqlx::PgPool;
use uuid::Uuid;

use crate::features::tasks::data_sources::postgres::task_source::PostgresTaskSource;
use crate::features::tasks::entities::group_import::{GroupImport, PlainTask};
use crate::features::tasks::error::TaskError;

pub struct PreviewGroupImport<'a> {
    db_pool: &'a PgPool,
    postgres_task_source: PostgresTaskSource,
}

impl<'a> PreviewGroupImport<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            postgres_task_source: PostgresTaskSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        group_import: &GroupImport,
    ) -> Result<Vec<PlainTask>, TaskError> {
        let referenced_card_ids = group_import.referenced_card_ids();
        if referenced_card_ids.is_empty() {
            return Ok(Vec::new());
        }
        let referenced_cards = self
            .postgres_task_source
            .list_referenced_cards(self.db_pool, user_id, &referenced_card_ids)
            .await?;
        Ok(group_import.plan_card_links(&referenced_cards)?.plain_tasks)
    }
}
