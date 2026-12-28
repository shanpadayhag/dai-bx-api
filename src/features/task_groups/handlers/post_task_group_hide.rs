use axum::Json;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::request_time_zone::RequestTimeZone;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::task_groups::actions::hide_task_group::HideTaskGroup;
use crate::features::task_groups::responses::task_group_response::TaskGroupResponse;
use crate::features::throttling::entities::write_session::WriteSession;

pub async fn post_task_group_hide(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    request_time_zone: RequestTimeZone,
    Path(task_group_id_text): Path<String>,
) -> Result<Json<TaskGroupResponse>, AppError> {
    let task_group_id = Uuid::parse_str(&task_group_id_text).map_err(|_| AppError::NotFound)?;
    let task_group = HideTaskGroup::new(&app_state.db_pool)
        .execute(
            write_session.user_id,
            task_group_id,
            &request_time_zone,
            UtcInstant::now(),
        )
        .await?;
    Ok(Json(task_group.into()))
}
