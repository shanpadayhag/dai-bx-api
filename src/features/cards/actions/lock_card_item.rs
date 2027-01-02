use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::features::cards::data_sources::postgres::card_item_source::PostgresCardItemSource;
use crate::features::cards::entities::card_item::{BoardItem, CardSubject, LockedCardItem};
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::lock_task_group::LockTaskGroup;

const LOCK_ATTEMPTS: usize = 2;

#[derive(Default)]
pub struct LockCardItem {
    lock_task_group: LockTaskGroup,
    postgres_card_item_source: PostgresCardItemSource,
}

impl LockCardItem {
    pub fn new() -> Self {
        Self {
            lock_task_group: LockTaskGroup::new(),
            postgres_card_item_source: PostgresCardItemSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
    ) -> Result<LockedCardItem, CardError> {
        for _ in 0..LOCK_ATTEMPTS {
            let mut lock_savepoint = connection.begin().await?;
            if let Some(locked_card_item) = self
                .lock_once(&mut lock_savepoint, user_id, card_id)
                .await?
            {
                lock_savepoint.commit().await?;
                return Ok(locked_card_item);
            }
            lock_savepoint.rollback().await?;
        }
        Err(CardError::Conflict(String::from(
            "This card just changed. Try again.",
        )))
    }

    async fn lock_once(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
    ) -> Result<Option<LockedCardItem>, CardError> {
        let card_link = self
            .postgres_card_item_source
            .find_link(&mut *connection, user_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        if let Some(task_group_id) = card_link.subject.task_group_id() {
            self.lock_task_group
                .execute(&mut *connection, user_id, task_group_id)
                .await?;
        }
        let mut board_ids = vec![card_link.board_id];
        if let CardSubject::Group { task_group_id } = card_link.subject {
            board_ids.extend(
                self.postgres_card_item_source
                    .list_item_cards(&mut *connection, user_id, BoardItem::Group(task_group_id))
                    .await?
                    .into_iter()
                    .map(|item_card| item_card.board_id),
            );
        }
        let board_summary = self
            .postgres_card_item_source
            .lock_boards(&mut *connection, user_id, &board_ids)
            .await?
            .into_iter()
            .find(|board_summary| board_summary.id == card_link.board_id)
            .ok_or(CardError::NotFound)?;
        let locked_card_link = self
            .postgres_card_item_source
            .find_link(&mut *connection, user_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        if locked_card_link != card_link {
            return Ok(None);
        }
        Ok(Some(LockedCardItem {
            board_summary,
            subject: card_link.subject,
        }))
    }
}
