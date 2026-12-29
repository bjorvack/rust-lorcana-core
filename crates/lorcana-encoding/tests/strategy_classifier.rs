//! The strategy classifier (openspec `add-search-and-deck-methodology`,
//! design D6's behavioral-first revision): each cascade rule fires on a
//! constructed profile, labels are deterministic per decklist, and the
//! threshold defaults are ordered as the cascade requires.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    CardQuery, CardSelection, Chooser, KindFilter, PlayerRef, Quantity, Zone,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, Ink, InkSet};
use lorcana_encoding::{classify, deck_measures, DeckMeasures, StrategyLabel};

/// Builds a minimal character definition.
fn character(id: &str, cost: u8, lore: i32) -> CardDefinition {
    CardDefinition {
        id: CardDefinitionId::from_full_name(&format!("{id} \u{2013} Test")).expect("id"),
        name: lorcana_core::schema::CardName { name: id.to_owned(), also_named: Vec::new() },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("inks"),
        cost,
        inkable: true,
        kind: CardKind::Character { version: "Test".to_owned(), strength: 2, willpower: 2, lore },
        classifications: Vec::new(),
        text: String::new(),
        keywords: Vec::new(),
        abilities: Vec::new(),
        effects: Vec::new(),
        play_options: Vec::new(),
        deck_copy_limit: None,
    }
}

/// Builds an action definition carrying the given effects (so its
/// `definition_families` surface the operations).
fn action(id: &str, cost: u8, effects: Vec<EffectExpr>) -> CardDefinition {
    let mut definition = character(id, cost, 0);
    definition.inkable = false;
    definition.kind = CardKind::Action { song: false };
    definition.effects = effects;
    definition
}

/// A one-shot discard effect, the disruption cascade's operator.
fn discard_effect() -> EffectExpr {
    EffectExpr::Discard {
        selection: Box::new(CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Hand,
                owner: PlayerRef::Opponent,
                card_type: KindFilter::Any,
                not_card_type: None,
                classifications: None,
                name: None,
                inks: None,
                cost: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: None,
                exclude: None,
                at_location: None,
                dynamic_cost: None,
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: lorcana_core::expression::values::SelectionVisibility::Public,
            distinct_by: lorcana_core::expression::values::Distinctness::CardInstance,
        }),
        bind: None,
    }
}

/// A banish effect, the control cascade's disruptive operator.
fn banish_effect() -> EffectExpr {
    EffectExpr::Banish {
        target: lorcana_core::expression::ObjectTarget::Select(Box::new(CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Play,
                owner: PlayerRef::Opponent,
                card_type: KindFilter::Character,
                not_card_type: None,
                classifications: None,
                name: None,
                inks: None,
                cost: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: None,
                exclude: None,
                at_location: None,
                dynamic_cost: None,
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: lorcana_core::expression::values::SelectionVisibility::Public,
            distinct_by: lorcana_core::expression::values::Distinctness::CardInstance,
        })),
        bind: None,
    }
}

/// An activated cost-reduction effect, the ramp cascade's operator.
fn accel_ability() -> AbilityExpr {
    AbilityExpr::Activated(Box::new(lorcana_core::expression::ability::ActivatedAbility {
        id: lorcana_core::expression::ability::AbilityId::new("test_accel")
            .map_err(|error| error.to_string())
            .expect("ability id"),
        name: None,
        text: None,
        cost: lorcana_core::expression::cost::CostExpr::None,
        usage_policy: lorcana_core::expression::UsagePolicy::OncePerTurn,
        effect: EffectExpr::CreatePaymentReduction {
            amount: Box::new(lorcana_core::expression::values::ValueExpr::Fixed(1)),
            kind: None,
            duration: lorcana_core::expression::Duration::ThisTurn,
            condition: None,
        },
    }))
}

/// A deck as (definition, copies) pairs.
type Deck = Vec<(CardDefinition, u32)>;

fn measures(deck: &Deck) -> DeckMeasures {
    deck_measures(deck.iter().map(|(definition, copies)| (definition, *copies)))
}

fn label(deck: &Deck) -> StrategyLabel {
    classify(&measures(deck), None)
}

#[test]
fn the_combo_rule_fires_on_wincon_concentration() {
    // 20 of 60 copies are one lore-3 character: share 0.33, concentration
    // 1.0.
    let mut deck: Deck = vec![(character("Beast", 5, 3), 20)];
    deck.push((character("Filler", 5, 0), 40));
    assert_eq!(label(&deck), StrategyLabel::Combo);
}

#[test]
fn the_combo_rule_fires_on_high_lift_share_when_priors_exist() {
    // Three win-con characters split the suite (the biggest holds 5 of
    // 16 copies, under the concentration bar), but a high-lift share
    // carries the clause.
    let mut deck: Deck = vec![
        (character("Alpha", 5, 3), 5),
        (character("Beta", 5, 3), 5),
        (character("Gamma", 5, 3), 5),
    ];
    deck.push((character("Filler", 5, 0), 45));
    assert!(measures(&deck).wincon_concentration < lorcana_encoding::COMBO_CONCENTRATION);
    assert!(measures(&deck).wincon_share >= lorcana_encoding::COMBO_WINCON_SHARE);
    assert_eq!(label(&deck), StrategyLabel::Midrange);
    assert_eq!(classify(&measures(&deck), Some(0.3)), StrategyLabel::Combo);
}

#[test]
fn the_disruption_rule_fires_on_discard_share() {
    let mut deck: Deck = vec![(action("Yoink", 3, vec![discard_effect()]), 8)];
    deck.push((character("Filler", 4, 1), 52));
    assert_eq!(label(&deck), StrategyLabel::Disruption);
}

#[test]
fn the_control_rule_fires_on_density_with_slow_pace() {
    // 18 of 60 copies disruptive (0.30), all expensive zero-lore
    // characters: pace 0.
    let mut deck: Deck = vec![(action("Banish It", 5, vec![banish_effect()]), 18)];
    deck.push((character("Wall", 6, 0), 42));
    assert_eq!(label(&deck), StrategyLabel::Control);
}

#[test]
fn the_aggro_rule_fires_on_fast_pace_and_low_curve() {
    // All characters cost 1 and quest 1 lore: cheap density 1.0,
    // lore-per-cost 1.0 (efficiency saturated), mean cost 1 — and no
    // win-con characters, so the combo rule stays out of the way.
    let deck: Deck = vec![(character("Sprint", 1, 1), 60)];
    assert_eq!(measures(&deck).wincon_share.to_bits(), 0.0_f64.to_bits());
    assert_eq!(label(&deck), StrategyLabel::Aggro);
}

#[test]
fn the_ramp_rule_fires_on_acceleration_with_high_curve() {
    // 5 of 60 copies accelerate (0.083), mean cost 5.
    let mut deck: Deck = vec![(action("Double Ink", 2, Vec::new()), 5)];
    let mut accel = action("Grow", 3, Vec::new());
    accel.abilities = vec![accel_ability()];
    deck.push((accel, 5));
    deck.push((character("Colossus", 6, 0), 50));
    assert_eq!(label(&deck), StrategyLabel::Ramp);
}

#[test]
fn the_residual_rule_splits_on_the_pace_median() {
    // No rule above fires: low control density, mid curve. A pace of 0.5
    // sits at or above the median (Tempo); a pace of 0.25 below
    // (Midrange).
    let fast: Deck = vec![(character("Quick", 1, 1), 30), (character("Swift", 3, 1), 30)];
    assert!(measures(&fast).pace >= lorcana_encoding::PACE_MEDIAN);
    assert_eq!(label(&fast), StrategyLabel::Tempo);

    let slow: Deck = vec![(character("Steady", 4, 0), 60)];
    assert!(measures(&slow).pace < lorcana_encoding::PACE_MEDIAN);
    assert_eq!(label(&slow), StrategyLabel::Midrange);
}

#[test]
fn labels_are_deterministic_per_decklist() {
    let mut deck: Deck = vec![(character("Sprint", 1, 2), 30)];
    deck.push((character("Wall", 6, 0), 30));
    let first = label(&deck);
    for _ in 0..3 {
        assert_eq!(label(&deck), first);
    }
}

#[test]
fn the_threshold_defaults_are_cascade_ordered() {
    // The aggro curve bound sits under the ramp curve bound; the pace
    // median sits between the control and aggro pace bounds; the combo
    // share floors are below 1.
    const {
        assert!(lorcana_encoding::AGGRO_MEAN_COST_MAX < lorcana_encoding::RAMP_MEAN_COST_MIN);
        assert!(lorcana_encoding::CONTROL_PACE_MAX < lorcana_encoding::PACE_MEDIAN);
        assert!(lorcana_encoding::PACE_MEDIAN < lorcana_encoding::AGGRO_PACE_MIN);
        assert!(lorcana_encoding::COMBO_WINCON_SHARE < 1.0);
        assert!(lorcana_encoding::COMBO_CONCENTRATION <= 1.0);
        assert!(lorcana_encoding::DISRUPTION_DISCARD_SHARE < 1.0);
        assert!(lorcana_encoding::RAMP_ACCEL_SHARE < 1.0);
    }
}

#[test]
fn every_label_is_named_and_enumerated() {
    assert_eq!(StrategyLabel::all().len(), 7);
    for label in StrategyLabel::all() {
        assert_ne!(label.as_str(), "");
        assert_eq!(label.to_string(), label.as_str());
    }
}

#[test]
fn measures_deal_with_a_zero_copy_deck() {
    let empty = character("Empty", 1, 0);
    let measures = deck_measures(std::iter::once((&empty, 0)));
    assert_eq!(measures.total_copies, 0);
    assert_eq!(measures.pace.to_bits(), 0.0_f64.to_bits());
    assert_eq!(classify(&measures, None), StrategyLabel::Midrange);
}

#[test]
fn definition_families_surface_the_location_move_trigger() {
    use lorcana_core::expression::ability::{AbilityId, ConditionTiming, TriggeredAbility};
    use lorcana_core::expression::values::TriggerExpr;
    use lorcana_core::expression::values::UsagePolicy;

    let mut definition = character("Mover Watcher", 2, 1);
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("move_watcher").expect("ability id")),
        trigger: TriggerExpr::CharacterMovedToLocation { location: None, player: None },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::Sequence(vec![]),
        usage_policy: UsagePolicy::Unlimited,
    }))];

    let families = lorcana_encoding::definition_families(&definition);
    assert!(
        families.trigger_kinds.iter().any(|kind| kind == "CharacterMovedToLocation"),
        "{:?}",
        families.trigger_kinds
    );
}
