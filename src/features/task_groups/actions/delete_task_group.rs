use sqlx::PgPool;
use uuid::Uuid;

use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::delete_item_cards::DeleteItemCards;
use crate::features::cards::entities::card_item::BoardItem;
use crate::features::task_groups::actions::lock_task_group::LockTaskGroup;
use crate::features::task_groups::actions::remove_task_group::RemoveTaskGroup;
use crate::features::task_groups::error::TaskGroupError;

pub struct DeleteTaskGroup<'a> {
    db_pool: &'a PgPool,
    lock_task_group: LockTaskGroup,
    delete_item_cards: DeleteItemCards,
    remove_task_group: RemoveTaskGroup,
}

impl<'a> DeleteTaskGroup<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_task_group: LockTaskGroup::new(),
            delete_item_cards: DeleteItemCards::new(),
            remove_task_group: RemoveTaskGroup::new(),
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        task_group_id: Uuid,
        now: UtcInstant,
    ) -> Result<(), TaskGroupError> {
        let mut delete_transaction = self.db_pool.begin().await?;
        self.lock_task_group
            .execute(&mut *delete_transaction, user_id, task_group_id)
            .await?;
        self.delete_item_cards
            .execute(
                &mut delete_transaction,
                user_id,
                BoardItem::Group(task_group_id),
                now,
            )
            .await?;
        self.remove_task_group
            .execute(&mut delete_transaction, user_id, task_group_id)
            .await?;
        delete_transaction.commit().await?;
        Ok(())
    }
}
