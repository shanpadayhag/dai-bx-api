use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::request_time_zone::RequestTimeZone;
use crate::core::utc_instant::UtcInstant;
use crate::features::activity::actions::record_activity::RecordActivity;
use crate::features::activity::entities::activity_entry::{
    ActivityDetails, ActivitySubject, NewActivityEntry, TrackedSubject as ActivityTrackedSubject,
};
use crate::features::calendar_events::actions::open_running_event::OpenRunningEvent;
use crate::features::calendar_events::entities::calendar_event::{
    NewRunningEvent, RunningItem, TrackedSubject,
};
use crate::features::cards::actions::fire_card_trigger::FireCardTrigger;
use crate::features::cards::entities::card_trigger::TriggerEvent;
use crate::features::tasks::actions::find_trackable_task::FindTrackableTask;
use crate::features::tasks::actions::lock_group_of_task::LockGroupOfTask;
use crate::features::tracking::error::TrackingError;

#[derive(Default)]
pub struct StartTaskInTransaction {
    lock_group_of_task: LockGroupOfTask,
    find_trackable_task: FindTrackableTask,
    open_running_event: OpenRunningEvent,
    record_activity: RecordActivity,
    fire_card_trigger: FireCardTrigger,
}

impl StartTaskInTransaction {
    pub fn new() -> Self {
        Self {
            lock_group_of_task: LockGroupOfTask::new(),
            find_trackable_task: FindTrackableTask::new(),
            open_running_event: OpenRunningEvent::new(),
            record_activity: RecordActivity::new(),
            fire_card_trigger: FireCardTrigger::new(),
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        task_id: Uuid,
        request_time_zone: &RequestTimeZone,
        now: UtcInstant,
    ) -> Result<RunningItem, TrackingError> {
        self.lock_group_of_task
            .execute(&mut *connection, user_id, task_id)
            .await?;
        let trackable_task = self
            .find_trackable_task
            .execute(&mut *connection, user_id, task_id, request_time_zone, now)
            .await?;
        if !trackable_task.can_start() {
            return Err(TrackingError::Invalid(String::from(
                "only an open top-level task can start",
            )));
        }
        let running_item = self
            .open_running_event
            .execute(
                &mut *connection,
                &NewRunningEvent {
                    id: Uuid::now_v7(),
                    user_id,
                    title: trackable_task.name.clone(),
                    subject: TrackedSubject::Task(task_id),
                },
            )
            .await?;
        self.record_activity
            .execute(
                &mut *connection,
                NewActivityEntry {
                    user_id,
                    occurred_at: now,
                    subject: ActivitySubject::Task(task_id),
                    details: ActivityDetails::Started {
                        subject: ActivityTrackedSubject::Task,
                        event_id: running_item.event.id.to_string(),
                    },
                },
            )
            .await?;
        for card_id in trackable_task.card_ids {
            self.fire_card_trigger
                .execute(
                    &mut *connection,
                    user_id,
                    card_id,
                    TriggerEvent::Started,
                    Some(&trackable_task.name),
                    now,
                )
                .await?;
        }
        Ok(running_item)
    }
}
