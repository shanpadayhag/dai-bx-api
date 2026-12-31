use crate::documents::read_document;

fn alarms_created_by(setup_script: &str) -> Vec<&str> {
    setup_script
        .lines()
        .filter_map(|line| {
            line.strip_prefix("create_alarm ")
                .or_else(|| line.strip_prefix("create_function_alarm "))
        })
        .filter_map(|arguments| arguments.split_whitespace().next())
        .collect()
}

fn sorted(mut names: Vec<&str>) -> Vec<&str> {
    names.sort_unstable();
    names
}

#[test]
fn every_alarm_has_a_runbook_section_and_is_checked() {
    let setup_script = read_document("ops/set-up-alarms.sh");
    let runbook = read_document("docs/runbook.md");
    let control_check = read_document("ops/check-controls.sh");
    let alarm_names = sorted(alarms_created_by(&setup_script));

    let runbook_sections = runbook
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .filter(|heading| heading.starts_with("daibx-"))
        .collect();
    let checked_names = control_check
        .lines()
        .find_map(|line| line.strip_prefix("readonly ALARM_NAMES="))
        .unwrap_or_default()
        .trim_matches('"')
        .split_whitespace()
        .collect();

    assert_eq!(alarm_names.len(), 9);
    assert_eq!(sorted(runbook_sections), alarm_names);
    assert_eq!(sorted(checked_names), alarm_names);
}
