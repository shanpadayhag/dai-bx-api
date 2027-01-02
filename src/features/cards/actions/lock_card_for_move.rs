use sqlx::PgConnection;
use uuid::Uuid;

use crate::features::boards::actions::lock_board::LockBoard;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::data_sources::postgres::card_crossing_source::PostgresCardCrossingSource;
use crate::features::cards::entities::card_crossing::LockedCard;
use crate::features::cards::error::CardError;

#[derive(Default)]
pub struct LockCardForMove {
    lock_board: LockBoard,
    lock_card_item: LockCardItem,
    postgres_card_crossing_source: PostgresCardCrossingSource,
}

impl LockCardForMove {
    pub fn new() -> Self {
        Self {
            lock_board: LockBoard::new(),
            lock_card_item: LockCardItem::new(),
            postgres_card_crossing_source: PostgresCardCrossingSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
    ) -> Result<LockedCard, CardError> {
        let card_lock_scope = self
            .postgres_card_crossing_source
            .find_lock_scope(&mut *connection, user_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        if card_lock_scope.has_automations {
            let locked_card_item = self
                .lock_card_item
                .execute(&mut *connection, user_id, card_id)
                .await?;
            return Ok(LockedCard {
                locked_group_ids: Some(
                    locked_card_item
                        .subject
                        .task_group_id()
                        .into_iter()
                        .collect(),
                ),
                board_summary: locked_card_item.board_summary,
            });
        }
        let board_summary = self
            .lock_board
            .execute(&mut *connection, user_id, card_lock_scope.board_id)
            .await?;
        Ok(LockedCard {
            board_summary,
            locked_group_ids: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::core::request_time_zone::RequestTimeZone;
    use crate::core::utc_instant::UtcInstant;
    use crate::features::board_lists::actions::update_board_list::UpdateBoardList;
    use crate::features::board_lists::entities::board_list::ListChanges;
    use crate::features::cards::data_sources::postgres::card_source::tests::{
        make_group_card, seed_board_with_lists, seed_card, seed_user_id,
    };
    use crate::features::task_groups::actions::create_task_group::CreateTaskGroup;
    use crate::features::tasks::actions::add_task::AddTask;

    async fn seed_linked_group_id(db_pool: &PgPool, user_id: Uuid, card_id: Uuid) -> Uuid {
        let task_group = CreateTaskGroup::new()
            .execute(db_pool, user_id, "Today")
            .await
            .expect("the group should be created");
        AddTask::new(db_pool)
            .execute(
                user_id,
                task_group.id,
                "Ship",
                None,
                &RequestTimeZone::default(),
                UtcInstant::now(),
            )
            .await
            .expect("the task should be added");
        make_group_card(db_pool, card_id, task_group.id).await;
        task_group.id
    }

    #[sqlx::test]
    async fn locks_the_linked_groups_only_on_a_board_with_an_automation(db_pool: PgPool) {
        let owner_id = seed_user_id(&db_pool, "owner@example.com").await;
        let other_person_id = seed_user_id(&db_pool, "other@example.com").await;
        let board = seed_board_with_lists(&db_pool, owner_id, &["Doing"]).await;
        let list_id = board.lists[0].id;
        let card_id = seed_card(&db_pool, owner_id, board.board.id, list_id, "Plan").await;
        let task_group_id = seed_linked_group_id(&db_pool, owner_id, card_id).await;
        let mut connection = db_pool.acquire().await.expect("a connection");

        let lock_without_automations = LockCardForMove::new()
            .execute(&mut connection, owner_id, card_id)
            .await
            .expect("the card should lock");
        UpdateBoardList::new(&db_pool)
            .execute(
                owner_id,
                list_id,
                ListChanges {
                    name: None,
                    archive_after_change: None,
                    on_enter_change: None,
                    stops_clock_on_leave: Some(true),
                },
                &RequestTimeZone::default(),
                UtcInstant::now(),
            )
            .await
            .expect("the automation should save");
        let lock_with_automations = LockCardForMove::new()
            .execute(&mut connection, owner_id, card_id)
            .await
            .expect("the card should lock");
        let foreign_lock = LockCardForMove::new()
            .execute(&mut connection, other_person_id, card_id)
            .await;

        assert_eq!(lock_without_automations.board_summary, board.board);
        assert_eq!(lock_without_automations.locked_group_ids, None);
        assert_eq!(
            lock_with_automations.locked_group_ids,
            Some(vec![task_group_id])
        );
        assert!(matches!(foreign_lock, Err(CardError::NotFound)));
    }
}
