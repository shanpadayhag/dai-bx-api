use std::sync::{Arc, OnceLock};
use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;
use lambda_http::RequestExt;
use tracing::Instrument;
use uuid::Uuid;

const UNMATCHED_ROUTE: &str = "unmatched";

#[derive(Debug, Clone, Default)]
pub struct RequestAccount(Arc<OnceLock<Uuid>>);

impl RequestAccount {
    pub fn record(&self, security_ref: Uuid) {
        let _ = self.0.set(security_ref);
    }

    fn security_ref(&self) -> Option<Uuid> {
        self.0.get().copied()
    }
}

pub async fn log_request(mut request: Request, next: Next) -> Response {
    let started_at = Instant::now();
    let matched_route = request.extensions().get::<MatchedPath>().cloned();
    let request_method = request.method().clone();
    let request_id = request_id_of(&request);
    let request_account = RequestAccount::default();
    request.extensions_mut().insert(request_account.clone());

    let response = next
        .run(request)
        .instrument(tracing::info_span!("request", %request_id))
        .await;

    let route = matched_route
        .as_ref()
        .map_or(UNMATCHED_ROUTE, MatchedPath::as_str);
    let status = response.status();
    let duration_ms = started_at.elapsed().as_millis() as u64;
    let refused_account = status
        .is_client_error()
        .then(|| request_account.security_ref())
        .flatten()
        .map(tracing::field::display);
    if is_fault(status) {
        tracing::error!(
            method = %request_method,
            route,
            status = status.as_u16(),
            duration_ms,
            %request_id,
            security_ref = refused_account,
            "request ended in a fault"
        );
    } else {
        tracing::info!(
            method = %request_method,
            route,
            status = status.as_u16(),
            duration_ms,
            %request_id,
            security_ref = refused_account,
            "request answered"
        );
    }
    response
}

fn request_id_of(request: &Request) -> String {
    request.extensions().lambda_context_ref().map_or_else(
        || Uuid::now_v7().to_string(),
        |lambda_context| lambda_context.request_id.clone(),
    )
}

fn is_fault(status: StatusCode) -> bool {
    status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::Router;
    use axum::body::Body;
    use axum::middleware;
    use axum::routing::get;
    use lambda_http::Context;
    use serde_json::Value;
    use tower::ServiceExt;
    use tower_http::timeout::TimeoutLayer;

    use super::*;
    use crate::core::logging::test_capture::capture_logs;

    async fn log_line_for(request: Request) -> Value {
        let test_app = Router::new()
            .route("/quick/{item_id}", get(|| async { "done" }))
            .route(
                "/slow/{item_id}",
                get(|| tokio::time::sleep(Duration::from_secs(5))),
            )
            .layer(TimeoutLayer::with_status_code(
                StatusCode::REQUEST_TIMEOUT,
                Duration::from_millis(20),
            ))
            .layer(middleware::from_fn(log_request));
        let (captured_logs, _subscriber_guard) = capture_logs();

        test_app
            .oneshot(request)
            .await
            .expect("the router should answer");

        serde_json::from_str(captured_logs.text().trim()).expect("one line of JSON")
    }

    fn get_request(request_path: &str) -> Request {
        Request::get(request_path)
            .body(Body::empty())
            .expect("the request should build")
    }

    #[tokio::test]
    async fn a_request_that_takes_too_long_is_an_error_line() {
        let log_line = log_line_for(get_request("/slow/private-item?note=private-note")).await;

        assert_eq!(log_line["level"], "ERROR");
        assert_eq!(log_line["route"], "/slow/{item_id}");
        assert_eq!(log_line["status"], 408);
        assert!(log_line["duration_ms"].as_u64().is_some_and(|ms| ms >= 20));
        assert!(!log_line.to_string().contains("private"));
    }

    #[tokio::test]
    async fn a_request_carries_the_id_its_function_gave_it() {
        let mut lambda_context = Context::default();
        lambda_context.request_id = String::from("8f5b0c1e-function-call");

        let log_line =
            log_line_for(get_request("/quick/1").with_lambda_context(lambda_context)).await;

        assert_eq!(log_line["level"], "INFO");
        assert_eq!(log_line["request_id"], "8f5b0c1e-function-call");
    }

    #[test]
    fn only_server_errors_and_timeouts_are_faults() {
        assert!(is_fault(StatusCode::INTERNAL_SERVER_ERROR));
        assert!(is_fault(StatusCode::BAD_GATEWAY));
        assert!(is_fault(StatusCode::REQUEST_TIMEOUT));
        assert!(!is_fault(StatusCode::NOT_FOUND));
        assert!(!is_fault(StatusCode::TOO_MANY_REQUESTS));
        assert!(!is_fault(StatusCode::OK));
    }
}
