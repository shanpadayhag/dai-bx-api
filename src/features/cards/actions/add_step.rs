use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::build_card_detail::BuildCardDetail;
use crate::features::cards::actions::find_card_title::FindCardTitle;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card::CardDetail;
use crate::features::cards::entities::card_item::CardSubject;
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::create_task_group::CreateTaskGroup;
use crate::features::task_groups::actions::find_uncheck_cutoffs::FindUncheckCutoffs;
use crate::features::tasks::actions::add_task_in_transaction::AddTaskInTransaction;

pub struct AddStep<'a> {
    db_pool: &'a PgPool,
    lock_card_item: LockCardItem,
    find_card_title: FindCardTitle,
    create_task_group: CreateTaskGroup,
    find_uncheck_cutoffs: FindUncheckCutoffs,
    add_task_in_transaction: AddTaskInTransaction,
    build_card_detail: BuildCardDetail,
    postgres_card_item_source: PostgresCardItemSource,
}

impl<'a> AddStep<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_item: LockCardItem::new(),
            find_card_title: FindCardTitle::new(),
            create_task_group: CreateTaskGroup::new(),
            find_uncheck_cutoffs: FindUncheckCutoffs::new(),
            add_task_in_transaction: AddTaskInTransaction::new(),
            build_card_detail: BuildCardDetail::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        step_name: &str,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<CardDetail, CardError> {
        let mut step_transaction = self.db_pool.begin().await?;
        let locked_card_item = self
            .lock_card_item
            .execute(&mut step_transaction, user_id, card_id)
            .await?;
        let (task_group_id, parent_task_id) = match locked_card_item.subject {
            CardSubject::Task {
                task_id,
                task_group_id,
            } => (task_group_id, Some(task_id)),
            CardSubject::Group { task_group_id } => (task_group_id, None),
            CardSubject::Alone => {
                let card_title = self
                    .find_card_title
                    .execute(&mut step_transaction, user_id, card_id)
                    .await?;
                let new_task_group = self
                    .create_task_group
                    .execute(&mut *step_transaction, user_id, &card_title)
                    .await?;
                self.postgres_card_item_source
                    .become_group(&mut *step_transaction, card_id, new_task_group.id)
                    .await?;
                (new_task_group.id, None)
            }
        };
        let uncheck_cutoff_millis = self
            .find_uncheck_cutoffs
            .execute(&mut *step_transaction, user_id, request_time_zone, now)
            .await?
            .cutoff_millis_for(task_group_id);
        self.add_task_in_transaction
            .execute(
                &mut step_transaction,
                user_id,
                task_group_id,
                step_name,
                parent_task_id,
                uncheck_cutoff_millis,
            )
            .await?;
        let card_detail = self
            .build_card_detail
            .execute(
                &mut step_transaction,
                user_id,
                card_id,
                request_time_zone,
                now,
            )
            .await?;
        step_transaction.commit().await?;
        Ok(card_detail)
    }
}
