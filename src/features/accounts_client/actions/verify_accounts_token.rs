use std::time::{Instant, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde_json::{Map, Value};

use crate::core::config::accounts_settings::AccountsSettings;
use crate::core::security::es256_jwt::{JwtError, PublishedKey, verify_es256_jwt};
use crate::features::accounts_client::data_sources::http::accounts_source::AccountsSource;
use crate::features::accounts_client::entities::accounts_key_cache::AccountsKeyCache;
use crate::features::accounts_client::entities::id_token::{TokenExpectation, TokenRefusal};
use crate::features::accounts_client::error::AccountsClientError;

pub struct VerifyAccountsToken<'a> {
    accounts_source: AccountsSource<'a>,
    accounts_settings: &'a AccountsSettings,
    key_cache: &'a AccountsKeyCache,
}

impl<'a> VerifyAccountsToken<'a> {
    pub fn new(
        http_client: &'a Client,
        accounts_settings: &'a AccountsSettings,
        key_cache: &'a AccountsKeyCache,
    ) -> Self {
        Self {
            accounts_source: AccountsSource::new(http_client, accounts_settings),
            accounts_settings,
            key_cache,
        }
    }

    pub fn expectation(&self) -> TokenExpectation<'a> {
        TokenExpectation {
            issuer: &self.accounts_settings.issuer,
            client_id: &self.accounts_settings.client_id,
            now_unix_seconds: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|since_epoch| since_epoch.as_secs())
                .unwrap_or_default(),
        }
    }

    pub async fn execute(&self, token: &str) -> Result<Map<String, Value>, AccountsClientError> {
        let (published_keys, was_just_fetched) = match self.key_cache.fresh_keys(Instant::now()) {
            Some(published_keys) => (published_keys, false),
            None => (self.refetch_keys().await?, true),
        };
        match verify_es256_jwt(token, &published_keys) {
            Err(JwtError::UnknownKeyId)
                if !was_just_fetched && self.key_cache.may_refetch(Instant::now()) =>
            {
                let refetched_keys = self.refetch_keys().await?;
                verify_es256_jwt(token, &refetched_keys)
            }
            verification => verification,
        }
        .map_err(|jwt_error| {
            AccountsClientError::TokenRefused(TokenRefusal::BadSignature(jwt_error))
        })
    }

    async fn refetch_keys(&self) -> Result<Vec<PublishedKey>, AccountsClientError> {
        let published_keys = self.accounts_source.fetch_published_keys().await?;
        self.key_cache.store(published_keys.clone(), Instant::now());
        Ok(published_keys)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    use zeroize::Zeroizing;

    use super::*;
    use crate::core::http_client::build_http_client;
    use crate::core::security::es256_jwt::tests::test_signing_key;

    const MIN_REFETCH_AGE: Duration = Duration::from_secs(61);
    use crate::core::security::es256_jwt::{public_jwk, sign_es256_jwt};

    fn published(key_id: &str, seed_byte: u8) -> PublishedKey {
        PublishedKey {
            key_id: key_id.to_owned(),
            verifying_key: *test_signing_key(seed_byte).verifying_key(),
        }
    }

    async fn accounts_publishing_both_keys() -> MockServer {
        let accounts_server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/oauth/jwks"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "keys": [public_jwk(&published("k1", 1)), public_jwk(&published("k2", 2))],
            })))
            .mount(&accounts_server)
            .await;
        accounts_server
    }

    fn settings_for(accounts_server: &MockServer) -> AccountsSettings {
        AccountsSettings {
            issuer: accounts_server.uri(),
            client_id: String::from("daibx"),
            client_secret: Zeroizing::new(String::from("test-client-secret")),
        }
    }

    async fn key_set_fetch_count(accounts_server: &MockServer) -> usize {
        accounts_server
            .received_requests()
            .await
            .expect("request recording is on")
            .len()
    }

    #[tokio::test]
    async fn refetches_once_for_a_new_key_when_the_cached_keys_are_a_minute_old() {
        let accounts_server = accounts_publishing_both_keys().await;
        let accounts_settings = settings_for(&accounts_server);
        let key_cache = AccountsKeyCache::default();
        key_cache.store(vec![published("k1", 1)], Instant::now() - MIN_REFETCH_AGE);
        let http_client = build_http_client();
        let token = sign_es256_jwt(&test_signing_key(2), "k2", "JWT", &json!({ "sub": "a" }));

        let claims = VerifyAccountsToken::new(&http_client, &accounts_settings, &key_cache)
            .execute(&token)
            .await
            .expect("the new key should be fetched");

        assert_eq!(claims["sub"], "a");
        assert_eq!(key_set_fetch_count(&accounts_server).await, 1);
    }

    #[tokio::test]
    async fn refuses_an_unknown_key_without_fetching_when_the_keys_are_fresh() {
        let accounts_server = accounts_publishing_both_keys().await;
        let accounts_settings = settings_for(&accounts_server);
        let key_cache = AccountsKeyCache::default();
        key_cache.store(vec![published("k1", 1)], Instant::now());
        let http_client = build_http_client();
        let token = sign_es256_jwt(&test_signing_key(2), "k2", "JWT", &json!({ "sub": "a" }));

        let verification = VerifyAccountsToken::new(&http_client, &accounts_settings, &key_cache)
            .execute(&token)
            .await;

        assert!(matches!(
            verification,
            Err(AccountsClientError::TokenRefused(
                TokenRefusal::BadSignature(JwtError::UnknownKeyId)
            ))
        ));
        assert_eq!(key_set_fetch_count(&accounts_server).await, 0);
    }
}
