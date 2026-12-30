use std::fs;
use std::path::Path;

use crate::documents::{
    code_spans, link_targets, markdown_paths_under, public_document_paths, repository_root,
};

const REPOSITORY_FOLDERS: [&str; 6] = [".cargo/", ".github/", "docs/", "ops/", "src/", "tests/"];

fn is_outside_the_repository(target: &str) -> bool {
    target.starts_with('#') || target.starts_with("web:") || target.contains("://")
}

fn broken_links(document_path: &Path) -> Vec<String> {
    let document = fs::read_to_string(document_path).expect("a readable document");
    let folder = document_path.parent().expect("a folder");
    link_targets(&document)
        .into_iter()
        .filter(|target| !is_outside_the_repository(target) && !target.starts_with("mailto:"))
        .filter(|target| {
            let file_target = target.split('#').next().unwrap_or_default();
            !folder.join(file_target).exists()
        })
        .map(|target| format!("{}: {target}", document_path.display()))
        .collect()
}

fn missing_paths(document_path: &Path) -> Vec<String> {
    let document = fs::read_to_string(document_path).expect("a readable document");
    code_spans(&document)
        .into_iter()
        .filter(|span| {
            REPOSITORY_FOLDERS
                .iter()
                .any(|folder| span.starts_with(folder))
        })
        .filter(|span| !repository_root().join(span).exists())
        .map(|span| format!("{}: {span}", document_path.display()))
        .collect()
}

#[test]
fn every_relative_link_opens_a_file() {
    let broken: Vec<String> = public_document_paths()
        .iter()
        .flat_map(|document_path| broken_links(document_path))
        .collect();

    assert_eq!(broken, Vec::<String>::new());
}

#[test]
fn every_path_named_as_evidence_exists() {
    let missing: Vec<String> = markdown_paths_under(&repository_root().join("docs/compliance"))
        .iter()
        .flat_map(|document_path| missing_paths(document_path))
        .collect();

    assert_eq!(missing, Vec::<String>::new());
}
