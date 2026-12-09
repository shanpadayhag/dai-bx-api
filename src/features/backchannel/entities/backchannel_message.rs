use serde_json::{Map, Value};
use uuid::Uuid;

use crate::features::accounts_client::entities::id_token::{
    TokenExpectation, TokenRefusal, check_common_claims, read_text, read_uuid,
};

pub const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";
pub const ACCOUNT_ERASED_EVENT_PATH: &str = "/events/account-erased";
const MAX_JTI_CHARACTERS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackchannelMessage {
    pub jti: String,
    pub user_id: Uuid,
    pub instruction: BackchannelInstruction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackchannelInstruction {
    SignOut { accounts_sid: Option<Uuid> },
    Erase,
}

pub fn read_backchannel_message(
    claims: &Map<String, Value>,
    expectation: &TokenExpectation<'_>,
) -> Result<BackchannelMessage, TokenRefusal> {
    check_common_claims(claims, expectation)?;
    if claims.contains_key("nonce") {
        return Err(TokenRefusal::WrongNonce);
    }
    let jti = read_text(claims, "jti")?;
    if jti.is_empty() || jti.chars().count() > MAX_JTI_CHARACTERS {
        return Err(TokenRefusal::MissingClaim("jti"));
    }
    let events = claims
        .get("events")
        .and_then(Value::as_object)
        .ok_or(TokenRefusal::MissingClaim("events"))?;
    let erase_event = format!("{}{ACCOUNT_ERASED_EVENT_PATH}", expectation.issuer);
    let instruction = if events.contains_key(&erase_event) {
        BackchannelInstruction::Erase
    } else if events.contains_key(BACKCHANNEL_LOGOUT_EVENT) {
        BackchannelInstruction::SignOut {
            accounts_sid: match claims.get("sid") {
                Some(_) => Some(read_uuid(claims, "sid")?),
                None => None,
            },
        }
    } else {
        return Err(TokenRefusal::MissingClaim("events"));
    };
    Ok(BackchannelMessage {
        jti: jti.to_owned(),
        user_id: read_uuid(claims, "sub")?,
        instruction,
    })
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

    fn claims_with(events: Value, extra_claims: Value) -> Map<String, Value> {
        let Value::Object(mut claims) = json!({
            "iss": ISSUER,
            "aud": "daibx",
            "iat": NOW,
            "exp": NOW + 120,
            "jti": "message-1",
            "sub": SUBJECT,
            "events": events,
        }) else {
            unreachable!()
        };
        if let Value::Object(extra_claims) = extra_claims {
            claims.extend(extra_claims);
        }
        claims
    }

    #[test]
    fn reads_a_one_session_sign_out_an_everywhere_sign_out_and_an_erase() {
        let one_session = read_backchannel_message(
            &claims_with(
                json!({ BACKCHANNEL_LOGOUT_EVENT: {} }),
                json!({ "sid": SESSION }),
            ),
            &expectation(),
        )
        .expect("a one-session sign-out is valid");
        let everywhere = read_backchannel_message(
            &claims_with(json!({ BACKCHANNEL_LOGOUT_EVENT: {} }), json!({})),
            &expectation(),
        )
        .expect("an everywhere sign-out is valid");
        let erase = read_backchannel_message(
            &claims_with(
                json!({ format!("{ISSUER}{ACCOUNT_ERASED_EVENT_PATH}"): {} }),
                json!({}),
            ),
            &expectation(),
        )
        .expect("an erase is valid");

        assert_eq!(
            one_session.instruction,
            BackchannelInstruction::SignOut {
                accounts_sid: Some(Uuid::parse_str(SESSION).expect("a valid id"))
            }
        );
        assert_eq!(
            everywhere.instruction,
            BackchannelInstruction::SignOut { accounts_sid: None }
        );
        assert_eq!(erase.instruction, BackchannelInstruction::Erase);
        assert_eq!(erase.jti, "message-1");
    }

    #[test]
    fn refuses_missing_or_unknown_events_and_anything_carrying_a_nonce() {
        assert_eq!(
            read_backchannel_message(&claims_with(json!(null), json!({})), &expectation()),
            Err(TokenRefusal::MissingClaim("events"))
        );
        assert_eq!(
            read_backchannel_message(
                &claims_with(
                    json!({ "https://evil.example/events/account-erased": {} }),
                    json!({})
                ),
                &expectation()
            ),
            Err(TokenRefusal::MissingClaim("events"))
        );
        assert_eq!(
            read_backchannel_message(
                &claims_with(
                    json!({ BACKCHANNEL_LOGOUT_EVENT: {} }),
                    json!({ "nonce": "n" })
                ),
                &expectation()
            ),
            Err(TokenRefusal::WrongNonce)
        );
    }

    #[test]
    fn refuses_another_audience() {
        assert_eq!(
            read_backchannel_message(
                &claims_with(
                    json!({ BACKCHANNEL_LOGOUT_EVENT: {} }),
                    json!({ "aud": "study-aid" })
                ),
                &expectation()
            ),
            Err(TokenRefusal::WrongAudience)
        );
    }
}
