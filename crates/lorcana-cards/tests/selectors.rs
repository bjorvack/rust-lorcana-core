//! Named-selector parsing at the RON layer (simplify-card-expression-schema
//! task 1.1): a bare selector name expands to the identical explicit query,
//! an unknown name fails naming the selector, and explicit queries keep
//! parsing with unknown-field rejection.

use lorcana_core::expression::values::{CardQuery, KindFilter, PlayerRef, Zone};

#[test]
fn named_selector_expands_to_the_identical_explicit_query() {
    let selector: CardQuery = ron::from_str("OpposingCharacter").expect("selector parses");
    let explicit: CardQuery =
        ron::from_str("CardQuery(zone: Play, owner: Opponent, card_type: Character)")
            .expect("explicit parses");
    assert_eq!(selector, explicit, "the selector is sugar for the explicit query");
}

#[test]
fn unknown_selector_name_fails_naming_the_selector() {
    let error = ron::from_str::<CardQuery>("EveryCharacter").expect_err("unknown selector");
    let message = error.to_string();
    assert!(message.contains("EveryCharacter"), "{message}");
}

#[test]
fn explicit_queries_keep_unknown_field_rejection() {
    let explicit: CardQuery =
        ron::from_str("CardQuery(zone: Play, owner: Any, card_type: Character)")
            .expect("explicit parses");
    assert_eq!(explicit.zone, Zone::Play);
    assert_eq!(explicit.owner, PlayerRef::Any);
    assert_eq!(explicit.card_type, KindFilter::Character);
    assert!(ron::from_str::<CardQuery>("CardQuery(zone: Play, owner: Any, nope: 1)").is_err());
}
