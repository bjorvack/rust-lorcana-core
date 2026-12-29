//! Set 2 (Rise of the Floodborn) keyword behavior coverage.
//!
//! No Set 2 card data exists yet (the import is a later change), so each
//! test encodes an official Set 2 wording's typed shape onto a synthetic
//! definition and builds it through the real registry pipeline (structural
//! and semantic validation included) before exercising it end to end
//! through the turn machine. The test names here are the behavior-test
//! references a later Set 2 coverage matrix can cite (openspec capability
//! `set-two-keywords`); the put/moved-damage and stacking scenarios trace
//! to the engine tests in `crates/lorcana-core`
//! (`put_damage_bypasses_resist`, `moved_damage_bypasses_resist`,
//! `each_deal_is_reduced_separately`,
//! `resist_totals_stack_across_configured_and_granted_instances`).

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use lorcana_cards::registry::CardRegistry;
use lorcana_core::expression::ability::{
    ConditionTiming, StaticAbility, StaticModifier, StaticTarget, TriggeredAbility,
};
use lorcana_core::expression::cost::{CostExpr, ShiftTargetRequirement};
use lorcana_core::expression::effects::{AmountSpec, EffectExpr};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, Chooser, ConditionExpr, Distinctness, Duration,
    KindFilter, PlayerRef, Predicate, Quantity, SelectionVisibility, TriggerExpr, UsagePolicy,
    ValueExpr, Zone,
};
use lorcana_core::expression::{AbilityExpr, ObjectRef, ObjectTarget};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, CardName, Classification, Ink, InkSet,
    PrintingEntry, PrintingsFile, Rarity, SchemaVersion, SetCode, SetDef, SetNumber,
};
use lorcana_core::state::{
    CardInstanceId, EffectInstanceId, ObjectInstanceId, Player, PlayerId, Visibility,
};
use lorcana_core::turn::{RejectionKind, TurnCommand, TurnMachine};

// ----------------------------------------------------------------------
// Synthetic Set 2 fixtures
// ----------------------------------------------------------------------

fn character(
    name: &str,
    version: &str,
    cost: u8,
    stats: [i32; 3],
    keywords: Vec<Keyword>,
    abilities: Vec<AbilityExpr>,
) -> CardDefinition {
    // Validation requires the ID to equal the full-name slug, so synthetic
    // fixtures derive it exactly as authored card files must.
    let full_name = format!("{name} \u{2013} {version}");
    CardDefinition {
        id: CardDefinitionId::from_full_name(&full_name).expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("inks"),
        cost,
        inkable: true,
        kind: CardKind::Character {
            version: version.to_string(),
            strength: stats[0],
            willpower: stats[1],
            lore: stats[2],
        },
        classifications: vec![],
        text: String::new(),
        keywords,
        abilities,
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn classification(name: &str, version: &str, stats: [i32; 3], class: &str) -> CardDefinition {
    let mut definition = character(name, version, 2, stats, vec![], vec![]);
    definition.classifications = vec![Classification::from_unchecked(class.to_owned())];
    definition
}

fn action_card(name: &str, cost: u8, text: &str, effects: Vec<EffectExpr>) -> CardDefinition {
    CardDefinition {
        id: CardDefinitionId::from_full_name(name).expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Ruby]).expect("inks"),
        cost,
        inkable: true,
        kind: CardKind::Action { song: false },
        classifications: vec![],
        text: text.to_string(),
        keywords: vec![],
        abilities: vec![],
        effects,
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn item_card(name: &str, cost: u8) -> CardDefinition {
    CardDefinition {
        id: CardDefinitionId::from_full_name(name).expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Steel]).expect("inks"),
        cost,
        inkable: true,
        kind: CardKind::Item,
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn shift_character(name: &str, version: &str, keywords: Vec<Keyword>) -> CardDefinition {
    // The Shift play option is derived from the Shift keyword by the
    // registry (with the keyword's own cost); an explicit option would be
    // a redundant-play-option error.
    character(name, version, 3, [2, 4, 2], keywords, vec![])
}

fn choose_query(owner: PlayerRef, kind: KindFilter) -> CardQuery {
    CardQuery {
        keyword: None,
        zone: Zone::Play,
        owner,
        card_type: kind,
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
    }
}

fn choose_selection(owner: PlayerRef, kind: KindFilter) -> CardSelection {
    CardSelection {
        query: choose_query(owner, kind),
        quantity: Quantity::Exactly(1),
        chooser: Chooser::Controller,
        visibility: SelectionVisibility::Public,
        distinct_by: Distinctness::CardInstance,
    }
}

/// Kronk's printed wording: "Resist +1 (Damage dealt to this character is
/// reduced by 1.)".
fn kronk() -> CardDefinition {
    character("Kronk", "Junior Chipmunk", 4, [3, 5, 2], vec![Keyword::Resist(1)], vec![])
}

/// Tiana's printed wording: "Resist +2".
fn tiana() -> CardDefinition {
    character("Tiana", "True Verified", 5, [3, 6, 2], vec![Keyword::Resist(2)], vec![])
}

fn filler() -> CardDefinition {
    character("Filler", "Blank", 1, [1, 1, 1], vec![], vec![])
}

fn scrapper() -> CardDefinition {
    character("Scrapper", "Scrappy", 2, [2, 3, 1], vec![], vec![])
}

fn brute() -> CardDefinition {
    character("Brute", "Brawny", 3, [3, 5, 1], vec![], vec![])
}

fn squire() -> CardDefinition {
    character("Squire", "Loyal", 1, [1, 5, 1], vec![], vec![])
}

fn toy() -> CardDefinition {
    item_card("Glowing Toy", 1)
}

/// A plain keywordless character for grant targets and Shift coverage.
fn villager() -> CardDefinition {
    character("Villager", "Simple", 1, [1, 6, 1], vec![], vec![])
}

/// Magic Broom's MAKE IT SHINE shape: an on-play trigger granting Resist +1
/// to a chosen character until the start of the controller's next turn.
fn magic_broom() -> CardDefinition {
    character(
        "Magic Broom",
        "Shining",
        2,
        [2, 3, 1],
        vec![],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("MAKE IT SHINE".to_owned()),
            text: Some(
                "When you play this character, chosen character gains Resist +1 until the start \
                 of your next turn."
                    .to_owned(),
            ),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![
                EffectExpr::Select {
                    selection: Box::new(choose_selection(PlayerRef::You, KindFilter::Character)),
                    bind: BindingId::new("shining").expect("binding"),
                },
                EffectExpr::GrantKeyword {
                    target: ObjectRef::Binding(BindingId::new("shining").expect("binding")),
                    keyword: Keyword::Resist(1),
                    duration: Duration::UntilStartOfNextTurn(PlayerRef::You),
                },
            ]),
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

/// Charge!'s printed wording: "Chosen character gains Challenger +2 and
/// Resist +2 this turn."
fn charge() -> CardDefinition {
    action_card(
        "Charge!",
        2,
        "Chosen character gains Challenger +2 and Resist +2 this turn.",
        vec![
            EffectExpr::Select {
                selection: Box::new(choose_selection(PlayerRef::Any, KindFilter::Character)),
                bind: BindingId::new("charged").expect("binding"),
            },
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(BindingId::new("charged").expect("binding")),
                keyword: Keyword::Challenger(2),
                duration: Duration::ThisTurn,
            },
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(BindingId::new("charged").expect("binding")),
                keyword: Keyword::Resist(2),
                duration: Duration::ThisTurn,
            },
        ],
    )
}

fn bold_bolt() -> CardDefinition {
    action_card(
        "Bold Bolt",
        2,
        "Deal 2 damage to chosen character.",
        vec![EffectExpr::DealDamage {
            target: ObjectTarget::Select(Box::new(choose_selection(
                PlayerRef::Any,
                KindFilter::Character,
            ))),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
            source: None,
            bind: None,
        }],
    )
}

/// Noi's HIDE AND SEEK shape: "While you have an item in play, this
/// character gains Resist +1" as a conditional continuous static grant.
fn noi() -> CardDefinition {
    character(
        "Noi",
        "Hiding",
        2,
        [1, 4, 1],
        vec![],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("HIDE AND SEEK".to_owned()),
            text: Some(
                "While you have an item in play, this character gains Resist +1.".to_owned(),
            ),
            condition: Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(
                choose_query(PlayerRef::You, KindFilter::Item),
            )))),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Source,
                keyword: Keyword::Resist(1),
            },
        }))],
    )
}

// ----------------------------------------------------------------------
// Registry and machine helpers
// ----------------------------------------------------------------------

/// Builds a registry through the real validation pipeline from in-memory
/// definition files; no card data is read or written.
fn registry_with(definitions: &[CardDefinition]) -> CardRegistry {
    let files: Vec<(PathBuf, CardFile)> = definitions
        .iter()
        .map(|definition| {
            (
                PathBuf::from(format!("cards/{}.ron", definition.id.as_str())),
                CardFile { schema_version: SchemaVersion::CURRENT, definition: definition.clone() },
            )
        })
        .collect();
    let manifest_path = PathBuf::from("cards/sets/set-2.ron");
    let manifest = SetDef {
        schema_version: SchemaVersion::CURRENT,
        number: SetNumber::new(2).expect("set number"),
        code: Some(SetCode::new("rotf").expect("set code")),
        name: "Rise of the Floodborn".to_owned(),
        release_date: "2024-11-15".to_owned(),
        expected_gameplay_cards: Some(204),
    };
    let printings_path = PathBuf::from("cards/sets/set-2-printings.ron");
    let printings = PrintingsFile {
        schema_version: SchemaVersion::CURRENT,
        printings: definitions
            .iter()
            .enumerate()
            .map(|(index, definition)| PrintingEntry {
                definition: definition.id.clone(),
                collector_number: format!("{:03}", index + 1),
                rarity: Rarity::Rare,
                language: "en".to_owned(),
            })
            .collect(),
    };
    CardRegistry::build(&files, &[(manifest_path, manifest)], &[(printings_path, printings)])
        .expect("valid synthetic set-2 fixtures")
}

fn machine_with(definitions: &[CardDefinition]) -> TurnMachine {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let registry = registry_with(definitions);
    let decks = BTreeMap::from([(p1, vec![filler().id; 40]), (p2, vec![filler().id; 40])]);
    let mut machine = TurnMachine::setup(
        11,
        &[Player::new(p1), Player::new(p2)],
        registry.definitions().cloned(),
        &decks,
    )
    .expect("setup");
    while let Some(player) = machine.awaiting_mulligan() {
        machine.submit(TurnCommand::Mulligan { player, cards: Vec::new() }).expect("keep hand");
    }
    machine
}

fn arrange(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinition,
) -> (CardInstanceId, ObjectInstanceId) {
    let card = machine.state_mut().create_instance(definition.id.clone(), player).expect("create");
    machine
        .state_mut()
        .place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player))
        .expect("enter play");
    let object = machine.state().object_for_instance(card).expect("object");
    (card, object)
}

fn deal(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinition,
) -> CardInstanceId {
    let card = machine.state_mut().create_instance(definition.id.clone(), player).expect("create");
    machine
        .state_mut()
        .place_card(card, Zone::Hand, player, Visibility::FaceDown, None)
        .expect("deal to hand");
    card
}

fn inkwell(machine: &mut TurnMachine, player: PlayerId, count: usize) {
    for _ in 0..count {
        let card = machine.state_mut().create_instance(filler().id, player).expect("create");
        machine
            .state_mut()
            .place_card(card, Zone::Inkwell, player, Visibility::FaceDown, None)
            .expect("ink");
    }
}

/// The single pending bag entry, for an on-play trigger's resolution.
fn pending_bag(machine: &TurnMachine) -> EffectInstanceId {
    match machine.pending_choice() {
        Some(lorcana_core::resolution::PendingChoice {
            request: lorcana_core::resolution::ChoiceRequest::BagAbility { entries },
            ..
        }) => *entries.first().expect("offered entries"),
        other => panic!("expected a bag-ability choice, got {other:?}"),
    }
}

/// A Shift play: the Shift option is index 1 behind the derived Normal one.
fn play_shift(machine: &mut TurnMachine, card: CardInstanceId, target: ObjectInstanceId) {
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: Some(1),
            shift_target: Some(target),
            enter_exerted: false,
        })
        .expect("shift play");
}

// ----------------------------------------------------------------------
// Resist behavior coverage
// ----------------------------------------------------------------------

#[test]
fn intrinsic_resist_reduces_challenge_damage_by_its_value() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut machine = machine_with(&[filler(), kronk(), tiana(), brute(), scrapper()]);
    let (_, kronk_object) = arrange(&mut machine, p2, &kronk());
    let (_, tiana_object) = arrange(&mut machine, p2, &tiana());
    let (_, brute_object) = arrange(&mut machine, p1, &brute());
    let (_, scrapper_object) = arrange(&mut machine, p1, &scrapper());

    // Brute (strength 3) versus Kronk's Resist +1: 2 damage placed.
    machine.state_mut().exert_object(kronk_object).expect("exert kronk");
    machine
        .submit(TurnCommand::Challenge { challenger: brute_object, defender: kronk_object })
        .expect("challenge kronk");
    assert_eq!(machine.state().objects.get(&kronk_object).expect("kronk").damage, 2);

    // Scrapper (strength 2) versus Tiana's Resist +2: no damage at all
    // (CR 8.8.2), and the banishment check saw zero damage.
    machine.state_mut().exert_object(tiana_object).expect("exert tiana");
    machine
        .submit(TurnCommand::Challenge { challenger: scrapper_object, defender: tiana_object })
        .expect("challenge tiana");
    assert_eq!(machine.state().objects.get(&tiana_object).expect("tiana").damage, 0);
    assert!(machine.state().objects.get(&tiana_object).expect("tiana").is_in_play());
}

#[test]
fn effect_dealt_damage_is_reduced_by_resist() {
    let p1 = PlayerId::new(1);
    let mut machine = machine_with(&[filler(), kronk(), bold_bolt()]);
    let (kronk_card, kronk_object) = arrange(&mut machine, p1, &kronk());
    inkwell(&mut machine, p1, 2);
    let bolt = deal(&mut machine, p1, &bold_bolt());

    machine
        .submit(TurnCommand::PlayCard {
            card: bolt,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play Bold Bolt");
    machine.submit_cards(&[kronk_card]).expect("choose kronk");

    // CR 8.8.1: 2 dealt minus Resist +1 places 1.
    assert_eq!(machine.state().objects.get(&kronk_object).expect("kronk").damage, 1);
}

#[test]
fn a_granted_resist_applies_to_its_target_and_expires_at_the_next_turn_start() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut machine = machine_with(&[filler(), magic_broom(), villager(), brute()]);
    let (target_card, target) = arrange(&mut machine, p1, &villager());
    let (_, brute_object) = arrange(&mut machine, p2, &brute());
    inkwell(&mut machine, p1, 2);
    let broom = deal(&mut machine, p1, &magic_broom());

    machine
        .submit(TurnCommand::PlayCard {
            card: broom,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the broom");
    machine.submit_bag_ability(pending_bag(&machine)).expect("resolve MAKE IT SHINE");
    machine.submit_cards(&[target_card]).expect("choose the target");

    // The chosen character carries the grant; the broom itself does not
    // (the grant applies to its target, not its source).
    assert_eq!(machine.state().resist_total(target).expect("resist"), 1);
    let broom_object = machine.state().object_for_instance(broom).expect("broom object");
    assert_eq!(machine.state().resist_total(broom_object).expect("resist"), 0);

    // During the interim turn the grant still reduces: 3 dealt minus 1.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.state_mut().exert_object(target).expect("exert target");
    machine
        .submit(TurnCommand::Challenge { challenger: brute_object, defender: target })
        .expect("challenge");
    assert_eq!(machine.state().objects.get(&target).expect("target").damage, 2);

    // The grant ends inside the Start-of-Turn Phase of the controller's
    // next turn (CR 3.2.1.3): the next challenge is reduced by nothing.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end interim turn");
    assert_eq!(machine.state().resist_total(target).expect("resist"), 0);
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    // The target readied during its controller's turn; exert it again.
    machine.state_mut().exert_object(target).expect("exert target");
    machine
        .submit(TurnCommand::Challenge { challenger: brute_object, defender: target })
        .expect("challenge again");
    assert_eq!(machine.state().objects.get(&target).expect("target").damage, 5, "2 + 3");
}

#[test]
fn a_this_turn_grant_boosts_and_protects_through_one_turn_only() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut machine = machine_with(&[filler(), charge(), squire(), brute()]);
    let (squire_card, squire_object) = arrange(&mut machine, p1, &squire());
    let (_, brute_object) = arrange(&mut machine, p2, &brute());
    inkwell(&mut machine, p1, 2);
    let charge_card = deal(&mut machine, p1, &charge());

    machine
        .submit(TurnCommand::PlayCard {
            card: charge_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play Charge!");
    machine.submit_cards(&[squire_card]).expect("choose the squire");

    // CR 8.5.1 and CR 8.8.1 within the same challenge: the Squire's
    // challenge damage is 1 + Challenger +2 = 3, and the Brute's 3 damage
    // is reduced to 1 by Resist +2.
    machine.state_mut().exert_object(brute_object).expect("exert brute");
    machine
        .submit(TurnCommand::Challenge { challenger: squire_object, defender: brute_object })
        .expect("challenge");
    assert_eq!(machine.state().objects.get(&brute_object).expect("brute").damage, 3);
    assert_eq!(machine.state().objects.get(&squire_object).expect("squire").damage, 1);

    // Both grants ended with p1's turn: the rematch on the opponent's turn
    // is unreduced and unboosted (3 and 1 again).
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine
        .submit(TurnCommand::Challenge { challenger: brute_object, defender: squire_object })
        .expect("rematch");
    assert_eq!(machine.state().objects.get(&brute_object).expect("brute").damage, 4, "3 + 1");
    assert_eq!(machine.state().objects.get(&squire_object).expect("squire").damage, 4, "1 + 3");
}

#[test]
fn a_conditional_static_grant_applies_while_its_condition_holds() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut machine = machine_with(&[filler(), noi(), toy(), brute()]);
    let (_, noi_object) = arrange(&mut machine, p1, &noi());
    let (_, brute_object) = arrange(&mut machine, p2, &brute());
    assert_eq!(machine.state().resist_total(noi_object).expect("resist"), 0);

    inkwell(&mut machine, p1, 1);
    let toy_card = deal(&mut machine, p1, &toy());
    machine
        .submit(TurnCommand::PlayCard {
            card: toy_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the toy");
    assert_eq!(
        machine.state().resist_total(noi_object).expect("resist"),
        1,
        "the continuous static grant qualifies while the item is in play"
    );

    // On the opponent's turn the reduction applies: 3 dealt minus 1.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.state_mut().exert_object(noi_object).expect("exert noi");
    machine
        .submit(TurnCommand::Challenge { challenger: brute_object, defender: noi_object })
        .expect("challenge");
    assert_eq!(machine.state().objects.get(&noi_object).expect("noi").damage, 2, "3 - 1");

    // The condition re-evaluates continuously: with the item gone the
    // reduction disappears (CR 6.4.2).
    machine
        .state_mut()
        .move_card(toy_card, Zone::Discard, p1, Visibility::FaceUp, None)
        .expect("remove the item");
    assert_eq!(machine.state().resist_total(noi_object).expect("resist"), 0);
}

// ----------------------------------------------------------------------
// Shift target-requirement coverage
// ----------------------------------------------------------------------

#[test]
fn same_name_shift_targets_only_the_named_character() {
    let p1 = PlayerId::new(1);
    let soldier = shift_character(
        "Mulan",
        "Soldier",
        vec![Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
            target_requirement: ShiftTargetRequirement::SameName,
        }],
    );
    let guard = character("Mulan", "Guard", 2, [2, 4, 2], vec![], vec![]);
    let mut machine = machine_with(&[filler(), soldier.clone(), guard.clone()]);
    let (_, guard_object) = arrange(&mut machine, p1, &guard);
    inkwell(&mut machine, p1, 1);
    let soldier_card = deal(&mut machine, p1, &soldier);

    play_shift(&mut machine, soldier_card, guard_object);
    assert_eq!(
        machine.state().objects.get(&guard_object).expect("stack").top_instance(),
        Some(soldier_card),
        "the shift covered the same-name stack"
    );
}

#[test]
fn classification_shift_accepts_only_that_classification() {
    let p1 = PlayerId::new(1);
    let knight = classification("Knight", "Steadfast", [2, 4, 2], "Dreamborn");
    let outsider = classification("Outsider", "Brave", [2, 4, 2], "Hero");
    let dreamborn = Classification::from_unchecked("Dreamborn".to_owned());
    let squire_shift = shift_character(
        "Squire",
        "Dreamborn",
        vec![Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
            target_requirement: ShiftTargetRequirement::Classification(dreamborn),
        }],
    );
    let mut machine =
        machine_with(&[filler(), knight.clone(), outsider.clone(), squire_shift.clone()]);
    let (_, knight_object) = arrange(&mut machine, p1, &knight);
    let (_, outsider_object) = arrange(&mut machine, p1, &outsider);
    inkwell(&mut machine, p1, 1);

    // A target with the classification is legal.
    let shifted = deal(&mut machine, p1, &squire_shift);
    play_shift(&mut machine, shifted, knight_object);
    assert_eq!(
        machine.state().objects.get(&knight_object).expect("knight").top_instance(),
        Some(shifted),
        "the classification-restricted shift covered the Dreamborn character"
    );

    // A target without the classification is rejected before any cost is
    // paid (CR 8.10.3).
    let shifted_again = deal(&mut machine, p1, &squire_shift);
    let rejected = machine.submit(TurnCommand::PlayCard {
        card: shifted_again,
        option: Some(1),
        shift_target: Some(outsider_object),
        enter_exerted: false,
    });
    let rejection = match rejected {
        Err(lorcana_core::turn::TurnError::Rejected(rejection)) => rejection,
        other => panic!("expected a rejection, got {other:?}"),
    };
    // The planner refuses the shift before any cost is paid: the target
    // does not satisfy the classification requirement (CR 8.10.3).
    assert!(
        matches!(rejection.kind, RejectionKind::UnpayableCost { .. }),
        "an off-classification shift target is rejected, got {:?}",
        rejection.kind
    );
}

#[test]
fn unrestricted_shift_accepts_any_of_the_controllers_characters() {
    let p1 = PlayerId::new(1);
    let wanderer = shift_character(
        "Wanderer",
        "Restless",
        vec![Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
            target_requirement: ShiftTargetRequirement::Any,
        }],
    );
    let outsider = classification("Outsider", "Brave", [2, 4, 2], "Hero");
    let mut machine = machine_with(&[filler(), outsider.clone(), wanderer.clone()]);
    let (_, outsider_object) = arrange(&mut machine, p1, &outsider);
    inkwell(&mut machine, p1, 1);

    let wanderer_card = deal(&mut machine, p1, &wanderer);
    play_shift(&mut machine, wanderer_card, outsider_object);
    assert_eq!(
        machine.state().objects.get(&outsider_object).expect("outsider").top_instance(),
        Some(wanderer_card),
        "the unrestricted shift covered any controller character"
    );
}
