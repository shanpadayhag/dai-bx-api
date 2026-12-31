use std::io::{self, Write};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderValue, Method, Request, Response, header};
use daibx_api::app;
use daibx_api::core::config::app_config::{AllowedOrigin, AppConfig};
use daibx_api::core::config::origin_secret::OriginSecret;
use daibx_api::core::config::vapid_settings::VapidSettings;
use daibx_api::core::http_client::build_http_client;
use daibx_api::core::logging::build_json_log_subscriber;
use daibx_api::core::security::totp_secret_cipher::TotpKeyring;
use daibx_api::core::state::AppState;
use daibx_api::features::accounts_client::entities::accounts_key_cache::AccountsKeyCache;
use daibx_api::features::security_log::actions::list_security_events_for_subject::ListSecurityEventsForSubject;
use daibx_api::features::security_log::entities::security_event::SecurityEventType;
use serde_json::json;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use uuid::Uuid;

use crate::accounts_support::{AccountsPerson, FakeAccounts, sign_in_through_accounts};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const PRODUCTION_POOL_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(2);

pub const LISTED_APP_ORIGIN: &str = "http://localhost:3000";
pub const PREVIEW_APP_ORIGIN: &str = "https://dai-bx-web-abc123-shans-projects-a71057cb.vercel.app";
pub const ORIGIN_SECRET_HEADER: &str = "x-daibx-origin-secret";
pub const TEST_ORIGIN_SECRET: &str = "test-origin-secret-of-at-least-32-characters";
const TEST_TOTP_KEYS: &str = "v1:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";

pub const TEST_VAPID_PRIVATE_KEY: &str = "RS0WdYWWo1HajXg3NZR1olzCf31i-ZBGDkFyCs7j1jw";

pub fn test_app_config() -> AppConfig {
    AppConfig {
        database_url: String::from("postgres://unused-in-tests"),
        allowed_app_origins: vec![
            AllowedOrigin::parse(LISTED_APP_ORIGIN).expect("listed origin should parse"),
            AllowedOrigin::parse("https://dai-bx-web-*-shans-projects-a71057cb.vercel.app")
                .expect("preview origin pattern should parse"),
        ],
        totp_keyring: TotpKeyring::parse(TEST_TOTP_KEYS, "v1")
            .expect("test TOTP keyring should parse"),
        app_origin: String::from(LISTED_APP_ORIGIN),
        origin_secret: OriginSecret::new(String::from(TEST_ORIGIN_SECRET))
            .expect("the test secret is long enough"),
        accounts_settings: daibx_api::core::config::accounts_settings::AccountsSettings {
            issuer: String::from("http://127.0.0.1:9"),
            client_id: String::from("daibx"),
            client_secret: zeroize::Zeroizing::new(String::from("test-client-secret")),
        },
        vapid_settings: VapidSettings::from_private_key(
            TEST_VAPID_PRIVATE_KEY,
            String::from("https://dai-bx.vercel.app"),
        )
        .expect("the test VAPID key should parse"),
    }
}

pub fn build_test_app(db_pool: PgPool) -> Router {
    build_test_app_with(db_pool, test_app_config())
}

pub fn build_test_app_with(db_pool: PgPool, app_config: AppConfig) -> Router {
    app(AppState {
        db_pool: production_sized_pool(&db_pool),
        app_config: Arc::new(app_config),
        http_client: build_http_client(),
        accounts_key_cache: AccountsKeyCache::default(),
    })
}

pub fn production_sized_pool(db_pool: &PgPool) -> PgPool {
    if db_pool.is_closed() {
        return db_pool.clone();
    }
    PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(PRODUCTION_POOL_ACQUIRE_TIMEOUT)
        .after_connect(|app_connection, _connection_metadata| {
            Box::pin(async move {
                sqlx::query("SET ROLE daibx_app")
                    .execute(&mut *app_connection)
                    .await?;
                Ok(())
            })
        })
        .connect_lazy_with((*db_pool.connect_options()).clone())
}

#[derive(Clone, Default)]
pub struct CapturedLogs(Arc<Mutex<Vec<u8>>>);

impl CapturedLogs {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("the log buffer").clone())
            .expect("logs should be UTF-8")
    }

    pub fn lines(&self) -> Vec<serde_json::Value> {
        self.text()
            .lines()
            .map(|log_line| serde_json::from_str(log_line).expect("each line should be JSON"))
            .collect()
    }

    pub fn request_lines(&self) -> Vec<serde_json::Value> {
        self.lines()
            .into_iter()
            .filter(|log_line| log_line["duration_ms"].is_u64())
            .collect()
    }
}

impl Write for CapturedLogs {
    fn write(&mut self, log_bytes: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .expect("the log buffer")
            .extend_from_slice(log_bytes);
        Ok(log_bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'writer> MakeWriter<'writer> for CapturedLogs {
    type Writer = Self;

    fn make_writer(&'writer self) -> Self::Writer {
        self.clone()
    }
}

// Tracing remembers for each log statement whether anything listens. Tests run side by
// side, so a listener that is always there stops a test without one from switching a
// statement off for the test that is capturing it.
fn keep_log_statements_listened_to() {
    static BACKGROUND_LISTENER: Once = Once::new();
    BACKGROUND_LISTENER.call_once(|| {
        tracing::subscriber::set_global_default(build_json_log_subscriber(
            EnvFilter::new("info"),
            io::sink,
        ))
        .expect("nothing else sets the global log listener in tests");
    });
}

pub fn capture_logs() -> (CapturedLogs, DefaultGuard) {
    keep_log_statements_listened_to();
    let captured_logs = CapturedLogs::default();
    let subscriber_guard = tracing::subscriber::set_default(build_json_log_subscriber(
        EnvFilter::new("info"),
        captured_logs.clone(),
    ));
    (captured_logs, subscriber_guard)
}

pub async fn send(test_app: Router, mut request: Request<Body>) -> Response<Body> {
    request.headers_mut().insert(
        ORIGIN_SECRET_HEADER,
        HeaderValue::from_static(TEST_ORIGIN_SECRET),
    );
    send_direct(test_app, request).await
}

pub async fn send_direct(test_app: Router, request: Request<Body>) -> Response<Body> {
    keep_log_statements_listened_to();
    test_app
        .oneshot(request)
        .await
        .expect("router should always answer")
}

pub async fn get(test_app: Router, request_path: &str) -> Response<Body> {
    let request = Request::get(request_path)
        .body(Body::empty())
        .expect("test request should build");
    send(test_app, request).await
}

pub async fn get_with_cookies(
    test_app: Router,
    request_path: &str,
    cookie_header: &str,
) -> Response<Body> {
    let request = Request::get(request_path)
        .header(header::COOKIE, cookie_header)
        .body(Body::empty())
        .expect("test request should build");
    send(test_app, request).await
}

pub async fn post_json(
    test_app: Router,
    request_path: &str,
    request_body: serde_json::Value,
) -> Response<Body> {
    post_json_with_cookies(test_app, request_path, request_body, "").await
}

pub async fn post_json_with_cookies(
    test_app: Router,
    request_path: &str,
    request_body: serde_json::Value,
    cookie_header: &str,
) -> Response<Body> {
    send_json_with_cookies(
        test_app,
        Method::POST,
        request_path,
        request_body,
        cookie_header,
    )
    .await
}

pub async fn patch_json_with_cookies(
    test_app: Router,
    request_path: &str,
    request_body: serde_json::Value,
    cookie_header: &str,
) -> Response<Body> {
    send_json_with_cookies(
        test_app,
        Method::PATCH,
        request_path,
        request_body,
        cookie_header,
    )
    .await
}

pub async fn put_json_with_cookies(
    test_app: Router,
    request_path: &str,
    request_body: serde_json::Value,
    cookie_header: &str,
) -> Response<Body> {
    send_json_with_cookies(
        test_app,
        Method::PUT,
        request_path,
        request_body,
        cookie_header,
    )
    .await
}

pub async fn delete_with_cookies(
    test_app: Router,
    request_path: &str,
    cookie_header: &str,
) -> Response<Body> {
    send_json_with_cookies(
        test_app,
        Method::DELETE,
        request_path,
        json!({}),
        cookie_header,
    )
    .await
}

async fn send_json_with_cookies(
    test_app: Router,
    request_method: Method,
    request_path: &str,
    request_body: serde_json::Value,
    cookie_header: &str,
) -> Response<Body> {
    let mut request_builder = Request::builder()
        .method(request_method)
        .uri(request_path)
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .header("user-agent", "DaiBX feature test")
        .header("x-vercel-forwarded-for", "180.191.77.129");
    if !cookie_header.is_empty() {
        request_builder = request_builder.header(header::COOKIE, cookie_header);
    }
    let request = request_builder
        .body(Body::from(request_body.to_string()))
        .expect("test request should build");
    send(test_app, request).await
}

pub fn set_cookie_headers(response: &Response<Body>) -> Vec<String> {
    response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|header_value| header_value.to_str().ok())
        .map(str::to_owned)
        .collect()
}

pub fn find_set_cookie(set_cookies: &[String], cookie_name: &str) -> String {
    set_cookies
        .iter()
        .find(|set_cookie| set_cookie.starts_with(&format!("{cookie_name}=")))
        .unwrap_or_else(|| panic!("{cookie_name} should be set, got {set_cookies:?}"))
        .clone()
}

pub fn cookie_pair(set_cookie: &str) -> String {
    set_cookie
        .split(';')
        .next()
        .expect("a Set-Cookie value starts with its name and value")
        .to_owned()
}

pub fn session_cookie_header(set_cookies: &[String]) -> String {
    format!(
        "{}; {}",
        cookie_pair(&find_set_cookie(set_cookies, "__Host-daibx_access")),
        cookie_pair(&find_set_cookie(set_cookies, "__Host-daibx_refresh")),
    )
}

pub fn cookie_value<'a>(cookie_header: &'a str, cookie_name: &str) -> &'a str {
    cookie_header
        .split("; ")
        .find_map(|cookie_pair| cookie_pair.strip_prefix(&format!("{cookie_name}=")))
        .unwrap_or_else(|| panic!("{cookie_name} should be in {cookie_header}"))
}

pub async fn response_json(response: Response<Body>) -> serde_json::Value {
    let response_bytes = to_bytes(response.into_body(), MAX_RESPONSE_BYTES)
        .await
        .expect("response body should be readable");
    serde_json::from_slice(&response_bytes).expect("response body should be JSON")
}

pub struct SignedInPerson {
    pub email: String,
    pub session_cookies: String,
    pub accounts_person: AccountsPerson,
}

pub async fn sign_in_new_person(db_pool: &PgPool) -> SignedInPerson {
    let accounts_person = AccountsPerson::new();
    let session_cookies = sign_in_as(db_pool, &accounts_person).await;
    SignedInPerson {
        email: accounts_person.email.clone(),
        session_cookies,
        accounts_person,
    }
}

pub async fn sign_in_as(db_pool: &PgPool, accounts_person: &AccountsPerson) -> String {
    let fake_accounts = FakeAccounts::start().await;
    sign_in_through_accounts(db_pool, &fake_accounts, accounts_person, "/")
        .await
        .session_cookies
}

pub async fn sign_in_elsewhere(db_pool: &PgPool, signed_in_person: &SignedInPerson) -> String {
    let other_accounts_session = AccountsPerson {
        accounts_sid: Uuid::now_v7(),
        ..signed_in_person.accounts_person.clone()
    };
    sign_in_as(db_pool, &other_accounts_session).await
}

pub async fn recorded_event_types(db_pool: &PgPool, email: &str) -> Vec<SecurityEventType> {
    let security_ref: Uuid =
        sqlx::query_scalar("SELECT security_ref FROM users WHERE email = $1::text::citext")
            .bind(email)
            .fetch_one(db_pool)
            .await
            .expect("the account should exist");
    ListSecurityEventsForSubject::new()
        .execute(db_pool, security_ref)
        .await
        .expect("listing should succeed")
        .into_iter()
        .map(|security_event| security_event.event_type)
        .collect()
}
