use reqwest::Url;
use sqlx::PgPool;

use crate::core::config::app_config::AppConfig;

use crate::core::request_context::RequestContext;
use crate::core::state::AppState;
use crate::features::auth::error::AuthError;
use crate::features::security_log::actions::record_security_event::RecordSecurityEvent;
use crate::features::security_log::entities::security_event::{
    NewSecurityEvent, SecurityEventDetails, SecurityEventType,
};
use crate::features::sessions::actions::find_accounts_id_token::FindAccountsIdToken;
use crate::features::sessions::actions::revoke_session::RevokeSession;
use crate::features::sessions::entities::current_session::CurrentSession;
use crate::features::sessions::entities::session::RevokedReason;
use crate::features::users::actions::find_user_by_id::FindUserById;

pub const POST_SIGN_OUT_PATH: &str = "/sign-in";

pub fn end_session_location(
    app_config: &AppConfig,
    id_token: Option<&str>,
) -> Result<String, AuthError> {
    let Some(id_token) = id_token else {
        return Ok(String::from(POST_SIGN_OUT_PATH));
    };
    let post_sign_out_uri = format!("{}{POST_SIGN_OUT_PATH}", app_config.app_origin);
    Ok(Url::parse_with_params(
        &app_config.accounts_settings.end_session_url(),
        [
            ("id_token_hint", id_token),
            ("post_logout_redirect_uri", post_sign_out_uri.as_str()),
        ],
    )
    .map_err(|url_error| AuthError::Internal(url_error.into()))?
    .to_string())
}

pub struct SignOut<'a> {
    db_pool: &'a PgPool,
    app_config: &'a AppConfig,
    find_accounts_id_token: FindAccountsIdToken,
    revoke_session: RevokeSession,
    find_user_by_id: FindUserById,
    record_security_event: RecordSecurityEvent,
}

impl<'a> SignOut<'a> {
    pub fn new(app_state: &'a AppState) -> Self {
        Self {
            db_pool: &app_state.db_pool,
            app_config: &app_state.app_config,
            find_accounts_id_token: FindAccountsIdToken::new(),
            revoke_session: RevokeSession::new(),
            find_user_by_id: FindUserById::new(),
            record_security_event: RecordSecurityEvent::new(),
        }
    }

    pub async fn execute(
        &self,
        current_session: CurrentSession,
        request_context: &RequestContext,
    ) -> Result<String, AuthError> {
        let mut sign_out_transaction = self.db_pool.begin().await?;
        let accounts_id_token = self
            .find_accounts_id_token
            .execute(&mut *sign_out_transaction, current_session.session_id)
            .await?;
        self.revoke_session
            .execute(
                &mut *sign_out_transaction,
                current_session.session_id,
                RevokedReason::SignedOut,
            )
            .await?;
        let signed_out_user = self
            .find_user_by_id
            .execute(&mut *sign_out_transaction, current_session.user_id)
            .await?;
        self.record_security_event
            .execute(
                &mut *sign_out_transaction,
                &NewSecurityEvent {
                    event_type: SecurityEventType::SessionRevoked,
                    subject_ref: signed_out_user.map(|found_user| found_user.security_ref),
                    client_ip: request_context.client_ip,
                    user_agent: request_context.user_agent.clone(),
                    details: SecurityEventDetails::default()
                        .with_text("reason", RevokedReason::SignedOut.as_str())?,
                },
            )
            .await?;
        sign_out_transaction.commit().await?;
        end_session_location(self.app_config, accounts_id_token.as_deref())
    }
}
