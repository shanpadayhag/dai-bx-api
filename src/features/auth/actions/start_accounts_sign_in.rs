use reqwest::Url;
use zeroize::Zeroizing;

use crate::core::config::app_config::AppConfig;
use crate::core::state::AppState;
use crate::features::auth::error::AuthError;
use crate::features::sign_in_requests::actions::start_sign_in_request::StartSignInRequest;

pub const CALLBACK_PATH: &str = "/backend/auth/callback";
const OPENID_SCOPE: &str = "openid";
const CODE_RESPONSE_TYPE: &str = "code";
const SHA256_CHALLENGE_METHOD: &str = "S256";

pub struct AccountsSignInStart {
    pub state: Zeroizing<String>,
    pub authorize_location: String,
}

pub fn callback_uri(app_config: &AppConfig) -> String {
    format!("{}{CALLBACK_PATH}", app_config.app_origin)
}

pub struct StartAccountsSignIn<'a> {
    app_config: &'a AppConfig,
    start_sign_in_request: StartSignInRequest<'a>,
}

impl<'a> StartAccountsSignIn<'a> {
    pub fn new(app_state: &'a AppState) -> Self {
        Self {
            app_config: &app_state.app_config,
            start_sign_in_request: StartSignInRequest::new(
                &app_state.db_pool,
                &app_state.app_config.totp_keyring,
            ),
        }
    }

    pub async fn execute(
        &self,
        requested_return_path: Option<&str>,
    ) -> Result<AccountsSignInStart, AuthError> {
        let started_request = self
            .start_sign_in_request
            .execute(requested_return_path)
            .await?;
        let accounts_settings = &self.app_config.accounts_settings;
        let authorize_location = Url::parse_with_params(
            &accounts_settings.authorize_url(),
            [
                ("client_id", accounts_settings.client_id.as_str()),
                ("redirect_uri", callback_uri(self.app_config).as_str()),
                ("response_type", CODE_RESPONSE_TYPE),
                ("scope", OPENID_SCOPE),
                ("state", started_request.state.as_str()),
                ("nonce", started_request.nonce.as_str()),
                ("code_challenge", started_request.code_challenge.as_str()),
                ("code_challenge_method", SHA256_CHALLENGE_METHOD),
            ],
        )
        .map_err(|url_error| AuthError::Internal(url_error.into()))?
        .to_string();
        Ok(AccountsSignInStart {
            state: started_request.state,
            authorize_location,
        })
    }
}
