use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::build_card_detail::BuildCardDetail;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card::CardDetail;
use crate::features::cards::entities::card_item::CardSubject;
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::remove_task_group::RemoveTaskGroup;

pub struct KeepOnlyCard<'a> {
    db_pool: &'a PgPool,
    lock_card_item: LockCardItem,
    remove_task_group: RemoveTaskGroup,
    build_card_detail: BuildCardDetail,
    postgres_card_item_source: PostgresCardItemSource,
}

impl<'a> KeepOnlyCard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_item: LockCardItem::new(),
            remove_task_group: RemoveTaskGroup::new(),
            build_card_detail: BuildCardDetail::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<CardDetail, CardError> {
        let mut keep_transaction = self.db_pool.begin().await?;
        let locked_card_item = self
            .lock_card_item
            .execute(&mut keep_transaction, user_id, card_id)
            .await?;
        let CardSubject::Group { task_group_id } = locked_card_item.subject else {
            return Err(CardError::Conflict(String::from(
                "Only a card that is a group can do this.",
            )));
        };
        if self
            .postgres_card_item_source
            .group_has_tasks(&mut *keep_transaction, task_group_id)
            .await?
        {
            return Err(CardError::Conflict(String::from(
                "This group still has tasks. Delete or move them first.",
            )));
        }
        self.postgres_card_item_source
            .leave_group(&mut *keep_transaction, card_id)
            .await?;
        self.remove_task_group
            .execute(&mut keep_transaction, user_id, task_group_id)
            .await?;
        let card_detail = self
            .build_card_detail
            .execute(
                &mut keep_transaction,
                user_id,
                card_id,
                request_time_zone,
                now,
            )
            .await?;
        keep_transaction.commit().await?;
        Ok(card_detail)
    }
}
