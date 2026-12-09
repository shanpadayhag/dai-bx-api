use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use crate::core::config::accounts_settings::AccountsSettings;
use crate::core::security::es256_jwt::{PublishedKey, published_key_from_jwk};
use crate::features::accounts_client::error::AccountsClientError;

const ACCOUNTS_REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const AUTHORIZATION_CODE_GRANT: &str = "authorization_code";

#[derive(Deserialize)]
struct TokenAnswer {
    id_token: String,
}

#[derive(Deserialize)]
struct KeySetAnswer {
    keys: Vec<Value>,
}

pub struct AccountsSource<'a> {
    http_client: &'a Client,
    accounts_settings: &'a AccountsSettings,
}

impl<'a> AccountsSource<'a> {
    pub fn new(http_client: &'a Client, accounts_settings: &'a AccountsSettings) -> Self {
        Self {
            http_client,
            accounts_settings,
        }
    }

    pub async fn exchange_code(
        &self,
        code: &str,
        redirect_uri: &str,
        code_verifier: &str,
    ) -> Result<String, AccountsClientError> {
        let token_response = self
            .http_client
            .post(self.accounts_settings.token_url())
            .basic_auth(
                &self.accounts_settings.client_id,
                Some(self.accounts_settings.client_secret.as_str()),
            )
            .form(&[
                ("grant_type", AUTHORIZATION_CODE_GRANT),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("code_verifier", code_verifier),
            ])
            .timeout(ACCOUNTS_REQUEST_TIMEOUT)
            .send()
            .await?;
        if !token_response.status().is_success() {
            return Err(AccountsClientError::Refused {
                status: token_response.status().as_u16(),
            });
        }
        let token_answer: TokenAnswer = token_response
            .json()
            .await
            .map_err(|_| AccountsClientError::Malformed)?;
        Ok(token_answer.id_token)
    }

    pub async fn fetch_published_keys(&self) -> Result<Vec<PublishedKey>, AccountsClientError> {
        let key_set_response = self
            .http_client
            .get(self.accounts_settings.jwks_url())
            .timeout(ACCOUNTS_REQUEST_TIMEOUT)
            .send()
            .await?;
        if !key_set_response.status().is_success() {
            return Err(AccountsClientError::Refused {
                status: key_set_response.status().as_u16(),
            });
        }
        let key_set_answer: KeySetAnswer = key_set_response
            .json()
            .await
            .map_err(|_| AccountsClientError::Malformed)?;
        Ok(key_set_answer
            .keys
            .iter()
            .filter_map(published_key_from_jwk)
            .collect())
    }
}
