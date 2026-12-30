use std::fmt;

use url::Url;
use zeroize::Zeroizing;

const AUTHORIZE_PATH: &str = "/oauth/authorize";
const TOKEN_PATH: &str = "/oauth/token";
const JWKS_PATH: &str = "/oauth/jwks";
const END_SESSION_PATH: &str = "/oauth/end-session";
const ACCOUNT_PATH: &str = "/account";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AccountsSettingsError {
    #[error("environment variable {0} must be set")]
    Missing(&'static str),
    #[error("environment variable {0} is not valid")]
    Invalid(&'static str),
}

#[derive(Clone)]
pub struct AccountsSettings {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Zeroizing<String>,
}

impl fmt::Debug for AccountsSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AccountsSettings")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

impl AccountsSettings {
    pub fn from_variables(
        read_variable: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, AccountsSettingsError> {
        let read_present = |variable_name: &'static str| {
            read_variable(variable_name)
                .map(|variable_value| variable_value.trim().to_owned())
                .filter(|variable_value| !variable_value.is_empty())
                .ok_or(AccountsSettingsError::Missing(variable_name))
        };
        let issuer = read_present("ACCOUNTS_ISSUER")?;
        if !keeps_secrets_private(&issuer) || issuer.ends_with('/') || issuer.contains(['?', '#']) {
            return Err(AccountsSettingsError::Invalid("ACCOUNTS_ISSUER"));
        }
        Ok(Self {
            issuer,
            client_id: read_present("ACCOUNTS_CLIENT_ID")?,
            client_secret: Zeroizing::new(read_present("ACCOUNTS_CLIENT_SECRET")?),
        })
    }

    pub fn authorize_url(&self) -> String {
        format!("{}{AUTHORIZE_PATH}", self.issuer)
    }

    pub fn token_url(&self) -> String {
        format!("{}{TOKEN_PATH}", self.issuer)
    }

    pub fn jwks_url(&self) -> String {
        format!("{}{JWKS_PATH}", self.issuer)
    }

    pub fn end_session_url(&self) -> String {
        format!("{}{END_SESSION_PATH}", self.issuer)
    }

    pub fn account_url(&self) -> String {
        format!("{}{ACCOUNT_PATH}", self.issuer)
    }
}

fn keeps_secrets_private(issuer: &str) -> bool {
    let Ok(issuer_url) = Url::parse(issuer) else {
        return false;
    };
    match issuer_url.scheme() {
        "https" => true,
        "http" => matches!(
            issuer_url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_from(
        variable_pairs: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<String> {
        |variable_name| {
            variable_pairs
                .iter()
                .find(|(pair_name, _)| *pair_name == variable_name)
                .map(|(_, pair_value)| (*pair_value).to_owned())
        }
    }

    #[test]
    fn reads_the_issuer_and_client_and_builds_the_endpoints() {
        let accounts_settings = AccountsSettings::from_variables(read_from(&[
            ("ACCOUNTS_ISSUER", " https://accounts-dev.vercel.app "),
            ("ACCOUNTS_CLIENT_ID", "daibx"),
            ("ACCOUNTS_CLIENT_SECRET", "client-secret"),
        ]))
        .expect("the settings should parse");

        assert_eq!(accounts_settings.client_id, "daibx");
        assert_eq!(
            accounts_settings.token_url(),
            "https://accounts-dev.vercel.app/oauth/token"
        );
        assert_eq!(
            accounts_settings.end_session_url(),
            "https://accounts-dev.vercel.app/oauth/end-session"
        );
        assert_eq!(
            accounts_settings.account_url(),
            "https://accounts-dev.vercel.app/account"
        );
    }

    #[test]
    fn refuses_a_missing_value_or_an_issuer_with_a_trailing_slash() {
        assert_eq!(
            AccountsSettings::from_variables(read_from(&[
                ("ACCOUNTS_ISSUER", "https://accounts.example"),
                ("ACCOUNTS_CLIENT_ID", "daibx"),
            ]))
            .err(),
            Some(AccountsSettingsError::Missing("ACCOUNTS_CLIENT_SECRET"))
        );
        assert_eq!(
            AccountsSettings::from_variables(read_from(&[
                ("ACCOUNTS_ISSUER", "https://accounts.example/"),
                ("ACCOUNTS_CLIENT_ID", "daibx"),
                ("ACCOUNTS_CLIENT_SECRET", "client-secret"),
            ]))
            .err(),
            Some(AccountsSettingsError::Invalid("ACCOUNTS_ISSUER"))
        );
    }

    #[test]
    fn takes_plain_http_only_from_this_computer() {
        let read_issuer = |issuer: &'static str| {
            AccountsSettings::from_variables(move |variable_name| {
                Some(String::from(match variable_name {
                    "ACCOUNTS_ISSUER" => issuer,
                    _ => "daibx",
                }))
            })
            .map(|accounts_settings| accounts_settings.issuer)
        };

        for local_issuer in [
            "http://localhost:9100",
            "http://127.0.0.1:9100",
            "http://[::1]:9100",
        ] {
            assert_eq!(read_issuer(local_issuer), Ok(String::from(local_issuer)));
        }
        for unsafe_issuer in [
            "http://accounts.example",
            "http://localhost.accounts.example",
            "http://localhost@accounts.example",
            "ftp://localhost",
            "https://",
        ] {
            assert_eq!(
                read_issuer(unsafe_issuer),
                Err(AccountsSettingsError::Invalid("ACCOUNTS_ISSUER")),
                "{unsafe_issuer}"
            );
        }
    }

    #[test]
    fn never_prints_the_client_secret() {
        let accounts_settings = AccountsSettings::from_variables(read_from(&[
            ("ACCOUNTS_ISSUER", "https://accounts.example"),
            ("ACCOUNTS_CLIENT_ID", "daibx"),
            ("ACCOUNTS_CLIENT_SECRET", "client-secret"),
        ]))
        .expect("the settings should parse");

        assert!(!format!("{accounts_settings:?}").contains("client-secret"));
    }
}
