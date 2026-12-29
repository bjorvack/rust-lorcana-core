//! The dynamic cost filter's canonical-format compatibility (the
//! `add-dynamic-cost-filter` change, spec scenario "The
//! fixed-threshold filter is unchanged" plus the CLI round-trip scenario):
//! committed card data using the fixed-threshold cost filter parses and
//! reformats byte-identically — the new `dynamic_cost` field never
//! appears — and a definition carrying the dynamic filter formats to the
//! same canonical shape it parses from.

use std::path::Path;

use lorcana_cards::format::format_card_file_text;

/// The committed fixed-threshold shape (Befuddle et al.): the query
/// carries `cost` only.
const FIXED_FILTER_CARD: &str = r#"CardFile(
    schema_version: 2,
    definition: CardDefinition(
        id: "fmt-cost-filter-sample",
        name: CardName(
            name: "Cost Filter Sample",
            also_named: [],
        ),
        inks: [
            Emerald,
        ],
        cost: 3,
        inkable: false,
        kind: Action(
            song: false,
        ),
        classifications: [],
        text: "Return each character with cost 2 or less to their player\'s hand.",
        effects: [
            MoveCards(
                selection: CardSelection(
                    query: CardQuery(
                        zone: Play,
                        owner: Any,
                        card_type: Any,
                        cost: Some(PrintedCostFilter(
                            op: LessOrEqual,
                            value: 2,
                        )),
                    ),
                    quantity: AllMatching,
                    chooser: Controller,
                    visibility: Public,
                    distinct_by: CardInstance,
                ),
                destination: Hand,
                placement: Top,
                destination_owner: CardOwner,
                enter_exerted: false,
                bind: None,
            ),
        ],
    ),
)"#;

/// The dynamic form: the query carries `dynamic_cost` next to the fixed
/// sibling field, here the Magica-style "cost equal to or less than this
/// character's {S}" comparison.
const DYNAMIC_FILTER_CARD: &str = r#"CardFile(
    schema_version: 2,
    definition: CardDefinition(
        id: "fmt-dynamic-cost-sample",
        name: CardName(
            name: "Dynamic Cost Sample",
            also_named: [],
        ),
        inks: [
            Amethyst,
        ],
        cost: 4,
        inkable: true,
        kind: Character(
            version: "Thieving Sorceress",
            strength: 3,
            willpower: 4,
            lore: 2,
        ),
        classifications: [],
        text: "{E} — Return chosen item with cost equal to or less than this character\'s {S} to its player\'s hand.",
        abilities: [
            Activated(ActivatedAbility(
                id: "telekinesis",
                name: Some("TELEKINESIS"),
                text: Some("{E} — Return chosen item with cost equal to or less than this character\'s {S} to its player\'s hand."),
                cost: ExertSource,
                usage_policy: Unlimited,
                effect: MoveCards(
                    selection: CardSelection(
                        query: CardQuery(
                            zone: Play,
                            owner: Any,
                            card_type: Item,
                            dynamic_cost: Some(DynamicCostFilter(
                                op: LessOrEqual,
                                of: Source,
                                characteristic: Strength,
                            )),
                        ),
                        quantity: Exactly(1),
                        chooser: Controller,
                        visibility: Public,
                        distinct_by: CardInstance,
                    ),
                    destination: Hand,
                    placement: Top,
                    destination_owner: CardOwner,
                    enter_exerted: false,
                    bind: None,
                ),
            )),
        ],
    ),
)"#;

#[test]
fn a_fixed_cost_filter_card_reformats_byte_identically() {
    let path = Path::new("cards/fmt-cost-filter-sample.ron");
    let formatted = format_card_file_text(path, FIXED_FILTER_CARD).expect("formats");
    assert_eq!(formatted, FIXED_FILTER_CARD, "the committed shape is already canonical");
    assert!(
        !formatted.contains("dynamic_cost"),
        "the fixed-threshold form must not grow the new field"
    );
}

#[test]
fn a_dynamic_cost_filter_card_round_trips_through_the_canonical_layout() {
    let path = Path::new("cards/fmt-dynamic-cost-sample.ron");
    let formatted = format_card_file_text(path, DYNAMIC_FILTER_CARD).expect("formats");
    assert_eq!(
        formatted, DYNAMIC_FILTER_CARD,
        "the dynamic filter formats to the shape it parses from"
    );
    // Stability: reformatting the canonical output changes nothing.
    let again = format_card_file_text(path, &formatted).expect("reformats");
    assert_eq!(again, formatted);
}
