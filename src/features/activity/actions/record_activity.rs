use sqlx::PgExecutor;
use uuid::Uuid;

use crate::features::activity::data_sources::postgres::activity_source::PostgresActivitySource;
use crate::features::activity::entities::activity_entry::NewActivityEntry;

#[derive(Default)]
pub struct RecordActivity {
    postgres_activity_source: PostgresActivitySource,
}

impl RecordActivity {
    pub fn new() -> Self {
        Self {
            postgres_activity_source: PostgresActivitySource,
        }
    }

    pub async fn execute(
        &self,
        executor: impl PgExecutor<'_>,
        new_activity_entry: NewActivityEntry,
    ) -> Result<Uuid, sqlx::Error> {
        self.postgres_activity_source
            .insert(executor, new_activity_entry)
            .await
    }

    pub async fn execute_all(
        &self,
        executor: impl PgExecutor<'_>,
        new_activity_entries: Vec<NewActivityEntry>,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        self.postgres_activity_source
            .insert_all(executor, new_activity_entries)
            .await
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::core::utc_instant::UtcInstant;
    use crate::features::activity::data_sources::postgres::activity_source::tests::seed_subjects;
    use crate::features::activity::entities::activity_entry::{ActivityDetails, ActivitySubject};
    use crate::features::activity::entities::activity_page::ActivityQuery;

    fn completed_entry(user_id: Uuid, task_id: Uuid) -> NewActivityEntry {
        NewActivityEntry {
            user_id,
            occurred_at: UtcInstant::now(),
            subject: ActivitySubject::Task(task_id),
            details: ActivityDetails::TaskCompleted { is_subtask: false },
        }
    }

    async fn entry_count(db_pool: &PgPool, user_id: Uuid) -> usize {
        PostgresActivitySource
            .list(
                db_pool,
                user_id,
                ActivityQuery::parse(None, None, None).expect("defaults should parse"),
                100,
            )
            .await
            .expect("the list should run")
            .len()
    }

    #[sqlx::test]
    async fn records_the_entry_with_the_callers_committed_work(db_pool: PgPool) {
        let seeded_subjects = seed_subjects(&db_pool, "owner@example.com").await;
        let mut caller_transaction = db_pool.begin().await.expect("transaction should begin");

        RecordActivity::new()
            .execute(
                &mut *caller_transaction,
                completed_entry(seeded_subjects.user_id, seeded_subjects.task_id),
            )
            .await
            .expect("the entry should be recorded");
        caller_transaction
            .commit()
            .await
            .expect("commit should succeed");

        assert_eq!(entry_count(&db_pool, seeded_subjects.user_id).await, 1);
    }

    #[sqlx::test]
    async fn drops_the_entry_when_the_callers_work_rolls_back(db_pool: PgPool) {
        let seeded_subjects = seed_subjects(&db_pool, "owner@example.com").await;
        let mut caller_transaction = db_pool.begin().await.expect("transaction should begin");

        RecordActivity::new()
            .execute(
                &mut *caller_transaction,
                completed_entry(seeded_subjects.user_id, seeded_subjects.task_id),
            )
            .await
            .expect("the entry should be recorded");
        caller_transaction
            .rollback()
            .await
            .expect("rollback should succeed");

        assert_eq!(entry_count(&db_pool, seeded_subjects.user_id).await, 0);
    }

    #[sqlx::test]
    async fn records_several_entries_in_their_order_and_nothing_for_none(db_pool: PgPool) {
        let first_owner = seed_subjects(&db_pool, "owner@example.com").await;
        let second_owner = seed_subjects(&db_pool, "other@example.com").await;
        let record_activity = RecordActivity::new();

        let recorded_ids = record_activity
            .execute_all(
                &db_pool,
                vec![
                    completed_entry(first_owner.user_id, first_owner.task_id),
                    NewActivityEntry {
                        subject: ActivitySubject::Card(first_owner.card_id),
                        ..completed_entry(first_owner.user_id, first_owner.task_id)
                    },
                    completed_entry(second_owner.user_id, second_owner.task_id),
                ],
            )
            .await
            .expect("the entries should be recorded");
        let no_ids = record_activity
            .execute_all(&db_pool, Vec::new())
            .await
            .expect("nothing should be recorded");

        assert_eq!(recorded_ids.len(), 3);
        assert!(recorded_ids.is_sorted());
        assert_eq!(no_ids, Vec::<Uuid>::new());
        assert_eq!(entry_count(&db_pool, first_owner.user_id).await, 2);
        assert_eq!(entry_count(&db_pool, second_owner.user_id).await, 1);
    }
}
