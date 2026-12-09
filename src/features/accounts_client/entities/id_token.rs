use serde_json::{Map, Value};
use uuid::Uuid;

use crate::core::security::constant_time::bytes_match;
use crate::core::security::es256_jwt::JwtError;

pub const ALLOWED_CLOCK_SKEW_SECONDS: u64 = 60;

pub struct TokenExpectation<'a> {
    pub issuer: &'a str,
    pub client_id: &'a str,
    pub now_unix_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedIdentity {
    pub user_id: Uuid,
    pub accounts_sid: Uuid,
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenRefusal {
    BadSignature(JwtError),
    WrongIssuer,
    WrongAudience,
    Expired,
    IssuedInTheFuture,
    WrongNonce,
    MissingClaim(&'static str),
}

impl TokenRefusal {
    pub fn reason(&self) -> &'static str {
        match self {
            TokenRefusal::BadSignature(JwtError::Malformed) => "token_malformed",
            TokenRefusal::BadSignature(JwtError::WrongAlgorithm) => "token_wrong_algorithm",
            TokenRefusal::BadSignature(JwtError::MissingKeyId) => "token_missing_kid",
            TokenRefusal::BadSignature(JwtError::UnknownKeyId) => "token_unknown_kid",
            TokenRefusal::BadSignature(_) => "token_bad_signature",
            TokenRefusal::WrongIssuer => "token_wrong_issuer",
            TokenRefusal::WrongAudience => "token_wrong_audience",
            TokenRefusal::Expired => "token_expired",
            TokenRefusal::IssuedInTheFuture => "token_issued_in_the_future",
            TokenRefusal::WrongNonce => "token_wrong_nonce",
            TokenRefusal::MissingClaim(_) => "token_missing_claim",
        }
    }
}

pub fn check_common_claims(
    claims: &Map<String, Value>,
    expectation: &TokenExpectation<'_>,
) -> Result<(), TokenRefusal> {
    if read_text(claims, "iss")? != expectation.issuer {
        return Err(TokenRefusal::WrongIssuer);
    }
    let is_for_this_client = match claims.get("aud") {
        Some(Value::String(audience)) => audience == expectation.client_id,
        Some(Value::Array(audiences)) => audiences
            .iter()
            .any(|audience| audience.as_str() == Some(expectation.client_id)),
        _ => return Err(TokenRefusal::MissingClaim("aud")),
    };
    let authorized_party = claims.get("azp").and_then(Value::as_str);
    if !is_for_this_client || authorized_party.is_some_and(|party| party != expectation.client_id) {
        return Err(TokenRefusal::WrongAudience);
    }
    let expires_at = read_number(claims, "exp")?;
    if expectation.now_unix_seconds > expires_at.saturating_add(ALLOWED_CLOCK_SKEW_SECONDS) {
        return Err(TokenRefusal::Expired);
    }
    let issued_at = read_number(claims, "iat")?;
    if issued_at
        > expectation
            .now_unix_seconds
            .saturating_add(ALLOWED_CLOCK_SKEW_SECONDS)
    {
        return Err(TokenRefusal::IssuedInTheFuture);
    }
    Ok(())
}

pub fn check_id_token_claims(
    claims: &Map<String, Value>,
    expectation: &TokenExpectation<'_>,
    expected_nonce: &str,
) -> Result<VerifiedIdentity, TokenRefusal> {
    check_common_claims(claims, expectation)?;
    if !bytes_match(
        read_text(claims, "nonce")?.as_bytes(),
        expected_nonce.as_bytes(),
    ) {
        return Err(TokenRefusal::WrongNonce);
    }
    Ok(VerifiedIdentity {
        user_id: read_uuid(claims, "sub")?,
        accounts_sid: read_uuid(claims, "sid")?,
        name: read_text(claims, "name")?.to_owned(),
        email: read_text(claims, "email")?.to_owned(),
    })
}

pub fn read_text<'a>(
    claims: &'a Map<String, Value>,
    claim_name: &'static str,
) -> Result<&'a str, TokenRefusal> {
    claims
        .get(claim_name)
        .and_then(Value::as_str)
        .ok_or(TokenRefusal::MissingClaim(claim_name))
}

pub fn read_uuid(
    claims: &Map<String, Value>,
    claim_name: &'static str,
) -> Result<Uuid, TokenRefusal> {
    Uuid::parse_str(read_text(claims, claim_name)?)
        .map_err(|_| TokenRefusal::MissingClaim(claim_name))
}

fn read_number(claims: &Map<String, Value>, claim_name: &'static str) -> Result<u64, TokenRefusal> {
    claims
        .get(claim_name)
        .and_then(Value::as_u64)
        .ok_or(TokenRefusal::MissingClaim(claim_name))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ISSUER: &str = "https://accounts.example";
    const NOW: u64 = 1_800_000_000;
    const SUBJECT: &str = "0196f0a4-0000-7000-8000-000000000001";
    const SESSION: &str = "0196f0a4-0000-7000-8000-000000000002";

    fn expectation() -> TokenExpectation<'static> {
        TokenExpectation {
            issuer: ISSUER,
            client_id: "daibx",
            now_unix_seconds: NOW,
        }
    }

    fn good_claims() -> Map<String, Value> {
        let Value::Object(claims) = json!({
            "iss": ISSUER,
            "aud": "daibx",
            "azp": "daibx",
            "sub": SUBJECT,
            "sid": SESSION,
            "iat": NOW,
            "exp": NOW + 300,
            "nonce": "the-nonce",
            "name": "Ada",
            "email": "ada@example.com",
        }) else {
            unreachable!()
        };
        claims
    }

    fn with(claim_name: &str, claim_value: Value) -> Map<String, Value> {
        let mut claims = good_claims();
        claims.insert(claim_name.to_owned(), claim_value);
        claims
    }

    #[test]
    fn reads_the_identity_from_good_claims() {
        let verified_identity = check_id_token_claims(&good_claims(), &expectation(), "the-nonce")
            .expect("the claims are good");

        assert_eq!(verified_identity.user_id.to_string(), SUBJECT);
        assert_eq!(verified_identity.accounts_sid.to_string(), SESSION);
        assert_eq!(verified_identity.email, "ada@example.com");
    }

    #[test]
    fn refuses_another_issuer_audience_or_nonce() {
        let refusal = |claims: &Map<String, Value>| {
            check_id_token_claims(claims, &expectation(), "the-nonce").expect_err("refused")
        };

        assert_eq!(
            refusal(&with("iss", json!("https://evil.example"))),
            TokenRefusal::WrongIssuer
        );
        assert_eq!(
            refusal(&with("aud", json!("study-aid"))),
            TokenRefusal::WrongAudience
        );
        assert_eq!(
            refusal(&with("azp", json!("study-aid"))),
            TokenRefusal::WrongAudience
        );
        assert_eq!(
            refusal(&with("nonce", json!("another-nonce"))),
            TokenRefusal::WrongNonce
        );
    }

    #[test]
    fn allows_a_minute_of_clock_skew_and_no_more() {
        let just_inside = with("exp", json!(NOW - ALLOWED_CLOCK_SKEW_SECONDS));
        let just_outside = with("exp", json!(NOW - ALLOWED_CLOCK_SKEW_SECONDS - 1));
        let from_the_future = with("iat", json!(NOW + ALLOWED_CLOCK_SKEW_SECONDS + 1));

        assert!(check_id_token_claims(&just_inside, &expectation(), "the-nonce").is_ok());
        assert_eq!(
            check_id_token_claims(&just_outside, &expectation(), "the-nonce"),
            Err(TokenRefusal::Expired)
        );
        assert_eq!(
            check_id_token_claims(&from_the_future, &expectation(), "the-nonce"),
            Err(TokenRefusal::IssuedInTheFuture)
        );
    }

    #[test]
    fn refuses_a_subject_that_is_not_an_id() {
        assert_eq!(
            check_id_token_claims(&with("sub", json!("ada")), &expectation(), "the-nonce"),
            Err(TokenRefusal::MissingClaim("sub"))
        );
    }
}
