//! Shared fixtures for the wasm facade tests.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use lorcana_core::schema::CardDefinition;

pub const CATALOG_JSON: &str = include_str!("../fixtures/tiny-catalog.json");

/// The tiny catalog: four vanilla Set-1 characters, two inks.
pub fn catalog() -> Vec<CardDefinition> {
    serde_json::from_str(CATALOG_JSON).expect("tiny catalog parses")
}

/// Two mirrored seats of a twenty-card deck.
pub fn seat_json() -> String {
    let deck: Vec<String> = ["abu-mischievous-monkey", "aladdin-cornered-swordsman"]
        .iter()
        .flat_map(|slug| std::iter::repeat((*slug).to_owned()).take(10))
        .collect();
    serde_json::to_string(&vec![
        serde_json::json!({ "player": 1, "deck": deck, "inks": ["Ruby", "Steel"] }),
        serde_json::json!({ "player": 2, "deck": deck, "inks": ["Ruby", "Steel"] }),
    ])
    .expect("seats serialize")
}
