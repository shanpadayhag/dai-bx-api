use std::collections::BTreeMap;

use crate::documents::{code_spans, link_targets, read_document, risk_ids, table_rows};

const SHORTEST_REASON_LENGTH: usize = 20;

pub fn annex_a_control_numbers() -> Vec<String> {
    [(5, 37), (6, 8), (7, 14), (8, 34)]
        .into_iter()
        .flat_map(|(theme, control_count)| {
            (1..=control_count).map(move |control| format!("{theme}.{control}"))
        })
        .collect()
}

fn points_to_evidence(where_or_why: &str) -> bool {
    !link_targets(where_or_why).is_empty() || !code_spans(where_or_why).is_empty()
}

fn row_problem(cells: &[&str]) -> Option<String> {
    let [control_number, label, status, where_or_why] = cells else {
        return Some(format!("{} should have four cells", cells[0]));
    };
    let is_complete = !label.is_empty()
        && match *status {
            "In place" => points_to_evidence(where_or_why),
            "Partly in place" | "Accepted risk" => !risk_ids(where_or_why).is_empty(),
            "Not applicable" => where_or_why.len() >= SHORTEST_REASON_LENGTH,
            _ => false,
        };
    (!is_complete).then(|| format!("{control_number} is incomplete: {status}: {where_or_why}"))
}

fn statement_problems(statement: &str) -> Vec<String> {
    let rows = table_rows(statement, "Control");
    let mut listed_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for row in &rows {
        *listed_counts.entry(row[0]).or_default() += 1;
    }
    let mut problems: Vec<String> = rows.iter().filter_map(|row| row_problem(row)).collect();
    for control_number in annex_a_control_numbers() {
        match listed_counts.remove(control_number.as_str()) {
            Some(1) => {}
            Some(listed_count) => {
                problems.push(format!("{control_number} is listed {listed_count} times"));
            }
            None => problems.push(format!("{control_number} is missing")),
        }
    }
    problems.extend(
        listed_counts
            .into_keys()
            .map(|unknown_number| format!("{unknown_number} is not a control")),
    );
    problems
}

fn statement() -> String {
    read_document("docs/compliance/statement-of-applicability.md")
}

#[test]
fn every_annex_a_control_has_a_status_and_its_proof() {
    assert_eq!(annex_a_control_numbers().len(), 93);
    assert_eq!(statement_problems(&statement()), Vec::<String>::new());
}

#[test]
fn a_control_taken_out_is_noticed() {
    let shortened_statement: String = statement()
        .lines()
        .filter(|line| !line.starts_with("| 8.13 |"))
        .map(|line| format!("{line}\n"))
        .collect();

    assert_eq!(
        statement_problems(&shortened_statement),
        vec!["8.13 is missing"]
    );
}

#[test]
fn a_status_without_its_proof_is_noticed() {
    for (status, where_or_why) in [
        ("In place", "trust us"),
        ("Partly in place", "[a link](isms.md) but no risk"),
        ("Accepted risk", "nobody wrote it down"),
        ("Not applicable", "no"),
        ("Done", "[a link](isms.md)"),
    ] {
        assert!(row_problem(&["5.1", "Policies", status, where_or_why]).is_some());
    }
}
