use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::request_time_zone::RequestTimeZone;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::responses::board_response::BoardResponse;
use crate::features::cards::actions::put_on_board::PutOnBoard;
use crate::features::cards::entities::card_item::BoardItem;
use crate::features::throttling::entities::write_session::WriteSession;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PutTaskGroupCardRequest {
    pub list_id: String,
}

pub async fn put_task_group_card(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    request_time_zone: RequestTimeZone,
    Path(task_group_id_text): Path<String>,
    Json(put_request): Json<PutTaskGroupCardRequest>,
) -> Result<Json<BoardResponse>, AppError> {
    let task_group_id = Uuid::parse_str(&task_group_id_text).map_err(|_| AppError::NotFound)?;
    let list_id = Uuid::parse_str(&put_request.list_id).map_err(|_| AppError::NotFound)?;
    let board = PutOnBoard::new(&app_state.db_pool)
        .execute(
            write_session.user_id,
            BoardItem::Group(task_group_id),
            list_id,
            &request_time_zone,
            UtcInstant::now(),
        )
        .await?;
    Ok(Json(board.into()))
}
