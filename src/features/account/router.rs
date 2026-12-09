use axum::Router;
use axum::routing::get;

use crate::core::state::AppState;
use crate::features::account::handlers::{
    get_account, get_account_time_tracking, patch_account, patch_account_time_tracking,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/",
            get(get_account::get_account).patch(patch_account::patch_account),
        )
        .route(
            "/time-tracking",
            get(get_account_time_tracking::get_account_time_tracking)
                .patch(patch_account_time_tracking::patch_account_time_tracking),
        )
}
