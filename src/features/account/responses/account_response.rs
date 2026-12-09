use serde::Serialize;

use crate::features::account::entities::account_profile::{AccentColor, AccountProfile, ThemeMode};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountResponse {
    pub name: String,
    pub email: String,
    pub accent_color: AccentColor,
    pub theme: ThemeMode,
    pub manage_url: String,
}

impl AccountResponse {
    pub fn new(account_profile: AccountProfile, manage_url: String) -> Self {
        Self {
            name: account_profile.name,
            email: account_profile.email,
            accent_color: account_profile.accent_color,
            theme: account_profile.theme,
            manage_url,
        }
    }
}
