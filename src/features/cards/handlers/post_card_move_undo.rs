use axum::Json;
use axum::extract::{Path, State};
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::request_time_zone::RequestTimeZone;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::boards::responses::board_response::BoardResponse;
use crate::features::cards::actions::undo_card_move::UndoCardMove;
use crate::features::throttling::entities::write_session::WriteSession;

pub async fn post_card_move_undo(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    request_time_zone: RequestTimeZone,
    Path((card_id_text, move_id_text)): Path<(String, String)>,
) -> Result<Json<BoardResponse>, AppError> {
    let card_id = Uuid::parse_str(&card_id_text).map_err(|_| AppError::NotFound)?;
    let move_id = Uuid::parse_str(&move_id_text).map_err(|_| AppError::NotFound)?;
    let board = UndoCardMove::new(&app_state.db_pool)
        .execute(
            write_session.user_id,
            card_id,
            move_id,
            &request_time_zone,
            UtcInstant::now(),
        )
        .await?;
    Ok(Json(board.into()))
}
