use axum::http::StatusCode;
use daibx_api::features::accounts_client::entities::id_token::ALLOWED_CLOCK_SKEW_SECONDS;
use data_encoding::BASE64URL_NOPAD;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::accounts_support::{
    AccountsPerson, FakeAccounts, SIGN_IN_COOKIE_NAME, SIGN_IN_FAILED_LOCATION, call_back,
    callback_query, location_of, now_unix_seconds, sign_in_through_accounts, start_sign_in,
    urlencode,
};
use crate::support::{
    build_test_app_with, capture_logs, find_set_cookie, get_with_cookies, post_json_with_cookies,
    response_json, set_cookie_headers,
};

#[sqlx::test]
async fn sends_the_browser_to_accounts_with_pkce_and_a_short_lived_state_cookie(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;

    let started_sign_in = start_sign_in(
        build_test_app_with(db_pool.clone(), fake_accounts.app_config()),
        "/boards",
    )
    .await;

    let authorize_location = &started_sign_in.authorize_location;
    assert_eq!(
        authorize_location.as_str().split('?').next(),
        Some(format!("{}/oauth/authorize", fake_accounts.issuer()).as_str())
    );
    let query_pairs: Vec<(String, String)> =
        authorize_location.query_pairs().into_owned().collect();
    for expected_pair in [
        ("client_id", "daibx"),
        ("response_type", "code"),
        ("scope", "openid"),
        ("code_challenge_method", "S256"),
        (
            "redirect_uri",
            "http://localhost:3000/backend/auth/callback",
        ),
    ] {
        assert!(
            query_pairs.contains(&(expected_pair.0.to_owned(), expected_pair.1.to_owned())),
            "{expected_pair:?}"
        );
    }
    assert_eq!(
        started_sign_in.sign_in_cookie,
        format!("{SIGN_IN_COOKIE_NAME}={}", started_sign_in.state)
    );
}

#[sqlx::test]
async fn a_good_callback_signs_the_person_in_and_returns_them_where_they_were(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let accounts_person = AccountsPerson::new();

    let finished_sign_in =
        sign_in_through_accounts(&db_pool, &fake_accounts, &accounts_person, "/boards").await;

    assert_eq!(finished_sign_in.location, "/boards");
    let session_response = get_with_cookies(
        build_test_app_with(db_pool.clone(), fake_accounts.app_config()),
        "/auth/session",
        &finished_sign_in.session_cookies,
    )
    .await;
    assert_eq!(session_response.status(), StatusCode::OK);
    let (stored_name, stored_email, linked_sid): (String, String, Option<Uuid>) = sqlx::query_as(
        "SELECT users.name, users.email::text, sessions.accounts_sid
         FROM users JOIN sessions ON sessions.user_id = users.id
         WHERE users.id = $1",
    )
    .bind(accounts_person.user_id)
    .fetch_one(&db_pool)
    .await
    .expect("the person and their session should exist");
    assert_eq!(stored_name, accounts_person.name);
    assert_eq!(stored_email, accounts_person.email);
    assert_eq!(linked_sid, Some(accounts_person.accounts_sid));
}

#[sqlx::test]
async fn swaps_the_code_with_the_client_secret_and_the_sealed_verifier(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let app_config = fake_accounts.app_config();
    let started_sign_in = start_sign_in(
        build_test_app_with(db_pool.clone(), app_config.clone()),
        "/",
    )
    .await;
    let sealed_verifier: Vec<u8> =
        sqlx::query_scalar("SELECT code_verifier_sealed FROM sign_in_requests")
            .fetch_one(&db_pool)
            .await
            .expect("the request should be stored");
    fake_accounts
        .answer_code_with(&fake_accounts.sign(
            "JWT",
            &fake_accounts.id_token_claims(&AccountsPerson::new(), &started_sign_in.nonce),
        ))
        .await;

    call_back(
        build_test_app_with(db_pool.clone(), app_config),
        &callback_query(&started_sign_in, &fake_accounts.issuer()),
        &started_sign_in.sign_in_cookie,
    )
    .await;

    let token_form = fake_accounts.token_request_form().await;
    let form_value = |field_name: &str| {
        token_form
            .iter()
            .find(|(pair_name, _)| pair_name == field_name)
            .map(|(_, pair_value)| pair_value.clone())
            .unwrap_or_else(|| panic!("the token request should carry {field_name}"))
    };
    let code_verifier = form_value("code_verifier");
    assert_eq!(form_value("grant_type"), "authorization_code");
    assert_eq!(form_value("code"), "the-code");
    assert!(
        !token_form
            .iter()
            .any(|(pair_name, _)| pair_name == "client_secret")
    );
    assert_eq!(
        BASE64URL_NOPAD.encode(&Sha256::digest(code_verifier.as_bytes())),
        started_sign_in.code_challenge
    );
    assert!(!started_sign_in.sign_in_cookie.contains(&code_verifier));
    assert!(
        !sealed_verifier
            .windows(code_verifier.len())
            .any(|stored_window| stored_window == code_verifier.as_bytes())
    );
    let received_requests = fake_accounts
        .server
        .received_requests()
        .await
        .expect("request recording is on");
    let token_request = received_requests
        .iter()
        .find(|received_request| received_request.url.path() == "/oauth/token")
        .expect("the code should have been swapped");
    assert_eq!(
        token_request.headers["authorization"],
        format!(
            "Basic {}",
            data_encoding::BASE64.encode(b"daibx:test-client-secret")
        )
    );
}

#[sqlx::test]
async fn signing_in_again_refreshes_the_name_and_email_and_keeps_the_person(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let mut accounts_person = AccountsPerson::new();
    sign_in_through_accounts(&db_pool, &fake_accounts, &accounts_person, "/").await;
    accounts_person.name = String::from("Ada King");
    accounts_person.email = format!("{}@accounts.test", Uuid::new_v4());
    let second_accounts = FakeAccounts::start().await;
    accounts_person.accounts_sid = Uuid::now_v7();

    sign_in_through_accounts(&db_pool, &second_accounts, &accounts_person, "/").await;

    let stored_people: Vec<(String, String)> =
        sqlx::query_as("SELECT name, email::text FROM users WHERE id = $1")
            .bind(accounts_person.user_id)
            .fetch_all(&db_pool)
            .await
            .expect("the person should exist");
    assert_eq!(
        stored_people,
        vec![(accounts_person.name.clone(), accounts_person.email.clone())]
    );
}

struct RefusalCase {
    expected_reason: &'static str,
    change_claims: fn(&mut serde_json::Value),
    sends_another_state: bool,
    returns_another_issuer: bool,
}

fn refusal(
    expected_reason: &'static str,
    change_claims: fn(&mut serde_json::Value),
) -> RefusalCase {
    RefusalCase {
        expected_reason,
        change_claims,
        sends_another_state: false,
        returns_another_issuer: false,
    }
}

#[sqlx::test]
async fn refuses_a_bad_callback_with_a_logged_reason_and_a_generic_redirect(db_pool: PgPool) {
    let refusal_cases = [
        RefusalCase {
            sends_another_state: true,
            ..refusal("state_mismatch", |_| {})
        },
        RefusalCase {
            returns_another_issuer: true,
            ..refusal("wrong_issuer", |_| {})
        },
        refusal("token_wrong_audience", |claims| {
            claims["aud"] = json!("study-aid")
        }),
        refusal("token_wrong_nonce", |claims| {
            claims["nonce"] = json!("another-nonce")
        }),
        refusal("token_expired", |claims| {
            claims["exp"] = json!(now_unix_seconds() - ALLOWED_CLOCK_SKEW_SECONDS - 1)
        }),
        refusal("token_wrong_issuer", |claims| {
            claims["iss"] = json!("https://evil.example")
        }),
    ];
    for RefusalCase {
        expected_reason,
        change_claims,
        sends_another_state,
        returns_another_issuer,
    } in refusal_cases
    {
        let fake_accounts = FakeAccounts::start().await;
        let app_config = fake_accounts.app_config();
        let started_sign_in = start_sign_in(
            build_test_app_with(db_pool.clone(), app_config.clone()),
            "/",
        )
        .await;
        let mut id_token_claims =
            fake_accounts.id_token_claims(&AccountsPerson::new(), &started_sign_in.nonce);
        change_claims(&mut id_token_claims);
        fake_accounts
            .answer_code_with(&fake_accounts.sign("JWT", &id_token_claims))
            .await;
        let cookie_header = if sends_another_state {
            format!("{SIGN_IN_COOKIE_NAME}=another-state")
        } else {
            started_sign_in.sign_in_cookie.clone()
        };
        let returned_issuer = if returns_another_issuer {
            String::from("https://evil.example")
        } else {
            fake_accounts.issuer()
        };
        let (captured_logs, _log_guard) = capture_logs();

        let callback_response = call_back(
            build_test_app_with(db_pool.clone(), app_config),
            &callback_query(&started_sign_in, &returned_issuer),
            &cookie_header,
        )
        .await;

        assert_eq!(
            callback_response.status(),
            StatusCode::FOUND,
            "{expected_reason}"
        );
        assert_eq!(location_of(&callback_response), SIGN_IN_FAILED_LOCATION);
        let set_cookies = set_cookie_headers(&callback_response);
        assert!(find_set_cookie(&set_cookies, SIGN_IN_COOKIE_NAME).contains("Max-Age=0"));
        assert!(
            !set_cookies
                .iter()
                .any(|set_cookie| set_cookie.starts_with("__Host-daibx_access=")),
            "{expected_reason}"
        );
        assert!(
            captured_logs
                .text()
                .contains(&format!("\"reason\":\"{expected_reason}\"")),
            "{expected_reason}: {}",
            captured_logs.text()
        );
    }
}

#[sqlx::test]
async fn refuses_a_replayed_callback(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let app_config = fake_accounts.app_config();
    let started_sign_in = start_sign_in(
        build_test_app_with(db_pool.clone(), app_config.clone()),
        "/",
    )
    .await;
    fake_accounts
        .answer_code_with(&fake_accounts.sign(
            "JWT",
            &fake_accounts.id_token_claims(&AccountsPerson::new(), &started_sign_in.nonce),
        ))
        .await;
    let first_response = call_back(
        build_test_app_with(db_pool.clone(), app_config.clone()),
        &callback_query(&started_sign_in, &fake_accounts.issuer()),
        &started_sign_in.sign_in_cookie,
    )
    .await;
    assert_eq!(location_of(&first_response), "/");
    let (captured_logs, _log_guard) = capture_logs();

    let replayed_response = call_back(
        build_test_app_with(db_pool.clone(), app_config),
        &callback_query(&started_sign_in, &fake_accounts.issuer()),
        &started_sign_in.sign_in_cookie,
    )
    .await;

    assert_eq!(location_of(&replayed_response), SIGN_IN_FAILED_LOCATION);
    assert!(captured_logs.text().contains("state_unknown_or_used"));
}

#[sqlx::test]
async fn only_returns_to_a_path_on_this_site(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;

    let finished_sign_in = sign_in_through_accounts(
        &db_pool,
        &fake_accounts,
        &AccountsPerson::new(),
        "https://evil.example/boards",
    )
    .await;

    assert_eq!(finished_sign_in.location, "/");
}

#[sqlx::test]
async fn sign_out_answers_with_the_accounts_end_session_address(db_pool: PgPool) {
    let fake_accounts = FakeAccounts::start().await;
    let accounts_person = AccountsPerson::new();
    let finished_sign_in =
        sign_in_through_accounts(&db_pool, &fake_accounts, &accounts_person, "/").await;
    let stored_id_token: String =
        sqlx::query_scalar("SELECT accounts_id_token FROM sessions WHERE user_id = $1")
            .bind(accounts_person.user_id)
            .fetch_one(&db_pool)
            .await
            .expect("the session keeps the ID token");

    let sign_out_response = post_json_with_cookies(
        build_test_app_with(db_pool.clone(), fake_accounts.app_config()),
        "/auth/sign-out",
        json!({}),
        &finished_sign_in.session_cookies,
    )
    .await;

    assert_eq!(sign_out_response.status(), StatusCode::OK);
    assert_eq!(
        response_json(sign_out_response).await,
        json!({
            "redirect": format!(
                "{}/oauth/end-session?id_token_hint={stored_id_token}&post_logout_redirect_uri={}",
                fake_accounts.issuer(),
                urlencode("http://localhost:3000/sign-in")
            ),
        })
    );
}
