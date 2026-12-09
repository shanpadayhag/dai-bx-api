use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use serde::Deserialize;

use crate::core::cookie::build_host_cookie;
use crate::core::error::AppError;
use crate::core::state::AppState;
use crate::features::auth::actions::start_accounts_sign_in::StartAccountsSignIn;
use crate::features::sign_in_requests::entities::sign_in_request::{
    SIGN_IN_COOKIE_NAME, SIGN_IN_REQUEST_VALID_FOR_SECONDS,
};

#[derive(Deserialize)]
pub struct SignInStartQuery {
    pub next: Option<String>,
}

pub async fn get_sign_in_start(
    State(app_state): State<AppState>,
    Query(start_query): Query<SignInStartQuery>,
) -> Result<Response, AppError> {
    let sign_in_start = StartAccountsSignIn::new(&app_state)
        .execute(start_query.next.as_deref())
        .await?;
    Ok((
        StatusCode::FOUND,
        AppendHeaders([
            (
                header::SET_COOKIE,
                build_host_cookie(
                    SIGN_IN_COOKIE_NAME,
                    &sign_in_start.state,
                    SIGN_IN_REQUEST_VALID_FOR_SECONDS,
                ),
            ),
            (
                header::LOCATION,
                sign_in_start.authorize_location.parse().map_err(
                    |header_error: axum::http::header::InvalidHeaderValue| {
                        AppError::Internal(header_error.into())
                    },
                )?,
            ),
        ]),
    )
        .into_response())
}
