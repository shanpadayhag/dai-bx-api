use sqlx::PgConnection;
use uuid::Uuid;

use crate::core::request_context::RequestContext;
use crate::features::notifications::actions::record_push_device_event::{
    PushDeviceChange, RecordPushDeviceEvent,
};
use crate::features::notifications::data_sources::postgres::push_device_source::PostgresPushDeviceSource;
use crate::features::notifications::entities::push_device::PushDeviceRemovalReason;
use crate::features::notifications::error::NotificationError;

#[derive(Default)]
pub struct RemovePushDevicesWithoutSession {
    postgres_push_device_source: PostgresPushDeviceSource,
    record_push_device_event: RecordPushDeviceEvent,
}

impl RemovePushDevicesWithoutSession {
    pub fn new() -> Self {
        Self {
            postgres_push_device_source: PostgresPushDeviceSource,
            record_push_device_event: RecordPushDeviceEvent::new(),
        }
    }

    pub async fn execute(
        &self,
        connection: &mut PgConnection,
        user_id: Uuid,
        request_context: &RequestContext,
    ) -> Result<(), NotificationError> {
        let removed_device_ids = self
            .postgres_push_device_source
            .delete_without_session(&mut *connection, user_id)
            .await?;
        for removed_device_id in removed_device_ids {
            self.record_push_device_event
                .execute(
                    &mut *connection,
                    user_id,
                    removed_device_id,
                    PushDeviceChange::Removed(PushDeviceRemovalReason::SessionEnded),
                    Some(request_context),
                )
                .await?;
        }
        Ok(())
    }
}
