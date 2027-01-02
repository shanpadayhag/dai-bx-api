use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::card_schedules::actions::list_card_schedules::ListCardSchedules;
use crate::features::card_schedules::entities::card_schedule::next_move_of;
use crate::features::cards::data_sources::postgres::card_source::PostgresCardSource;
use crate::features::cards::data_sources::postgres::card_trigger_source::PostgresCardTriggerSource;
use crate::features::cards::entities::card::CardDetail;
use crate::features::cards::error::CardError;
use crate::features::task_groups::actions::find_uncheck_cutoffs::FindUncheckCutoffs;

#[derive(Default)]
pub struct BuildCardDetail {
    find_uncheck_cutoffs: FindUncheckCutoffs,
    list_card_schedules: ListCardSchedules,
    postgres_card_source: PostgresCardSource,
    postgres_card_trigger_source: PostgresCardTriggerSource,
}

impl BuildCardDetail {
    pub fn new() -> Self {
        Self {
            find_uncheck_cutoffs: FindUncheckCutoffs::new(),
            list_card_schedules: ListCardSchedules::new(),
            postgres_card_source: PostgresCardSource,
            postgres_card_trigger_source: PostgresCardTriggerSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<CardDetail, CardError> {
        let card_with_notes = self
            .postgres_card_source
            .find_with_notes(&mut *connection, user_id, card_id)
            .await?
            .ok_or(CardError::NotFound)?;
        let mut card = card_with_notes.card;
        card.values = self
            .postgres_card_source
            .list_values(&mut *connection, card_id)
            .await?;
        let uncheck_cutoffs = self
            .find_uncheck_cutoffs
            .execute(&mut *connection, user_id, request_time_zone, now)
            .await?;
        let linked_tasks = self
            .postgres_card_source
            .list_linked_tasks(&mut *connection, card_id, &uncheck_cutoffs)
            .await?;
        let (mut step_count, mut done_step_count) = (0, 0);
        for step in linked_tasks
            .iter()
            .filter(|linked_task| linked_task.depth == 0)
        {
            step_count += 1;
            done_step_count += i64::from(step.is_done);
        }
        card.linked_task_count = step_count;
        card.done_linked_task_count = done_step_count;
        let is_task_done = card.group_id.is_some_and(|task_group_id| {
            uncheck_cutoffs.is_done(task_group_id, card_with_notes.completed_at)
        });
        card.is_done = card.kind.is_done(is_task_done, step_count, done_step_count);
        let schedules = self
            .list_card_schedules
            .execute(&mut *connection, card_id)
            .await?;
        card.next_move = next_move_of(&schedules);
        let triggers = self
            .postgres_card_trigger_source
            .list_for_card(&mut *connection, card_id)
            .await?;
        Ok(CardDetail {
            card,
            notes: card_with_notes.notes,
            linked_tasks,
            tracked_event_count: card_with_notes.tracked_event_count,
            schedules,
            triggers,
            archive: card_with_notes.archive,
        })
    }
}
