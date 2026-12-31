use std::time::Duration;

use futures_util::future::join_all;
use reqwest::Client;

use crate::features::uptime::data_sources::http::page_source::PageSource;
use crate::features::uptime::entities::page_down::PageDown;
use crate::features::uptime::entities::watched_page::WatchedPage;

pub struct FindPagesDown<'a> {
    page_source: PageSource<'a>,
    second_look_delay: Duration,
}

impl<'a> FindPagesDown<'a> {
    pub fn new(http_client: &'a Client, second_look_delay: Duration) -> Self {
        Self {
            page_source: PageSource::new(http_client),
            second_look_delay,
        }
    }

    pub async fn execute(&self, watched_pages: &[WatchedPage]) -> Vec<PageDown> {
        join_all(
            watched_pages
                .iter()
                .map(|watched_page| self.look_twice(watched_page)),
        )
        .await
        .into_iter()
        .flatten()
        .collect()
    }

    async fn look_twice(&self, watched_page: &WatchedPage) -> Option<PageDown> {
        if self.page_source.check(watched_page).await.is_ok() {
            return None;
        }
        tokio::time::sleep(self.second_look_delay).await;
        self.page_source
            .check(watched_page)
            .await
            .err()
            .map(|reason| PageDown {
                address: watched_page.address.clone(),
                reason,
            })
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::http_client::build_http_client;
    use crate::features::uptime::entities::page_down::PageDownReason;

    fn watched_page(address: String) -> WatchedPage {
        WatchedPage {
            address,
            expected_text: String::from("DaiBX"),
        }
    }

    async fn find_pages_down(watched_pages: &[WatchedPage]) -> Vec<PageDown> {
        FindPagesDown::new(&build_http_client(), Duration::ZERO)
            .execute(watched_pages)
            .await
    }

    async fn site_answering(page_responses: &[(&str, ResponseTemplate)]) -> MockServer {
        let site = MockServer::start().await;
        for (page_path, page_response) in page_responses {
            Mock::given(path(*page_path))
                .respond_with(page_response.clone())
                .mount(&site)
                .await;
        }
        site
    }

    #[tokio::test]
    async fn names_only_the_pages_that_are_down_and_why() {
        let site = site_answering(&[
            (
                "/up",
                ResponseTemplate::new(200).set_body_string("Welcome to DaiBX"),
            ),
            (
                "/broken",
                ResponseTemplate::new(500).set_body_string("DaiBX"),
            ),
            (
                "/other",
                ResponseTemplate::new(200).set_body_string("Something else"),
            ),
        ])
        .await;
        let addresses =
            ["/up", "/broken", "/other"].map(|page_path| format!("{}{page_path}", site.uri()));

        assert_eq!(
            find_pages_down(&addresses.clone().map(watched_page)).await,
            vec![
                PageDown {
                    address: addresses[1].clone(),
                    reason: PageDownReason::Status(500),
                },
                PageDown {
                    address: addresses[2].clone(),
                    reason: PageDownReason::TextMissing,
                },
            ]
        );
    }

    #[tokio::test]
    async fn a_site_nobody_answers_for_is_down() {
        let address = String::from("http://127.0.0.1:1/");

        assert_eq!(
            find_pages_down(&[watched_page(address.clone())]).await,
            vec![PageDown {
                address,
                reason: PageDownReason::NotReached,
            }]
        );
    }

    #[tokio::test]
    async fn one_failed_look_is_not_enough() {
        let site = MockServer::start().await;
        Mock::given(path("/"))
            .respond_with(ResponseTemplate::new(502))
            .up_to_n_times(1)
            .mount(&site)
            .await;
        Mock::given(path("/"))
            .respond_with(ResponseTemplate::new(200).set_body_string("DaiBX"))
            .mount(&site)
            .await;

        assert_eq!(
            find_pages_down(&[watched_page(format!("{}/", site.uri()))]).await,
            Vec::new()
        );
    }
}
