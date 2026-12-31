use std::time::Duration;

use reqwest::Client;

use crate::features::uptime::entities::page_down::PageDownReason;
use crate::features::uptime::entities::watched_page::WatchedPage;

const PAGE_TIMEOUT: Duration = Duration::from_secs(10);

pub struct PageSource<'a> {
    http_client: &'a Client,
}

impl<'a> PageSource<'a> {
    pub fn new(http_client: &'a Client) -> Self {
        Self { http_client }
    }

    pub async fn check(&self, watched_page: &WatchedPage) -> Result<(), PageDownReason> {
        let page_response = self
            .http_client
            .get(&watched_page.address)
            .timeout(PAGE_TIMEOUT)
            .send()
            .await
            .map_err(|_| PageDownReason::NotReached)?;
        if !page_response.status().is_success() {
            return Err(PageDownReason::Status(page_response.status().as_u16()));
        }
        let page_text = page_response
            .text()
            .await
            .map_err(|_| PageDownReason::NotReached)?;
        if page_text.contains(&watched_page.expected_text) {
            Ok(())
        } else {
            Err(PageDownReason::TextMissing)
        }
    }
}
