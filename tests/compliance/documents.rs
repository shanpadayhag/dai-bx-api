use std::fs;
use std::path::{Path, PathBuf};

pub fn repository_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

pub fn read_document(relative_path: &str) -> String {
    let document_path = repository_root().join(relative_path);
    fs::read_to_string(&document_path)
        .unwrap_or_else(|error| panic!("{} should be readable: {error}", document_path.display()))
}

pub fn markdown_paths_under(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{} should be a folder: {error}", folder.display()))
        .map(|folder_entry| folder_entry.expect("a readable folder entry").path())
        .flat_map(|entry_path| {
            if entry_path.is_dir() {
                markdown_paths_under(&entry_path)
            } else if entry_path.extension().is_some_and(|name| name == "md") {
                vec![entry_path]
            } else {
                Vec::new()
            }
        })
        .collect()
}

pub fn public_document_paths() -> Vec<PathBuf> {
    let root_documents = ["README.md", "SECURITY.md", "CONTRIBUTING.md"]
        .map(|document_name| repository_root().join(document_name));
    let mut document_paths = markdown_paths_under(&repository_root().join("docs"));
    document_paths.extend(root_documents);
    document_paths
}

pub fn table_rows<'a>(document: &'a str, first_heading: &str) -> Vec<Vec<&'a str>> {
    let mut is_inside_table = false;
    let mut rows = Vec::new();
    for line in document.lines() {
        let Some(row_text) = line
            .strip_prefix('|')
            .and_then(|rest| rest.trim_end().strip_suffix('|'))
        else {
            is_inside_table = false;
            continue;
        };
        let cells: Vec<&str> = row_text.split('|').map(str::trim).collect();
        if cells[0] == first_heading {
            is_inside_table = true;
        } else if is_inside_table && !cells[0].starts_with("---") {
            rows.push(cells);
        }
    }
    rows
}

pub fn risk_ids(text: &str) -> Vec<&str> {
    text.match_indices("R-")
        .filter_map(|(start_index, _)| text.get(start_index..start_index + 4))
        .filter(|risk_id| risk_id[2..].bytes().all(|digit| digit.is_ascii_digit()))
        .collect()
}

pub fn link_targets(text: &str) -> Vec<&str> {
    text.split("](")
        .skip(1)
        .filter_map(|rest| rest.split_once(')').map(|(target, _)| target))
        .collect()
}

pub fn code_spans(text: &str) -> Vec<&str> {
    text.split('`').skip(1).step_by(2).collect()
}
