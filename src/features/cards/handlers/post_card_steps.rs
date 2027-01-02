use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::request_time_zone::RequestTimeZone;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::cards::actions::add_step::AddStep;
use crate::features::cards::responses::card_detail_response::CardDetailResponse;
use crate::features::tasks::entities::task::validate_task_name;
use crate::features::throttling::entities::write_session::WriteSession;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostCardStepsRequest {
    pub name: String,
}

pub async fn post_card_steps(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    request_time_zone: RequestTimeZone,
    Path(card_id_text): Path<String>,
    Json(post_request): Json<PostCardStepsRequest>,
) -> Result<(StatusCode, Json<CardDetailResponse>), AppError> {
    let card_id = Uuid::parse_str(&card_id_text).map_err(|_| AppError::NotFound)?;
    let step_name = validate_task_name(&post_request.name)?;
    let card_detail = AddStep::new(&app_state.db_pool)
        .execute(
            write_session.user_id,
            card_id,
            &step_name,
            &request_time_zone,
            UtcInstant::now(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(card_detail.into())))
}
