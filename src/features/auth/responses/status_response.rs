use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub status: &'static str,
}

impl StatusResponse {
    pub fn refreshed() -> Self {
        Self {
            status: "refreshed",
        }
    }
}
