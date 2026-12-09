use axum::Json;
use axum::extract::State;

use crate::core::error::AppError;
use crate::core::state::AppState;
use crate::features::account::actions::find_account_profile::FindAccountProfile;
use crate::features::account::responses::account_response::AccountResponse;
use crate::features::sessions::entities::current_session::CurrentSession;

pub async fn get_account(
    State(app_state): State<AppState>,
    current_session: CurrentSession,
) -> Result<Json<AccountResponse>, AppError> {
    let account_profile = FindAccountProfile::new()
        .execute(&app_state.db_pool, current_session.user_id)
        .await?;
    Ok(Json(AccountResponse::new(
        account_profile,
        app_state.app_config.accounts_settings.account_url(),
    )))
}
