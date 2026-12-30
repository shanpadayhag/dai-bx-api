use std::fs;

use crate::documents::public_document_paths;

const RESERVED_WORDS: [&str; 3] = ["certified", "certificate of compliance", "compliant"];

fn claims_a_certificate(sentence: &str) -> bool {
    let lowercase_sentence = sentence.to_lowercase();
    RESERVED_WORDS
        .iter()
        .any(|word| lowercase_sentence.contains(word))
        && !lowercase_sentence.contains("not ")
}

#[test]
fn no_public_document_claims_a_certificate() {
    let claims: Vec<String> = public_document_paths()
        .iter()
        .flat_map(|document_path| {
            let document = fs::read_to_string(document_path).expect("a readable document");
            document
                .split_inclusive(['.', '\n'])
                .filter(|sentence| claims_a_certificate(sentence))
                .map(|sentence| format!("{}: {sentence}", document_path.display()))
                .collect::<Vec<String>>()
        })
        .collect();

    assert_eq!(claims, Vec::<String>::new());
}

#[test]
fn a_claim_is_noticed_and_a_denial_is_not() {
    assert!(claims_a_certificate("DaiBX is ISO 27001 certified."));
    assert!(!claims_a_certificate("DaiBX is not ISO 27001 certified."));
}
