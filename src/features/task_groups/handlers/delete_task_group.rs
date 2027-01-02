use axum::Json;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::task_groups::actions::delete_task_group::DeleteTaskGroup;
use crate::features::task_groups::responses::deleted_response::DeletedResponse;
use crate::features::throttling::entities::write_session::WriteSession;

pub async fn delete_task_group(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    Path(task_group_id_text): Path<String>,
) -> Result<Json<DeletedResponse>, AppError> {
    let task_group_id = Uuid::parse_str(&task_group_id_text).map_err(|_| AppError::NotFound)?;
    DeleteTaskGroup::new(&app_state.db_pool)
        .execute(write_session.user_id, task_group_id, UtcInstant::now())
        .await?;
    Ok(Json(DeletedResponse::deleted()))
}
