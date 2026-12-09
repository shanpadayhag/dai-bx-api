use axum::Router;
use axum::routing::{get, post};

use crate::core::state::AppState;
use crate::features::auth::handlers::{
    get_callback, get_session, get_sign_in_start, post_refresh, post_sign_out,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/refresh", post(post_refresh::post_refresh))
        .route("/sign-out", post(post_sign_out::post_sign_out))
        .route("/session", get(get_session::get_session))
        .route("/sign-in/start", get(get_sign_in_start::get_sign_in_start))
        .route("/callback", get(get_callback::get_callback))
}
