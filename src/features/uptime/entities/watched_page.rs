const PAGE_SEPARATOR: char = ';';
const WATCH_INTERVAL_MINUTES: u64 = 5;
const SECONDS_PER_MINUTE: u64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedPage {
    pub address: String,
    pub expected_text: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("each watched page needs an address and the text it must contain")]
pub struct WatchedPagesError;

pub fn parse_watched_pages(pages_text: &str) -> Result<Vec<WatchedPage>, WatchedPagesError> {
    pages_text
        .split(PAGE_SEPARATOR)
        .map(str::trim)
        .filter(|page_text| !page_text.is_empty())
        .map(|page_text| {
            let (address, expected_text) = page_text.split_once(' ').ok_or(WatchedPagesError)?;
            if !address.starts_with("https://") && !address.starts_with("http://") {
                return Err(WatchedPagesError);
            }
            Ok(WatchedPage {
                address: address.to_owned(),
                expected_text: expected_text.trim().to_owned(),
            })
        })
        .collect()
}

pub const fn is_watch_minute(unix_seconds: u64) -> bool {
    (unix_seconds / SECONDS_PER_MINUTE).is_multiple_of(WATCH_INTERVAL_MINUTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_page_with_the_text_it_must_contain() {
        assert_eq!(
            parse_watched_pages(
                r#"https://site.test/ DaiBX; https://site.test/health "status":"ok"; https://accounts.test/sign-in Sign in;"#
            ),
            Ok(vec![
                WatchedPage {
                    address: String::from("https://site.test/"),
                    expected_text: String::from("DaiBX"),
                },
                WatchedPage {
                    address: String::from("https://site.test/health"),
                    expected_text: String::from(r#""status":"ok""#),
                },
                WatchedPage {
                    address: String::from("https://accounts.test/sign-in"),
                    expected_text: String::from("Sign in"),
                },
            ])
        );
    }

    #[test]
    fn watches_nothing_when_no_page_is_named() {
        assert_eq!(parse_watched_pages("  "), Ok(Vec::new()));
    }

    #[test]
    fn refuses_a_page_without_an_address_or_a_text() {
        for pages_text in ["https://site.test/", "site.test DaiBX"] {
            assert_eq!(parse_watched_pages(pages_text), Err(WatchedPagesError));
        }
    }

    #[test]
    fn looks_once_in_five_minutes() {
        let looked_count = (0..60)
            .filter(|minute| is_watch_minute(minute * SECONDS_PER_MINUTE + 7))
            .count();

        assert_eq!(looked_count, 12);
    }
}
