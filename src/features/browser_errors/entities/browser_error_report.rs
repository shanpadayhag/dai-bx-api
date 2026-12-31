use serde::Deserialize;

use crate::features::browser_errors::error::BrowserErrorReportError;

const UNLISTED_KIND: &str = "Error";
const KNOWN_KINDS: &[&str] = &[
    "AggregateError",
    "ChunkLoadError",
    "DOMException",
    "EvalError",
    "RangeError",
    "ReferenceError",
    "SyntaxError",
    "TypeError",
    "URIError",
];
const KNOWN_PAGES: &[&str] = &[
    "/activity",
    "/board",
    "/calendar",
    "/settings",
    "/tasks",
    "/today",
];
const SCRIPT_FOLDER: &str = "/_next/static/chunks/";
const MAX_SCRIPT_NAME_LENGTH: usize = 80;
const MAX_VERSION_PART_LENGTH: usize = 4;
const MAX_FRAMES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptPosition {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct BrowserErrorReport<'a> {
    pub kind: &'static str,
    pub page: &'static str,
    pub version: &'a str,
    frames: &'a [ScriptPosition],
}

impl<'a> BrowserErrorReport<'a> {
    pub fn parse(
        kind: &str,
        page: &str,
        version: &'a str,
        frames: &'a [ScriptPosition],
    ) -> Result<Self, BrowserErrorReportError> {
        let known_page =
            find_listed(KNOWN_PAGES, page).ok_or(BrowserErrorReportError::UnknownPage)?;
        if !is_version(version) {
            return Err(BrowserErrorReportError::InvalidVersion);
        }
        if frames.len() > MAX_FRAMES {
            return Err(BrowserErrorReportError::TooManyFrames);
        }
        if !frames.iter().all(|frame| is_own_script(&frame.file)) {
            return Err(BrowserErrorReportError::UnknownFile);
        }
        Ok(Self {
            kind: find_listed(KNOWN_KINDS, kind).unwrap_or(UNLISTED_KIND),
            page: known_page,
            version,
            frames,
        })
    }

    pub fn frames_text(&self) -> String {
        self.frames
            .iter()
            .map(|frame| format!("{}:{}:{}", frame.file, frame.line, frame.column))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn find_listed(listed_names: &[&'static str], sent_name: &str) -> Option<&'static str> {
    listed_names
        .iter()
        .find(|listed_name| **listed_name == sent_name)
        .copied()
}

fn is_version(sent_version: &str) -> bool {
    let mut version_parts = sent_version.split('.');
    version_parts
        .by_ref()
        .take(3)
        .filter(|version_part| is_version_part(version_part))
        .count()
        == 3
        && version_parts.next().is_none()
}

fn is_version_part(version_part: &str) -> bool {
    (1..=MAX_VERSION_PART_LENGTH).contains(&version_part.len())
        && version_part.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_own_script(sent_file: &str) -> bool {
    sent_file
        .strip_prefix(SCRIPT_FOLDER)
        .and_then(|script_name| script_name.strip_suffix(".js"))
        .is_some_and(|script_name| {
            (1..=MAX_SCRIPT_NAME_LENGTH).contains(&script_name.len())
                && script_name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._~-".contains(&byte))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame_in(file: &str) -> ScriptPosition {
        ScriptPosition {
            file: String::from(file),
            line: 1,
            column: 4821,
        }
    }

    #[test]
    fn keeps_a_listed_kind_and_calls_any_other_one_error() {
        let listed = BrowserErrorReport::parse("TypeError", "/board", "3.14.0", &[]);
        let unlisted = BrowserErrorReport::parse("my secret note", "/board", "3.14.0", &[]);

        assert_eq!(listed.expect("it should parse").kind, "TypeError");
        assert_eq!(unlisted.expect("it should parse").kind, "Error");
    }

    #[test]
    fn refuses_a_page_that_is_not_in_the_app() {
        for page in [
            "/board/42",
            "/boards",
            "",
            "/board?card=42",
            "https://x.test",
        ] {
            assert_eq!(
                BrowserErrorReport::parse("Error", page, "3.14.0", &[]),
                Err(BrowserErrorReportError::UnknownPage),
                "{page}"
            );
        }
    }

    #[test]
    fn refuses_a_version_that_is_not_three_numbers() {
        for version in ["3.14", "3.14.0.1", "3.14.x", "3.14.00000", "", "3..0"] {
            assert_eq!(
                BrowserErrorReport::parse("Error", "/board", version, &[]),
                Err(BrowserErrorReportError::InvalidVersion),
                "{version}"
            );
        }
    }

    #[test]
    fn refuses_a_file_that_is_not_one_of_ours() {
        let too_long_file = format!("{SCRIPT_FOLDER}{}.js", "a".repeat(81));
        for file in [
            "https://x.test/_next/static/chunks/ab.js",
            "/_next/static/chunks/a note.js",
            "/_next/static/chunks/../../ab.js",
            "/_next/static/chunks/.js",
            "/_next/static/chunks/ab.css",
            "/ab.js",
            &too_long_file,
        ] {
            assert_eq!(
                BrowserErrorReport::parse("Error", "/board", "3.14.0", &[frame_in(file)]),
                Err(BrowserErrorReportError::UnknownFile),
                "{file}"
            );
        }
    }

    #[test]
    fn keeps_ten_frames_and_refuses_eleven() {
        let frames = vec![frame_in("/_next/static/chunks/0a~b-c_1.js"); 11];

        let ten_frames = BrowserErrorReport::parse("Error", "/board", "3.14.0", &frames[..10]);
        let eleven_frames = BrowserErrorReport::parse("Error", "/board", "3.14.0", &frames);

        assert!(
            ten_frames
                .expect("ten should fit")
                .frames_text()
                .starts_with("/_next/static/chunks/0a~b-c_1.js:1:4821 /_next")
        );
        assert_eq!(eleven_frames, Err(BrowserErrorReportError::TooManyFrames));
    }
}
