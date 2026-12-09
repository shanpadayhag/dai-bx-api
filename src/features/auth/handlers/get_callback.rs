use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use serde::Deserialize;

use crate::core::cookie::{build_expired_host_cookie, read_cookie};
use crate::core::request_context::RequestContext;
use crate::core::state::AppState;
use crate::features::auth::actions::finish_accounts_sign_in::{
    CallbackParameters, FinishAccountsSignIn, FinishedSignIn,
};
use crate::features::sessions::entities::presented_session::PresentedSession;
use crate::features::sign_in_requests::entities::sign_in_request::SIGN_IN_COOKIE_NAME;

pub const SIGN_IN_FAILED_LOCATION: &str = "/sign-in?error=sign_in_failed";

#[derive(Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub iss: Option<String>,
    pub error: Option<String>,
}

pub async fn get_callback(
    State(app_state): State<AppState>,
    Query(callback_query): Query<CallbackQuery>,
    request_context: RequestContext,
    presented_session: PresentedSession,
    request_headers: HeaderMap,
) -> Response {
    let finished_sign_in = FinishAccountsSignIn::new(&app_state)
        .execute(
            &CallbackParameters {
                code: callback_query.code.as_deref(),
                state: callback_query.state.as_deref(),
                issuer: callback_query.iss.as_deref(),
                error: callback_query.error.as_deref(),
            },
            read_cookie(&request_headers, SIGN_IN_COOKIE_NAME),
            &request_context,
            &presented_session,
        )
        .await;
    let expired_sign_in_cookie = build_expired_host_cookie(SIGN_IN_COOKIE_NAME);
    match finished_sign_in {
        Ok(FinishedSignIn::SignedIn {
            session_tokens,
            return_path,
        }) => {
            let [access_cookie, refresh_cookie] = session_tokens.to_set_cookie_values();
            let Ok(return_location) = HeaderValue::from_str(&return_path) else {
                return sign_in_failed(expired_sign_in_cookie);
            };
            (
                StatusCode::FOUND,
                AppendHeaders([
                    (header::SET_COOKIE, access_cookie),
                    (header::SET_COOKIE, refresh_cookie),
                    (header::SET_COOKIE, expired_sign_in_cookie),
                    (header::LOCATION, return_location),
                ]),
            )
                .into_response()
        }
        Ok(FinishedSignIn::Refused { reason }) => {
            tracing::warn!(reason, "accounts sign-in refused");
            sign_in_failed(expired_sign_in_cookie)
        }
        Err(auth_error) => {
            tracing::error!(error = %auth_error, "accounts sign-in failed");
            sign_in_failed(expired_sign_in_cookie)
        }
    }
}

fn sign_in_failed(expired_sign_in_cookie: HeaderValue) -> Response {
    (
        StatusCode::FOUND,
        AppendHeaders([
            (header::SET_COOKIE, expired_sign_in_cookie),
            (
                header::LOCATION,
                HeaderValue::from_static(SIGN_IN_FAILED_LOCATION),
            ),
        ]),
    )
        .into_response()
}
