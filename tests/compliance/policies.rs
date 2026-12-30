use jiff::civil::Date;

use crate::documents::read_document;

const LONGEST_POLICY_LINE_COUNT: usize = 60;
const POLICY_NAMES: [&str; 8] = [
    "access-control",
    "backup",
    "change-management",
    "cryptography",
    "data-retention",
    "incident-response",
    "information-security",
    "secure-development",
];

fn field<'a>(policy: &'a str, field_name: &str) -> &'a str {
    policy
        .lines()
        .find_map(|line| line.strip_prefix(&format!("- **{field_name}:** ")))
        .unwrap_or_default()
}

fn date_field(policy: &str, field_name: &str) -> Date {
    field(policy, field_name)
        .parse()
        .unwrap_or_else(|error| panic!("{field_name} should be a date: {error}"))
}

#[test]
fn each_policy_has_an_owner_and_its_dates_and_fits_a_page() {
    for policy_name in POLICY_NAMES {
        let policy = read_document(&format!("docs/compliance/policies/{policy_name}.md"));

        assert!(!field(&policy, "Owner").is_empty(), "{policy_name}");
        assert!(
            date_field(&policy, "Version") < date_field(&policy, "Next review"),
            "{policy_name}"
        );
        assert!(
            policy.lines().count() <= LONGEST_POLICY_LINE_COUNT,
            "{policy_name}"
        );
    }
}
