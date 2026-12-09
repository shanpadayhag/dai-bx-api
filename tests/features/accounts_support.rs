use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::Body;
use axum::http::{Response, StatusCode, header};
use daibx_api::core::config::app_config::AppConfig;
use daibx_api::core::security::es256_jwt::{PublishedKey, public_jwk, sign_es256_jwt};
use p256::ecdsa::SigningKey;
use reqwest::Url;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::{
    build_test_app_with, find_set_cookie, get, get_with_cookies, session_cookie_header,
    set_cookie_headers, test_app_config,
};

pub const ACCOUNTS_KEY_ID: &str = "k1";
pub const SIGN_IN_COOKIE_NAME: &str = "__Host-daibx_sign_in";
pub const SIGN_IN_FAILED_LOCATION: &str = "/sign-in?error=sign_in_failed";
pub const ID_TOKEN_VALID_FOR_SECONDS: u64 = 300;
pub const LOGOUT_TOKEN_VALID_FOR_SECONDS: u64 = 120;
pub const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";

pub struct FakeAccounts {
    pub server: MockServer,
    signing_key: SigningKey,
}

#[derive(Clone)]
pub struct AccountsPerson {
    pub user_id: Uuid,
    pub accounts_sid: Uuid,
    pub name: String,
    pub email: String,
}

pub struct StartedSignIn {
    pub state: String,
    pub nonce: String,
    pub code_challenge: String,
    pub sign_in_cookie: String,
    pub authorize_location: Url,
}

impl AccountsPerson {
    pub fn new() -> Self {
        Self {
            user_id: Uuid::now_v7(),
            accounts_sid: Uuid::now_v7(),
            name: String::from("Ada Lovelace"),
            email: format!("{}@accounts.test", Uuid::new_v4()),
        }
    }
}

pub fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs()
}

impl FakeAccounts {
    pub async fn start() -> Self {
        let fake_accounts = Self {
            server: MockServer::start().await,
            signing_key: SigningKey::from_slice(&[7; 32])
                .expect("a constant scalar is a valid key"),
        };
        Mock::given(method("GET"))
            .and(path("/oauth/jwks"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "keys": [public_jwk(&fake_accounts.published_key())],
            })))
            .mount(&fake_accounts.server)
            .await;
        fake_accounts
    }

    pub fn issuer(&self) -> String {
        self.server.uri()
    }

    pub fn app_config(&self) -> AppConfig {
        let mut app_config = test_app_config();
        app_config.accounts_settings.issuer = self.issuer();
        app_config
    }

    pub fn published_key(&self) -> PublishedKey {
        PublishedKey {
            key_id: String::from(ACCOUNTS_KEY_ID),
            verifying_key: *self.signing_key.verifying_key(),
        }
    }

    pub fn sign(&self, token_type: &str, claims: &Value) -> String {
        sign_es256_jwt(&self.signing_key, ACCOUNTS_KEY_ID, token_type, claims)
    }

    pub fn id_token_claims(&self, accounts_person: &AccountsPerson, nonce: &str) -> Value {
        let issued_at = now_unix_seconds();
        json!({
            "iss": self.issuer(),
            "sub": accounts_person.user_id.to_string(),
            "aud": "daibx",
            "azp": "daibx",
            "iat": issued_at,
            "exp": issued_at + ID_TOKEN_VALID_FOR_SECONDS,
            "auth_time": issued_at,
            "nonce": nonce,
            "sid": accounts_person.accounts_sid.to_string(),
            "name": accounts_person.name,
            "email": accounts_person.email,
            "email_verified": true,
        })
    }

    pub fn logout_token(
        &self,
        accounts_person: &AccountsPerson,
        jti: &str,
        event_name: &str,
        accounts_sid: Option<Uuid>,
    ) -> String {
        let issued_at = now_unix_seconds();
        let mut claims = json!({
            "iss": self.issuer(),
            "aud": "daibx",
            "iat": issued_at,
            "exp": issued_at + LOGOUT_TOKEN_VALID_FOR_SECONDS,
            "jti": jti,
            "sub": accounts_person.user_id.to_string(),
            "events": { event_name: {} },
        });
        if let Some(accounts_sid) = accounts_sid {
            claims["sid"] = json!(accounts_sid.to_string());
        }
        self.sign("logout+jwt", &claims)
    }

    pub fn erase_event(&self) -> String {
        format!("{}/events/account-erased", self.issuer())
    }

    pub async fn answer_code_with(&self, id_token: &str) {
        Mock::given(method("POST"))
            .and(path("/oauth/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id_token": id_token,
                "token_type": "Bearer",
                "expires_in": ID_TOKEN_VALID_FOR_SECONDS,
            })))
            .mount(&self.server)
            .await;
    }

    pub async fn token_request_form(&self) -> Vec<(String, String)> {
        let received_requests = self
            .server
            .received_requests()
            .await
            .expect("request recording is on");
        let token_request = received_requests
            .iter()
            .find(|received_request| received_request.url.path() == "/oauth/token")
            .expect("the code should have been swapped");
        url::form_urlencoded::parse(&token_request.body)
            .into_owned()
            .collect()
    }
}

pub async fn start_sign_in(test_app: Router, next_path: &str) -> StartedSignIn {
    let start_response = get(
        test_app,
        &format!("/auth/sign-in/start?next={}", urlencode(next_path)),
    )
    .await;
    assert_eq!(start_response.status(), StatusCode::FOUND);
    let authorize_location = Url::parse(
        start_response.headers()[header::LOCATION]
            .to_str()
            .expect("the location is text"),
    )
    .expect("the location is a URL");
    let query_value = |parameter_name: &str| {
        authorize_location
            .query_pairs()
            .find(|(pair_name, _)| pair_name == parameter_name)
            .map(|(_, pair_value)| pair_value.into_owned())
            .unwrap_or_else(|| panic!("the authorize URL should carry {parameter_name}"))
    };
    let sign_in_set_cookie =
        find_set_cookie(&set_cookie_headers(&start_response), SIGN_IN_COOKIE_NAME);
    StartedSignIn {
        state: query_value("state"),
        nonce: query_value("nonce"),
        code_challenge: query_value("code_challenge"),
        sign_in_cookie: sign_in_set_cookie
            .split(';')
            .next()
            .expect("a cookie pair")
            .to_owned(),
        authorize_location,
    }
}

pub async fn call_back(
    test_app: Router,
    callback_query: &str,
    cookie_header: &str,
) -> Response<Body> {
    get_with_cookies(
        test_app,
        &format!("/auth/callback?{callback_query}"),
        cookie_header,
    )
    .await
}

pub fn callback_query(started_sign_in: &StartedSignIn, issuer: &str) -> String {
    format!(
        "code=the-code&state={}&iss={}",
        started_sign_in.state,
        urlencode(issuer)
    )
}

pub fn location_of(response: &Response<Body>) -> &str {
    response.headers()[header::LOCATION]
        .to_str()
        .expect("the location is text")
}

pub fn urlencode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

pub struct FinishedSignIn {
    pub session_cookies: String,
    pub location: String,
}

pub async fn sign_in_through_accounts(
    db_pool: &PgPool,
    fake_accounts: &FakeAccounts,
    accounts_person: &AccountsPerson,
    next_path: &str,
) -> FinishedSignIn {
    let app_config = fake_accounts.app_config();
    let started_sign_in = start_sign_in(
        build_test_app_with(db_pool.clone(), app_config.clone()),
        next_path,
    )
    .await;
    fake_accounts
        .answer_code_with(&fake_accounts.sign(
            "JWT",
            &fake_accounts.id_token_claims(accounts_person, &started_sign_in.nonce),
        ))
        .await;
    let callback_response = call_back(
        build_test_app_with(db_pool.clone(), app_config),
        &callback_query(&started_sign_in, &fake_accounts.issuer()),
        &started_sign_in.sign_in_cookie,
    )
    .await;
    assert_eq!(callback_response.status(), StatusCode::FOUND);
    FinishedSignIn {
        session_cookies: session_cookie_header(&set_cookie_headers(&callback_response)),
        location: location_of(&callback_response).to_owned(),
    }
}
