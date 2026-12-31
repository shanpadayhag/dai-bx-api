use data_encoding::HEXLOWER;
use sha2::{Digest, Sha256};

use crate::documents::{read_document, table_rows};

const RECORDED_NAMES_FINGERPRINT: &str = "d8fe387108277082";

fn recorded_names(gdpr_notes: &str) -> Vec<String> {
    let mut names: Vec<String> = ["Data", "Service", "Cookie"]
        .into_iter()
        .flat_map(|first_heading| table_rows(gdpr_notes, first_heading))
        .filter(|cells| cells.len() == 3)
        .map(|cells| {
            cells[0]
                .split([':', '('])
                .next()
                .unwrap_or_default()
                .trim()
                .trim_matches('`')
                .to_owned()
        })
        .collect();
    names.sort_unstable();
    names
}

fn fingerprint(names: &[String]) -> String {
    let mut digest_text = HEXLOWER.encode(&Sha256::digest(names.join("\n")));
    digest_text.truncate(16);
    digest_text
}

#[test]
fn the_privacy_page_was_updated_with_the_privacy_record() {
    let names = recorded_names(&read_document("docs/security/gdpr-notes.md"));

    assert!(names.contains(&String::from("Nightly backup")));
    assert_eq!(
        fingerprint(&names),
        RECORDED_NAMES_FINGERPRINT,
        "change the web app's privacy page too, then the fingerprint in both repos: {names:#?}"
    );
}
