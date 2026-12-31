use sqlx::{PgConnection, PgPool};

use crate::core::request_context::RequestContext;
use crate::core::state::AppState;
use crate::features::accounts_client::actions::verify_accounts_token::VerifyAccountsToken;
use crate::features::accounts_client::error::AccountsClientError;
use crate::features::backchannel::data_sources::postgres::backchannel_jti_source::PostgresBackchannelJtiSource;
use crate::features::backchannel::entities::backchannel_message::{
    BackchannelInstruction, BackchannelMessage, read_backchannel_message,
};
use crate::features::backchannel::error::BackchannelError;
use crate::features::notifications::actions::remove_push_devices_without_session::RemovePushDevicesWithoutSession;
use crate::features::security_log::actions::record_security_event::RecordSecurityEvent;
use crate::features::security_log::entities::security_event::{
    NewSecurityEvent, SecurityEventDetails, SecurityEventType,
};
use crate::features::sessions::actions::revoke_accounts_sessions::RevokeAccountsSessions;
use crate::features::sessions::entities::session::RevokedReason;
use crate::features::users::actions::delete_user::DeleteUser;
use crate::features::users::actions::find_user_by_id::FindUserById;
use crate::features::users::entities::user::User;

const ERASED_BY_ACCOUNTS: &str = "accounts";

#[derive(Debug, PartialEq, Eq)]
pub enum BackchannelOutcome {
    Acted,
    AlreadyActedOn,
    Refused { reason: &'static str },
}

pub struct ActOnBackchannelMessage<'a> {
    db_pool: &'a PgPool,
    verify_accounts_token: VerifyAccountsToken<'a>,
    postgres_backchannel_jti_source: PostgresBackchannelJtiSource,
    find_user_by_id: FindUserById,
    revoke_accounts_sessions: RevokeAccountsSessions,
    remove_push_devices_without_session: RemovePushDevicesWithoutSession,
    delete_user: DeleteUser,
    record_security_event: RecordSecurityEvent,
}

impl<'a> ActOnBackchannelMessage<'a> {
    pub fn new(app_state: &'a AppState) -> Self {
        Self {
            db_pool: &app_state.db_pool,
            verify_accounts_token: VerifyAccountsToken::new(
                &app_state.http_client,
                &app_state.app_config.accounts_settings,
                &app_state.accounts_key_cache,
            ),
            postgres_backchannel_jti_source: PostgresBackchannelJtiSource,
            find_user_by_id: FindUserById::new(),
            revoke_accounts_sessions: RevokeAccountsSessions::new(),
            remove_push_devices_without_session: RemovePushDevicesWithoutSession::new(),
            delete_user: DeleteUser::new(),
            record_security_event: RecordSecurityEvent::new(),
        }
    }

    pub async fn execute(
        &self,
        logout_token: &str,
        request_context: &RequestContext,
    ) -> Result<BackchannelOutcome, BackchannelError> {
        let claims = match self.verify_accounts_token.execute(logout_token).await {
            Ok(claims) => claims,
            Err(AccountsClientError::TokenRefused(token_refusal)) => {
                return Ok(BackchannelOutcome::Refused {
                    reason: token_refusal.reason(),
                });
            }
            Err(accounts_client_error) => return Err(accounts_client_error.into()),
        };
        let backchannel_message =
            match read_backchannel_message(&claims, &self.verify_accounts_token.expectation()) {
                Ok(backchannel_message) => backchannel_message,
                Err(token_refusal) => {
                    return Ok(BackchannelOutcome::Refused {
                        reason: token_refusal.reason(),
                    });
                }
            };
        let mut backchannel_transaction = self.db_pool.begin().await?;
        let is_new_message = self
            .postgres_backchannel_jti_source
            .record_if_new(&mut *backchannel_transaction, &backchannel_message.jti)
            .await?;
        if !is_new_message {
            return Ok(BackchannelOutcome::AlreadyActedOn);
        }
        if let Some(found_user) = self
            .find_user_by_id
            .execute(&mut *backchannel_transaction, backchannel_message.user_id)
            .await?
        {
            self.act(
                &mut backchannel_transaction,
                &backchannel_message,
                &found_user,
                request_context,
            )
            .await?;
        }
        backchannel_transaction.commit().await?;
        Ok(BackchannelOutcome::Acted)
    }

    async fn act(
        &self,
        connection: &mut PgConnection,
        backchannel_message: &BackchannelMessage,
        found_user: &User,
        request_context: &RequestContext,
    ) -> Result<(), BackchannelError> {
        let (event_type, details) = match backchannel_message.instruction {
            BackchannelInstruction::SignOut { accounts_sid } => {
                let ended_count = self
                    .revoke_accounts_sessions
                    .execute(&mut *connection, found_user.id, accounts_sid)
                    .await?;
                if accounts_sid.is_none() {
                    self.remove_push_devices_without_session
                        .execute(&mut *connection, found_user.id, request_context)
                        .await?;
                }
                (
                    SecurityEventType::SessionRevoked,
                    SecurityEventDetails::default()
                        .with_text("reason", RevokedReason::EndedFromAccounts.as_str())?
                        .with_number(
                            "ended_count",
                            i64::try_from(ended_count).unwrap_or(i64::MAX),
                        )?,
                )
            }
            BackchannelInstruction::Erase => (
                SecurityEventType::AccountDeleted,
                SecurityEventDetails::default().with_text("erased_by", ERASED_BY_ACCOUNTS)?,
            ),
        };
        self.record_security_event
            .execute(
                &mut *connection,
                &NewSecurityEvent {
                    event_type,
                    subject_ref: Some(found_user.security_ref),
                    client_ip: request_context.client_ip,
                    user_agent: request_context.user_agent.clone(),
                    details,
                },
            )
            .await?;
        if backchannel_message.instruction == BackchannelInstruction::Erase {
            self.delete_user
                .execute(&mut *connection, found_user.id)
                .await?;
        }
        Ok(())
    }
}
