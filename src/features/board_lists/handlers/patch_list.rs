use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use uuid::Uuid;

use crate::core::error::AppError;
use crate::core::idle_length::{IDLE_LENGTH_HINT, IdleLength};
use crate::core::json_field::deserialize_present_field;
use crate::core::request_time_zone::RequestTimeZone;
use crate::core::state::AppState;
use crate::core::utc_instant::UtcInstant;
use crate::features::board_lists::actions::update_board_list::UpdateBoardList;
use crate::features::board_lists::entities::board_list::{ListChanges, validate_list_name};
use crate::features::boards::entities::list_entry_automation::ListEntryAutomation;
use crate::features::boards::responses::board_response::BoardResponse;
use crate::features::throttling::entities::write_session::WriteSession;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchListRequest {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_present_field")]
    pub archive_after: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_present_field")]
    pub on_enter: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_present_field")]
    pub stops_clock_on_leave: Option<bool>,
}

fn parse_archive_after(archive_after_text: Option<&str>) -> Result<Option<IdleLength>, AppError> {
    archive_after_text
        .map(|archive_after_text| {
            IdleLength::parse(archive_after_text)
                .ok_or_else(|| AppError::Validation(String::from(IDLE_LENGTH_HINT)))
        })
        .transpose()
}

fn parse_on_enter(automation_text: Option<&str>) -> Result<Option<ListEntryAutomation>, AppError> {
    automation_text
        .map(|automation_text| {
            ListEntryAutomation::parse(automation_text).ok_or_else(|| {
                AppError::Validation(String::from("onEnter is startClock, completeTasks or null"))
            })
        })
        .transpose()
}

pub async fn patch_list(
    State(app_state): State<AppState>,
    write_session: WriteSession,
    request_time_zone: RequestTimeZone,
    Path(list_id_text): Path<String>,
    Json(patch_request): Json<PatchListRequest>,
) -> Result<Json<BoardResponse>, AppError> {
    let list_id = Uuid::parse_str(&list_id_text).map_err(|_| AppError::NotFound)?;
    let list_changes = ListChanges {
        name: patch_request
            .name
            .as_deref()
            .map(validate_list_name)
            .transpose()?,
        archive_after_change: patch_request
            .archive_after
            .map(|archive_after_text| parse_archive_after(archive_after_text.as_deref()))
            .transpose()?,
        on_enter_change: patch_request
            .on_enter
            .map(|automation_text| parse_on_enter(automation_text.as_deref()))
            .transpose()?,
        stops_clock_on_leave: patch_request.stops_clock_on_leave,
    };
    let board = UpdateBoardList::new(&app_state.db_pool)
        .execute(
            write_session.user_id,
            list_id,
            list_changes,
            &request_time_zone,
            UtcInstant::now(),
        )
        .await?;
    Ok(Json(board.into()))
}
