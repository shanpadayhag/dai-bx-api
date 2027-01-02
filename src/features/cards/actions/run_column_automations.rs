use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::activity::actions::record_activity::RecordActivity;
use crate::features::activity::entities::activity_entry::{
    ActivityDetails, ActivitySubject, NewActivityEntry, TrackedSubject,
};
use crate::features::boards::entities::list_entry_automation::ListEntryAutomation;
use crate::features::calendar_events::actions::close_card_work::CloseCardWork;
use crate::features::calendar_events::actions::open_card_work::OpenCardWork;
use crate::features::calendar_events::entities::calendar_event::{
    StoppedEvent, TrackedSubject as EventSubject,
};
use crate::features::cards::data_sources::postgres::card_crossing_source::PostgresCardCrossingSource;
use crate::features::cards::entities::card_crossing::{CardCrossing, CrossedLists};
use crate::features::cards::entities::card_move::AutomationScope;
use crate::features::cards::entities::move_effects::MoveEffects;
use crate::features::cards::error::CardError;
use crate::features::tasks::actions::complete_card_tasks::CompleteCardTasks;
use crate::features::tasks::actions::find_trackable_task::FindTrackableTask;

#[derive(Default)]
pub struct RunColumnAutomations {
    close_card_work: CloseCardWork,
    open_card_work: OpenCardWork,
    complete_card_tasks: CompleteCardTasks,
    find_trackable_task: FindTrackableTask,
    record_activity: RecordActivity,
    postgres_card_crossing_source: PostgresCardCrossingSource,
}

impl RunColumnAutomations {
    pub fn new() -> Self {
        Self {
            close_card_work: CloseCardWork::new(),
            open_card_work: OpenCardWork::new(),
            complete_card_tasks: CompleteCardTasks::new(),
            find_trackable_task: FindTrackableTask::new(),
            record_activity: RecordActivity::new(),
            postgres_card_crossing_source: PostgresCardCrossingSource,
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        card_crossing: CardCrossing<'_>,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Option<MoveEffects>, CardError> {
        let automation_scope = card_crossing.reason.automation_scope();
        let Some(locked_group_ids) = card_crossing
            .locked_group_ids
            .filter(|_| automation_scope != AutomationScope::Nothing)
        else {
            return Ok(None);
        };
        let Some(crossed_lists) = self
            .postgres_card_crossing_source
            .find_crossed_lists(&mut *connection, card_crossing)
            .await?
        else {
            return Ok(None);
        };
        let CardCrossing { card_id, .. } = card_crossing;
        let user_id = crossed_lists.user_id;
        let is_everything = automation_scope == AutomationScope::Everything;
        let mut move_effects = MoveEffects::none_from(card_crossing.from_place);
        if crossed_lists.stops_clock_on_leave
            || crossed_lists.on_enter == Some(ListEntryAutomation::CompleteTasks)
        {
            move_effects.stopped_events = self
                .stop_clocks(&mut *connection, user_id, card_id, locked_group_ids, now)
                .await?;
        }
        match crossed_lists.on_enter {
            Some(ListEntryAutomation::CompleteTasks) if is_everything => {
                move_effects.completed_task_ids = self
                    .complete_tasks(
                        &mut *connection,
                        user_id,
                        card_id,
                        locked_group_ids,
                        request_time_zone,
                        now,
                    )
                    .await?;
            }
            Some(ListEntryAutomation::StartClock) if is_everything => {
                move_effects.started_event_id = self
                    .start_clock(
                        &mut *connection,
                        user_id,
                        card_id,
                        &crossed_lists,
                        request_time_zone,
                        now,
                    )
                    .await?;
            }
            _ => {}
        }
        Ok(move_effects.into_happened())
    }

    async fn stop_clocks(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        locked_group_ids: &[Uuid],
        now: UtcInstant,
    ) -> Result<Vec<StoppedEvent>, CardError> {
        let closed_events = self
            .close_card_work
            .execute(&mut *connection, user_id, card_id, locked_group_ids)
            .await?;
        let finished_entries = closed_events
            .iter()
            .map(|closed_event| {
                let (activity_subject, tracked_subject) = closed_event.activity_subject();
                NewActivityEntry {
                    user_id,
                    occurred_at: now,
                    subject: activity_subject,
                    details: ActivityDetails::finished(
                        tracked_subject,
                        closed_event.id,
                        closed_event.starts_at,
                        closed_event.ends_at,
                        now,
                        false,
                    ),
                }
            })
            .collect();
        self.record_activity
            .execute_all(&mut *connection, finished_entries)
            .await?;
        Ok(closed_events.iter().map(StoppedEvent::from).collect())
    }

    async fn complete_tasks(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        locked_group_ids: &[Uuid],
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Vec<Uuid>, CardError> {
        let completed_tasks = self
            .complete_card_tasks
            .execute(
                &mut *connection,
                user_id,
                card_id,
                locked_group_ids,
                request_time_zone,
                now,
            )
            .await?;
        let completed_entries = completed_tasks
            .iter()
            .filter(|task| task.is_linked)
            .map(|linked_task| NewActivityEntry {
                user_id,
                occurred_at: now,
                subject: ActivitySubject::Task(linked_task.id),
                details: ActivityDetails::TaskCompleted {
                    is_subtask: linked_task.is_subtask,
                },
            })
            .collect();
        self.record_activity
            .execute_all(&mut *connection, completed_entries)
            .await?;
        Ok(completed_tasks
            .into_iter()
            .map(|completed_task| completed_task.id)
            .collect())
    }

    async fn start_clock(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        card_id: Uuid,
        crossed_lists: &CrossedLists,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<Option<Uuid>, CardError> {
        let (event_subject, activity_subject, activity_kind) = match crossed_lists.task_id {
            None => (
                EventSubject::Card(card_id),
                ActivitySubject::Card(card_id),
                TrackedSubject::Card,
            ),
            Some(task_id) => {
                let trackable_task = self
                    .find_trackable_task
                    .execute(&mut *connection, user_id, task_id, request_time_zone, now)
                    .await?;
                if !trackable_task.can_start() {
                    return Ok(None);
                }
                (
                    EventSubject::Task(task_id),
                    ActivitySubject::Task(task_id),
                    TrackedSubject::Task,
                )
            }
        };
        let started_event_id = self
            .open_card_work
            .execute(
                &mut *connection,
                user_id,
                card_id,
                event_subject,
                crossed_lists.card_title.clone(),
            )
            .await?;
        if let Some(started_event_id) = started_event_id {
            self.record_activity
                .execute(
                    &mut *connection,
                    NewActivityEntry {
                        user_id,
                        occurred_at: now,
                        subject: activity_subject,
                        details: ActivityDetails::Started {
                            subject: activity_kind,
                            event_id: started_event_id.to_string(),
                        },
                    },
                )
                .await?;
        }
        Ok(started_event_id)
    }
}
