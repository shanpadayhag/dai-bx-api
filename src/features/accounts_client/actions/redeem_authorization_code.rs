use reqwest::Client;
use zeroize::Zeroizing;

use crate::core::config::accounts_settings::AccountsSettings;
use crate::features::accounts_client::actions::verify_accounts_token::VerifyAccountsToken;
use crate::features::accounts_client::data_sources::http::accounts_source::AccountsSource;
use crate::features::accounts_client::entities::accounts_key_cache::AccountsKeyCache;
use crate::features::accounts_client::entities::id_token::{
    VerifiedIdentity, check_id_token_claims,
};
use crate::features::accounts_client::error::AccountsClientError;

pub struct CodeRedemption<'a> {
    pub code: &'a str,
    pub redirect_uri: &'a str,
    pub code_verifier: &'a str,
    pub nonce: &'a str,
}

pub struct RedeemedIdentity {
    pub verified_identity: VerifiedIdentity,
    pub id_token: Zeroizing<String>,
}

pub struct RedeemAuthorizationCode<'a> {
    accounts_source: AccountsSource<'a>,
    verify_accounts_token: VerifyAccountsToken<'a>,
}

impl<'a> RedeemAuthorizationCode<'a> {
    pub fn new(
        http_client: &'a Client,
        accounts_settings: &'a AccountsSettings,
        key_cache: &'a AccountsKeyCache,
    ) -> Self {
        Self {
            accounts_source: AccountsSource::new(http_client, accounts_settings),
            verify_accounts_token: VerifyAccountsToken::new(
                http_client,
                accounts_settings,
                key_cache,
            ),
        }
    }

    pub async fn execute(
        &self,
        code_redemption: &CodeRedemption<'_>,
    ) -> Result<RedeemedIdentity, AccountsClientError> {
        let id_token = Zeroizing::new(
            self.accounts_source
                .exchange_code(
                    code_redemption.code,
                    code_redemption.redirect_uri,
                    code_redemption.code_verifier,
                )
                .await?,
        );
        let claims = self.verify_accounts_token.execute(&id_token).await?;
        let verified_identity = check_id_token_claims(
            &claims,
            &self.verify_accounts_token.expectation(),
            code_redemption.nonce,
        )
        .map_err(AccountsClientError::TokenRefused)?;
        Ok(RedeemedIdentity {
            verified_identity,
            id_token,
        })
    }
}
