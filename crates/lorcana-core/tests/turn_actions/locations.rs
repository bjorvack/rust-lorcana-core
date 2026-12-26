//! Location runtime coverage (openspec change `add-location-cards`):
//! playing locations, moving characters (CR 4.7), Set-step lore (CR 3.2.2.2),
//! and challenging locations (CR 4.6.8, CR 1.8.1.4, CR 5.6.6).

use crate::support::{
    arrange_in_play, deal_to_hand, inkwell, machine, pending_bag_entry, player_ids, rejection,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    EventKind, HereSubject, PlayerRef, TriggerExpr, UsagePolicy, ValueExpr,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName};
use lorcana_core::state::events::EventCause;
use lorcana_core::state::ObjectInstanceId;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// A second location definition so a character can be moved between two
/// locations in one test.
#[expect(clippy::expect_used, reason = "test helper")]
fn second_location(f: &crate::support::Fixtures) -> CardDefinition {
    let mut definition = f.location.clone();
    definition.id = "star-haven-second".parse::<CardDefinitionId>().expect("valid id");
    definition.name = CardName { name: "Star Haven".to_string(), also_named: vec![] };
    definition.kind =
        CardKind::Location { version: "Second".to_string(), move_cost: 2, willpower: 3, lore: 1 };
    definition
}

/// A location with 5 willpower, sturdy enough to survive one challenge hit
/// so the placed damage stays observable.
#[expect(clippy::expect_used, reason = "test helper")]
fn sturdy_location(f: &crate::support::Fixtures) -> CardDefinition {
    let mut definition = f.location.clone();
    definition.id = "star-haven-sturdy".parse::<CardDefinitionId>().expect("valid id");
    definition.name = CardName { name: "Star Haven".to_string(), also_named: vec![] };
    definition.kind =
        CardKind::Location { version: "Sturdy".to_string(), move_cost: 2, willpower: 5, lore: 1 };
    definition
}

/// A location with no Lore part: the Set step gains nothing (CR 5.6.5.4).
#[expect(clippy::expect_used, reason = "test helper")]
fn quiet_location(f: &crate::support::Fixtures) -> CardDefinition {
    let mut definition = f.location.clone();
    definition.id = "star-haven-quiet".parse::<CardDefinitionId>().expect("valid id");
    definition.name = CardName { name: "Star Haven".to_owned(), also_named: vec![] };
    definition.kind =
        CardKind::Location { version: "Quiet".to_owned(), move_cost: 1, willpower: 4, lore: 0 };
    definition
}

/// Puts a character at a location the way the move turn action would,
/// without going through the payment path.
#[expect(clippy::expect_used, reason = "test helper")]
fn move_character(
    machine: &mut lorcana_core::turn::TurnMachine,
    character: ObjectInstanceId,
    location: ObjectInstanceId,
) {
    machine
        .state_mut()
        .set_character_location(character, location)
        .expect("place the character at the location");
}

fn at_location(
    machine: &lorcana_core::turn::TurnMachine,
    object: ObjectInstanceId,
) -> Option<ObjectInstanceId> {
    machine.state().objects.get(&object).and_then(|o| o.at_location)
}

#[test]
fn playing_a_location_enters_play_without_drying() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.location.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the location");

    let object = machine.state().object_for_instance(card).expect("location object");
    let view = machine.state().objects.get(&object).expect("object");
    assert!(view.is_in_play(), "CR 4.3.3.1: the location entered the Play zone");
    assert!(!view.drying, "CR 5.1.2.3: a location never dries");
    assert_eq!(view.at_location, None, "a location is never at a location");
}

#[test]
fn moving_a_character_to_a_location_pays_the_move_cost() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let (_, character) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, location) = arrange_in_play(&mut machine, p1, &f.location);

    machine
        .submit(TurnCommand::MoveCharacterToLocation { character, location })
        .expect("move the character");

    assert_eq!(
        at_location(&machine, character),
        Some(location),
        "CR 4.7.4: the character is at the location"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "moving does not gain lore");
    assert_eq!(
        machine.state().ready_ink_cards(p1).expect("ready ink").count(),
        2,
        "CR 4.7.3.4: the 2-ink move cost exerted two ready ink cards"
    );
    let move_events: Vec<_> = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::CharacterMovedToLocation)
        .collect();
    assert_eq!(move_events.len(), 1, "CR 4.7.4: one move event was recorded");
    assert_eq!(move_events[0].location, Some(location), "the event carries the destination");
    assert_eq!(move_events[0].cause, EventCause::Command);
}

#[test]
fn moving_to_the_same_location_is_a_noop_that_pays_nothing() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let (_, character) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, location) = arrange_in_play(&mut machine, p1, &f.location);

    machine
        .submit(TurnCommand::MoveCharacterToLocation { character, location })
        .expect("first move");
    let after_first = machine.state().clone();

    // CR 4.7.2: choosing the character's current location does nothing.
    machine
        .submit(TurnCommand::MoveCharacterToLocation { character, location })
        .expect("the repeat move is a legal no-op");
    assert_eq!(*machine.state(), after_first, "CR 4.7.2: no cost, event, or relation change");
    assert_eq!(at_location(&machine, character), Some(location));
}

#[test]
fn a_character_can_move_again_in_the_same_turn() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 8);
    let second = second_location(&f);
    machine.state_mut().add_definition(second.clone());
    let (_, character) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, first) = arrange_in_play(&mut machine, p1, &f.location);
    let (_, second_object) = arrange_in_play(&mut machine, p1, &second);

    machine
        .submit(TurnCommand::MoveCharacterToLocation { character, location: first })
        .expect("move to the first location");
    assert_eq!(at_location(&machine, character), Some(first));

    // CR 4.7: a second legal move in the same turn is allowed once paid.
    machine
        .submit(TurnCommand::MoveCharacterToLocation { character, location: second_object })
        .expect("move to the second location");
    assert_eq!(at_location(&machine, character), Some(second_object));
}

#[test]
fn moving_a_character_to_another_players_location_is_rejected() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let (_, character) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, location) = arrange_in_play(&mut machine, p2, &f.location);
    let before = machine.state().clone();

    // CR 4.7.1: a player can't choose opposing locations for their
    // characters to move to.
    let rejection =
        rejection(machine.submit(TurnCommand::MoveCharacterToLocation { character, location }));
    assert!(matches!(rejection.kind, RejectionKind::InvalidObject { .. }));
    assert_eq!(*machine.state(), before, "the rejected move changed nothing");
}

#[test]
fn location_banish_leaves_characters_in_play_but_no_longer_located() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // Bully (3 strength) challenges the location (3 willpower): the location
    // takes the damage and is banished at the game state check, while the
    // character at it stays in play but is no longer at a location
    // (CR 1.8.1.4, CR 5.6.6).
    let (_, bully) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, location) = arrange_in_play(&mut machine, p2, &f.location);
    move_character(&mut machine, bully, location);

    machine
        .submit(TurnCommand::Challenge { challenger: bully, defender: location })
        .expect("challenge the location");

    assert!(
        !machine.state().objects.contains_key(&location),
        "CR 1.8.1.4: the location was banished at its willpower"
    );
    assert_eq!(at_location(&machine, bully), None, "CR 5.6.6: the character is no longer located");
    assert!(
        machine.state().objects.contains_key(&bully),
        "CR 5.6.6: the character remains in play"
    );
    assert_eq!(
        machine.state().objects.get(&bully).map(|o| o.damage),
        Some(0),
        "CR 4.6.8.3: the location dealt no damage back"
    );
}

#[test]
fn challenging_a_location_deals_no_retaliation_damage() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let sturdy = sturdy_location(&f);
    machine.state_mut().add_definition(sturdy.clone());
    let (_, bully) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, location) = arrange_in_play(&mut machine, p2, &sturdy);

    machine
        .submit(TurnCommand::Challenge { challenger: bully, defender: location })
        .expect("challenge the location");

    // The 5-willpower location survives the 3-damage hit, so the placed
    // damage is observable (CR 4.6.6, CR 4.6.8.3).
    assert_eq!(
        machine.state().objects.get(&location).map(|o| o.damage),
        Some(3),
        "CR 4.6.8.3: the location took the challenger's strength in damage"
    );
    assert_eq!(
        machine.state().objects.get(&bully).map(|o| o.damage),
        Some(0),
        "CR 4.6.8.3: a location deals no damage back"
    );
}

#[test]
fn set_step_gains_location_lore() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.location.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the location");
    let location = machine.state().object_for_instance(card).expect("location object");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "playing does not gain lore");

    // End p1's turn and p2's turn; p1's next Set step gains the lore.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end the second turn");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "CR 3.2.2.2: Set-step lore");
    let lore_events: Vec<_> = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::LoreGained && event.source == Some(location))
        .collect();
    assert_eq!(lore_events.len(), 1, "one event per location");
    assert_eq!(lore_events[0].cause, EventCause::Rule, "not a triggered ability");
}

#[test]
fn location_lore_is_gained_only_for_its_controller() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.location.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the location");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    // p2 ends their turn without a location of their own.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end the second turn");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1);
    assert_eq!(machine.state().lore_of(p2).expect("lore"), 0);
}

#[test]
fn moving_a_location_object_as_the_character_is_rejected() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, first) = arrange_in_play(&mut machine, p1, &f.location);
    let (_, second) = arrange_in_play(&mut machine, p1, &f.location);
    let before = machine.state().clone();

    // CR 4.7.1: only characters move; a location object is not a mover.
    let rejection = rejection(
        machine.submit(TurnCommand::MoveCharacterToLocation { character: first, location: second }),
    );
    assert!(matches!(rejection.kind, RejectionKind::InvalidObject { .. }));
    assert_eq!(*machine.state(), before, "the rejected move changed nothing");
}

#[test]
fn a_loreless_location_gains_no_set_step_lore() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let quiet = quiet_location(&f);
    machine.state_mut().add_definition(quiet.clone());
    let (_, location) = arrange_in_play(&mut machine, p1, &quiet);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end the second turn");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no lore without a Lore part");
    let lore_events: Vec<_> = machine
        .state()
        .events
        .log
        .iter()
        .filter(|event| event.kind == EventKind::LoreGained && event.source == Some(location))
        .collect();
    assert!(lore_events.is_empty(), "a lore-less location records no LoreGained event");
}

/// A location watching "Whenever a character quests while here, gain
/// 1 lore." (CR 5.6.6): the event-source subject must be at the watching
/// location for the trigger to queue.
#[expect(clippy::expect_used, reason = "test helper")]
fn while_here_location(f: &crate::support::Fixtures) -> CardDefinition {
    let mut definition = f.location.clone();
    definition.id = "star-haven-here".parse::<CardDefinitionId>().expect("valid id");
    definition.name = CardName { name: "Star Haven".to_string(), also_named: vec![] };
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("here_quest_lore").expect("ability id")),
        trigger: TriggerExpr::EventAtLocation {
            subject: HereSubject::EventSource,
            trigger: Box::new(TriggerExpr::CharacterQuested { card: None, player: None }),
        },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))];
    definition
}

#[test]
fn a_while_here_quest_trigger_fires_only_for_a_character_at_the_location() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let haven = while_here_location(&f);
    machine.state_mut().add_definition(haven.clone());
    let (_, haven_object) = arrange_in_play(&mut machine, p1, &haven);

    // A quester moved to the location and a quester left at large.
    let (_, at_home) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, away) = arrange_in_play(&mut machine, p1, &f.quester);
    move_character(&mut machine, at_home, haven_object);

    // The quester at the location quests: the quest's own lore lands
    // first (CR 4.5.2), then the location's "while here" trigger
    // resolves from the bag.
    machine.submit(TurnCommand::Quest { object: at_home }).expect("quest here");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        3,
        "2 quest lore plus the location trigger's lore"
    );

    // The quester at large quests: no "while here" match, so only the
    // quest's own lore lands and nothing queues.
    machine.submit(TurnCommand::Quest { object: away }).expect("quest away");
    assert!(
        machine.pending_choice().is_none(),
        "a quest by a character at no location queues nothing"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 5, "only the quest's own lore");
}
