use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use crate::core::error::AppError;
use crate::core::state::AppState;
use crate::features::browser_errors::entities::browser_error_report::{
    BrowserErrorReport, ScriptPosition,
};
use crate::features::sessions::entities::current_session::CurrentSession;
use crate::features::throttling::actions::allow_browser_error_report::AllowBrowserErrorReport;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostClientErrorRequest {
    pub kind: String,
    pub page: String,
    pub version: String,
    pub frames: Vec<ScriptPosition>,
}

pub async fn post_client_error(
    State(app_state): State<AppState>,
    current_session: CurrentSession,
    Json(client_error_request): Json<PostClientErrorRequest>,
) -> Result<StatusCode, AppError> {
    AllowBrowserErrorReport::new(&app_state.db_pool)
        .execute(current_session.user_id)
        .await?;
    let browser_error_report = BrowserErrorReport::parse(
        &client_error_request.kind,
        &client_error_request.page,
        &client_error_request.version,
        &client_error_request.frames,
    )?;
    tracing::warn!(
        kind = browser_error_report.kind,
        page = browser_error_report.page,
        version = browser_error_report.version,
        frames = %browser_error_report.frames_text(),
        "browser error"
    );
    Ok(StatusCode::NO_CONTENT)
}
