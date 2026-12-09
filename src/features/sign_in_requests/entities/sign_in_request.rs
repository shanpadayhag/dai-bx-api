use data_encoding::BASE64URL_NOPAD;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::core::security::opaque_token::generate_opaque_token;

pub const SIGN_IN_REQUEST_VALID_FOR_SECONDS: i64 = 10 * 60;
pub const SIGN_IN_COOKIE_NAME: &str = "__Host-daibx_sign_in";
pub const DEFAULT_RETURN_PATH: &str = "/";
const MAX_RETURN_PATH_CHARACTERS: usize = 512;

pub struct StartedSignInRequest {
    pub state: Zeroizing<String>,
    pub nonce: String,
    pub code_challenge: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TakenSignInRequest {
    pub id: Uuid,
    pub nonce: String,
    pub code_verifier_sealed: Vec<u8>,
    pub return_path: String,
    pub is_live: bool,
}

pub fn safe_return_path(requested_path: Option<&str>) -> &str {
    requested_path
        .filter(|requested_path| is_same_origin_path(requested_path))
        .unwrap_or(DEFAULT_RETURN_PATH)
}

pub fn pkce_challenge_for(code_verifier: &str) -> String {
    BASE64URL_NOPAD.encode(&Sha256::digest(code_verifier.as_bytes()))
}

pub fn generate_sign_in_secret() -> Zeroizing<String> {
    generate_opaque_token()
}

fn is_same_origin_path(requested_path: &str) -> bool {
    requested_path.starts_with('/')
        && !requested_path.starts_with("//")
        && requested_path.chars().count() <= MAX_RETURN_PATH_CHARACTERS
        && !requested_path
            .chars()
            .any(|path_character| path_character == '\\' || path_character.is_control())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_same_origin_path_with_its_query() {
        assert_eq!(
            safe_return_path(Some("/boards/42?view=week")),
            "/boards/42?view=week"
        );
    }

    #[test]
    fn replaces_anything_that_could_leave_the_site_with_the_home_path() {
        for unsafe_path in [
            "https://evil.example/",
            "//evil.example/",
            "/\\evil.example",
            "boards",
            "/boards\n",
            "",
        ] {
            assert_eq!(safe_return_path(Some(unsafe_path)), "/", "{unsafe_path:?}");
        }
        assert_eq!(safe_return_path(None), "/");
        assert_eq!(
            safe_return_path(Some(&format!("/{}", "a".repeat(600)))),
            "/"
        );
    }

    #[test]
    fn derives_the_rfc_7636_challenge() {
        assert_eq!(
            pkce_challenge_for("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
