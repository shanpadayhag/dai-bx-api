use crate::documents::{read_document, table_rows};
use crate::statement_of_applicability::annex_a_control_numbers;

fn common_criteria() -> Vec<String> {
    [5, 3, 4, 2, 3, 8, 5, 1, 2]
        .into_iter()
        .zip(1..)
        .flat_map(|(criterion_count, series)| {
            (1..=criterion_count).map(move |criterion| format!("CC{series}.{criterion}"))
        })
        .collect()
}

#[test]
fn every_common_criterion_is_mapped_or_explained() {
    let crosswalk = read_document("docs/compliance/soc2-crosswalk.md");
    let rows = table_rows(&crosswalk, "Criterion");
    let control_numbers = annex_a_control_numbers();

    let listed_criteria: Vec<&str> = rows.iter().map(|row| row[0]).collect();
    assert_eq!(common_criteria().len(), 33);
    assert_eq!(listed_criteria, common_criteria());
    for row in &rows {
        let [criterion, label, status, controls, note] = row.as_slice() else {
            panic!("{} should have five cells", row[0]);
        };
        assert!(!label.is_empty(), "{criterion} has no label");
        match *status {
            "Covered" => {}
            "Partly covered" | "Not met" => {
                assert!(!note.is_empty(), "{criterion} needs a reason");
            }
            _ => panic!("{criterion} has an unknown status: {status}"),
        }
        if *status == "Not met" && controls.is_empty() {
            continue;
        }
        for control in controls.split(", ") {
            assert!(
                control_numbers.iter().any(|number| number == control),
                "{criterion} names {control}, which is not a control"
            );
        }
    }
}
