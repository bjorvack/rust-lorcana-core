//! Named-selector parsing at the RON layer (simplify-card-expression-schema
//! task 1.1): a bare selector name expands to the identical explicit query,
//! an unknown name fails naming the selector, and explicit queries keep
//! parsing with unknown-field rejection.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use lorcana_core::expression::values::{
    selector_query, CardQuery, KindFilter, NamedSelector, PlayerRef, StateFilter, Zone,
};

/// A minimal valid set manifest for one-off registry builds.
pub(crate) fn support_manifest() -> lorcana_core::schema::SetDef {
    lorcana_core::schema::SetDef {
        schema_version: lorcana_core::schema::SchemaVersion::CURRENT,
        number: lorcana_core::schema::SetNumber::new(1).expect("set"),
        code: None,
        name: "Test Set".to_owned(),
        release_date: "2023-08-18".to_owned(),
        expected_gameplay_cards: None,
    }
}

#[test]
fn named_selector_expands_to_the_identical_explicit_query() {
    let selector: CardQuery = ron::from_str("OpposingCharacter").expect("selector parses");
    let explicit: CardQuery =
        ron::from_str("CardQuery(zone: Play, owner: Opponent, card_type: Character)")
            .expect("explicit parses");
    assert_eq!(selector, explicit, "the selector is sugar for the explicit query");
}

#[test]
fn queries_equal_to_a_selector_serialize_as_its_name() {
    for selector in NamedSelector::ALL {
        let query = selector_query(selector.name()).expect("expands");
        let written = ron::to_string(&query).expect("serializes");
        assert_eq!(written, selector.name());
        let read: CardQuery = ron::from_str(&written).expect("reads back");
        assert_eq!(read, query);
    }
    // A narrowed query is no selector and keeps the explicit form.
    let mut narrowed = selector_query("OpposingCharacter").expect("expands");
    narrowed.state = Some(StateFilter::Damaged);
    let written = ron::to_string(&narrowed).expect("serializes");
    assert!(written.starts_with("CardQuery("), "{written}");
    let read: CardQuery = ron::from_str(&written).expect("reads back");
    assert_eq!(read, narrowed);
}

#[test]
fn unknown_selector_name_fails_naming_the_selector() {
    let error = ron::from_str::<CardQuery>("EveryCharacter").expect_err("unknown selector");
    let message = error.to_string();
    assert!(message.contains("EveryCharacter"), "{message}");
}

#[test]
fn placeholders_are_visible_data_for_the_loader_and_the_engine() {
    // A card with a placeholder loads leniently, reports the placeholder
    // with the card and ability name, and is rejected at game setup.
    let placeholder = "CardFile(schema_version:2,definition:CardDefinition(id:\"placeholder-sample-busy\",name:CardName(name:\"Placeholder Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Character(version:\"Busy\",strength:2,willpower:2,lore:1),classifications:[],abilities:[Unencoded(name:\"CEASELESS WORKER\",kind:Triggered,text:\"Whenever one of your Broom characters is banished in a challenge, you may return that card to your hand.\")]))";
    let card: lorcana_core::schema::CardFile =
        ron::from_str(placeholder).expect("placeholder parses");
    let printings = lorcana_core::schema::PrintingsFile {
        schema_version: lorcana_core::schema::SchemaVersion::CURRENT,
        printings: vec![lorcana_core::schema::PrintingEntry {
            definition: "placeholder-sample-busy".parse().expect("id"),
            collector_number: "001".to_owned(),
            rarity: lorcana_core::schema::Rarity::Common,
            language: "en".to_owned(),
        }],
    };

    // Strict loading reports the placeholder as the only failure.
    let files = vec![(std::path::PathBuf::from("cards/placeholder-sample-busy.ron"), card.clone())];
    let manifest = support_manifest();
    let strict = lorcana_cards::registry::CardRegistry::build_with(
        &files,
        &[(std::path::PathBuf::from("sets/set-1.ron"), manifest.clone())],
        &[(std::path::PathBuf::from("sets/set-1-printings.ron"), printings.clone())],
        lorcana_cards::registry::Strictness::Strict,
    );
    let errors = strict.expect_err("strict build fails on the placeholder");
    assert!(
        errors
            .iter()
            .all(|d| d.code == lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility),
        "only placeholder diagnostics are reported: {errors:?}"
    );
    assert!(
        errors[0].message.contains("CEASELESS WORKER"),
        "the diagnostic names the ability: {}",
        errors[0].message
    );

    // Lenient loading succeeds so an in-progress set can be tested.
    let lenient = lorcana_cards::registry::CardRegistry::build_with(
        &files,
        &[(std::path::PathBuf::from("sets/set-1.ron"), manifest)],
        &[(std::path::PathBuf::from("sets/set-1-printings.ron"), printings)],
        lorcana_cards::registry::Strictness::Lenient,
    )
    .expect("lenient build tolerates the placeholder");
    assert!(lenient.definition(&"placeholder-sample-busy".parse().expect("id")).is_some());

    // Game setup rejects a deck containing the placeholder, naming the
    // card and ability, and creates no game state.
    let error = lorcana_core::turn::TurnMachine::setup(
        7,
        &[lorcana_core::state::Player::new(lorcana_core::state::PlayerId::new(1))],
        vec![card.definition],
        &std::collections::BTreeMap::from([(
            lorcana_core::state::PlayerId::new(1),
            vec!["placeholder-sample-busy".parse().expect("id"); 10],
        )]),
    )
    .expect_err("setup rejects placeholders");
    let lorcana_core::turn::TurnError::State(error) = error else {
        panic!("expected a state error, got {error:?}");
    };
    let message = error.to_string();
    assert!(
        message.contains("placeholder-sample") && message.contains("CEASELESS WORKER"),
        "the typed error names the card and ability: {message}"
    );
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

#[test]
fn not_card_type_round_trips_through_the_canonical_option_form() {
    let mut query = selector_query("OpposingCharacter").expect("expands");
    query.not_card_type = Some(KindFilter::Item);
    let written = ron::to_string(&query).expect("serializes");
    // The serializer writes the field as `Option<&KindFilter>`, so the
    // canonical form carries the `Some(..)` wrapper.
    assert!(written.contains("Some(Item)"), "{written}");
    let read: CardQuery = ron::from_str(&written).expect("canonical form parses back");
    assert_eq!(read, query);
}
