use axum::Router;
use axum::routing::post;

use crate::core::state::AppState;
use crate::features::backchannel::handlers::post_backchannel;

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/auth/backchannel",
        post(post_backchannel::post_backchannel),
    )
}
