use sqlx::PgPool;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::actions::build_board::BuildBoard;
use crate::features::boards::entities::board::Board;
use crate::features::calendar_events::actions::rename_tracked_events::RenameTrackedEvents;
use crate::features::calendar_events::entities::calendar_event::TrackedSubject;
use crate::features::cards::actions::lock_card_item::LockCardItem;
use crate::features::cards::data_sources::postgres::card_source::PostgresCardSource;
use crate::features::cards::entities::card::{CardChanges, CardDue};
use crate::features::cards::entities::card_item::{CardSubject, LockedCardItem};
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::rename_task_group::RenameTaskGroup;
use crate::features::tasks::actions::save_card_task_changes::SaveCardTaskChanges;
use crate::features::tasks::entities::task::{TaskChanges, parse_task_due};

fn task_changes_of(
    card_changes: &CardChanges,
    changed_due: &CardDue,
) -> Result<TaskChanges, CardError> {
    let changes_due =
        card_changes.due_date_change.is_some() || card_changes.due_time_change.is_some();
    let task_due = changed_due
        .due_date
        .as_deref()
        .map(|due_date| parse_task_due(due_date, changed_due.due_time.as_deref()))
        .transpose()?;
    Ok(TaskChanges {
        name: card_changes.title.clone(),
        due_change: changes_due.then_some(task_due),
        ..TaskChanges::default()
    })
}

pub struct UpdateCard<'a> {
    db_pool: &'a PgPool,
    lock_card_item: LockCardItem,
    save_card_task_changes: SaveCardTaskChanges,
    rename_task_group: RenameTaskGroup,
    build_board: BuildBoard,
    rename_tracked_events: RenameTrackedEvents,
    postgres_card_source: PostgresCardSource,
}

impl<'a> UpdateCard<'a> {
    pub fn new(db_pool: &'a PgPool) -> Self {
        Self {
            db_pool,
            lock_card_item: LockCardItem::new(),
            save_card_task_changes: SaveCardTaskChanges::new(),
            rename_task_group: RenameTaskGroup::new(),
            build_board: BuildBoard::new(),
            rename_tracked_events: RenameTrackedEvents::new(),
            postgres_card_source: PostgresCardSource,
        }
    }

    pub async fn execute(
        &self,
        user_id: Uuid,
        card_id: Uuid,
        card_changes: &CardChanges,
        renames_events: bool,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Board, CardError> {
        let mut update_transaction = self.db_pool.begin().await?;
        let LockedCardItem {
            board_summary,
            subject,
        } = self
            .lock_card_item
            .execute(&mut update_transaction, user_id, card_id)
            .await?;
        let current_due = self
            .postgres_card_source
            .find_due(&mut *update_transaction, board_summary.id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        let changed_due = card_changes.apply_to_due(current_due)?;
        self.postgres_card_source
            .update(
                &mut *update_transaction,
                board_summary.id,
                card_id,
                card_changes,
                &changed_due,
            )
            .await?;
        match (subject, &card_changes.title) {
            (
                CardSubject::Task {
                    task_id,
                    task_group_id,
                },
                _,
            ) => {
                self.save_card_task_changes
                    .execute(
                        &mut update_transaction,
                        task_group_id,
                        task_id,
                        &task_changes_of(card_changes, &changed_due)?,
                    )
                    .await?;
            }
            (CardSubject::Group { task_group_id }, Some(group_name)) => {
                self.rename_task_group
                    .execute(&mut *update_transaction, user_id, task_group_id, group_name)
                    .await?;
            }
            _ => {}
        }
        if let Some(card_title) = &card_changes.title
            && renames_events
        {
            self.rename_tracked_events
                .execute(
                    &mut update_transaction,
                    user_id,
                    TrackedSubject::Card(card_id),
                    card_title,
                )
                .await?;
        }
        let board = self
            .build_board
            .execute(
                &mut update_transaction,
                user_id,
                board_summary,
                request_time_zone,
                now,
            )
            .await?;
        update_transaction.commit().await?;
        Ok(board)
    }
}
