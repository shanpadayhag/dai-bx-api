use axum::Form;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Deserialize;

use crate::core::error::AppError;
use crate::core::request_context::RequestContext;
use crate::core::state::AppState;
use crate::features::backchannel::actions::act_on_backchannel_message::{
    ActOnBackchannelMessage, BackchannelOutcome,
};

#[derive(Deserialize)]
pub struct BackchannelForm {
    pub logout_token: Option<String>,
}

pub async fn post_backchannel(
    State(app_state): State<AppState>,
    request_context: RequestContext,
    Form(backchannel_form): Form<BackchannelForm>,
) -> Result<StatusCode, AppError> {
    let Some(logout_token) = backchannel_form.logout_token else {
        tracing::warn!(reason = "token_missing", "back-channel message refused");
        return Ok(StatusCode::BAD_REQUEST);
    };
    match ActOnBackchannelMessage::new(&app_state)
        .execute(&logout_token, &request_context)
        .await?
    {
        BackchannelOutcome::Acted | BackchannelOutcome::AlreadyActedOn => Ok(StatusCode::OK),
        BackchannelOutcome::Refused { reason } => {
            tracing::warn!(reason, "back-channel message refused");
            Ok(StatusCode::BAD_REQUEST)
        }
    }
}
