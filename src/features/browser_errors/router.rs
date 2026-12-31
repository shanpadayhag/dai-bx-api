use axum::Router;
use axum::routing::post;

use crate::core::state::AppState;
use crate::features::browser_errors::handlers::post_client_error;

pub fn router() -> Router<AppState> {
    Router::new().route("/client-errors", post(post_client_error::post_client_error))
}
