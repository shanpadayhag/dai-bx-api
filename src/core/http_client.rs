use std::time::Duration;

use reqwest::{Client, redirect};

const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_USER_AGENT: &str = "DaiBX-API";

#[expect(
    deprecated,
    reason = "ring keeps the Lambda cross-build simple, and no service called here requires post-quantum keys"
)]
pub fn build_http_client() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .user_agent(HTTP_USER_AGENT)
        .redirect(redirect::Policy::none())
        .build()
        .expect("the HTTP client must build")
}
