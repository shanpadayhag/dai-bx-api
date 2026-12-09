use sqlx::PgPool;

use crate::core::config::app_config::AppConfig;
use crate::core::request_context::RequestContext;
use crate::core::security::constant_time::bytes_match;
use crate::core::state::AppState;
use crate::features::accounts_client::actions::redeem_authorization_code::{
    CodeRedemption, RedeemAuthorizationCode, RedeemedIdentity,
};
use crate::features::auth::actions::start_accounts_sign_in::callback_uri;
use crate::features::auth::error::AuthError;
use crate::features::categories::actions::create_default_categories::CreateDefaultCategories;
use crate::features::security_log::actions::record_security_event::RecordSecurityEvent;
use crate::features::security_log::entities::security_event::{
    NewSecurityEvent, SecurityEventDetails, SecurityEventType,
};
use crate::features::sessions::actions::create_session::CreateSession;
use crate::features::sessions::entities::presented_session::PresentedSession;
use crate::features::sessions::entities::session::{AccountsLink, IssuedSessionTokens};
use crate::features::sign_in_requests::actions::take_sign_in_request::{
    TakeSignInRequest, TakenRequest,
};
use crate::features::users::actions::record_accounts_user::RecordAccountsUser;
use crate::features::users::entities::user::AccountsUser;

#[derive(Default)]
pub struct CallbackParameters<'a> {
    pub code: Option<&'a str>,
    pub state: Option<&'a str>,
    pub issuer: Option<&'a str>,
    pub error: Option<&'a str>,
}

pub enum FinishedSignIn {
    SignedIn {
        session_tokens: IssuedSessionTokens,
        return_path: String,
    },
    Refused {
        reason: &'static str,
    },
}

pub struct FinishAccountsSignIn<'a> {
    db_pool: &'a PgPool,
    app_config: &'a AppConfig,
    take_sign_in_request: TakeSignInRequest<'a>,
    redeem_authorization_code: RedeemAuthorizationCode<'a>,
    record_accounts_user: RecordAccountsUser,
    create_default_categories: CreateDefaultCategories,
    create_session: CreateSession,
    record_security_event: RecordSecurityEvent,
}

impl<'a> FinishAccountsSignIn<'a> {
    pub fn new(app_state: &'a AppState) -> Self {
        Self {
            db_pool: &app_state.db_pool,
            app_config: &app_state.app_config,
            take_sign_in_request: TakeSignInRequest::new(
                &app_state.db_pool,
                &app_state.app_config.totp_keyring,
            ),
            redeem_authorization_code: RedeemAuthorizationCode::new(
                &app_state.http_client,
                &app_state.app_config.accounts_settings,
                &app_state.accounts_key_cache,
            ),
            record_accounts_user: RecordAccountsUser::new(),
            create_default_categories: CreateDefaultCategories::new(),
            create_session: CreateSession::new(),
            record_security_event: RecordSecurityEvent::new(),
        }
    }

    pub async fn execute(
        &self,
        callback_parameters: &CallbackParameters<'_>,
        presented_state: Option<&str>,
        request_context: &RequestContext,
        presented_session: &PresentedSession,
    ) -> Result<FinishedSignIn, AuthError> {
        let refused = |reason| Ok(FinishedSignIn::Refused { reason });
        let (Some(returned_state), Some(presented_state)) =
            (callback_parameters.state, presented_state)
        else {
            return refused("state_missing");
        };
        if !bytes_match(returned_state.as_bytes(), presented_state.as_bytes()) {
            return refused("state_mismatch");
        }
        let live_request = match self.take_sign_in_request.execute(returned_state).await? {
            TakenRequest::Live(live_request) => live_request,
            TakenRequest::Unknown => return refused("state_unknown_or_used"),
            TakenRequest::Expired => return refused("state_expired"),
            TakenRequest::Unreadable => return refused("verifier_unreadable"),
        };
        if callback_parameters.error.is_some() {
            return refused("accounts_returned_an_error");
        }
        if callback_parameters.issuer != Some(self.app_config.accounts_settings.issuer.as_str()) {
            return refused("wrong_issuer");
        }
        let Some(code) = callback_parameters.code else {
            return refused("code_missing");
        };
        let redeemed_identity = match self
            .redeem_authorization_code
            .execute(&CodeRedemption {
                code,
                redirect_uri: &callback_uri(self.app_config),
                code_verifier: &live_request.code_verifier,
                nonce: &live_request.nonce,
            })
            .await
        {
            Ok(redeemed_identity) => redeemed_identity,
            Err(accounts_client_error) => return refused(accounts_client_error.reason()),
        };
        let session_tokens = self
            .sign_in(&redeemed_identity, request_context, presented_session)
            .await?;
        Ok(FinishedSignIn::SignedIn {
            session_tokens,
            return_path: live_request.return_path,
        })
    }

    async fn sign_in(
        &self,
        redeemed_identity: &RedeemedIdentity,
        request_context: &RequestContext,
        presented_session: &PresentedSession,
    ) -> Result<IssuedSessionTokens, AuthError> {
        let verified_identity = &redeemed_identity.verified_identity;
        let mut sign_in_transaction = self.db_pool.begin().await?;
        let signed_in_user = self
            .record_accounts_user
            .execute(
                &mut *sign_in_transaction,
                &AccountsUser {
                    id: verified_identity.user_id,
                    name: &verified_identity.name,
                    email: &verified_identity.email,
                },
            )
            .await?;
        if signed_in_user.is_new {
            self.create_default_categories
                .execute(&mut *sign_in_transaction, signed_in_user.id)
                .await?;
        }
        let session_tokens = self
            .create_session
            .execute_linked_to_accounts(
                &mut sign_in_transaction,
                signed_in_user.id,
                request_context,
                presented_session,
                &AccountsLink {
                    accounts_sid: verified_identity.accounts_sid,
                    id_token: &redeemed_identity.id_token,
                },
            )
            .await?;
        self.record_security_event
            .execute(
                &mut *sign_in_transaction,
                &NewSecurityEvent {
                    event_type: SecurityEventType::SignInSucceeded,
                    subject_ref: Some(signed_in_user.security_ref),
                    client_ip: request_context.client_ip,
                    user_agent: request_context.user_agent.clone(),
                    details: SecurityEventDetails::default().with_text("method", "accounts")?,
                },
            )
            .await?;
        sign_in_transaction.commit().await?;
        Ok(session_tokens)
    }
}
