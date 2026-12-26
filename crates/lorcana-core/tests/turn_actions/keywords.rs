//! Set 1 keyword behaviors: challenge legality, damage, quest, and turn end.

use crate::support::{
    arrange_in_play, deal_to_hand, inkwell, machine, pending_bag_entry, player_ids, rejection,
};
use lorcana_core::expression::ability::{AbilityId, Permission};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{Characteristic, Duration, EventKind, ValueExpr, Zone};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::state::{
    AmountTiming, ApplicationMode, GameEndReason, ModifierOperation, Visibility,
};
use lorcana_core::turn::{RejectionKind, TurnCommand, TurnOutcome};

// ----------------------------------------------------------------------
// Set 1 keywords: challenge legality, damage, quest, and turn end
// ----------------------------------------------------------------------

#[test]
fn evasive_blocks_non_evasive_challengers_and_a_grant_lifts_the_block() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.evasive);
    machine.state_mut().exert_object(defender).expect("exert defender");

    let rejected = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));

    // A granted Evasive lets the same challenger proceed (CR 8.6.1).
    machine
        .state_mut()
        .grant_keyword(challenger, Keyword::Evasive, None, Duration::ThisTurn, p1, None)
        .expect("grant evasive");
    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
}

#[test]
fn an_evasive_challenger_may_challenge_an_evasive_defender() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.evasive);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.evasive);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
}

#[test]
fn bodyguard_played_exerted_enters_exerted_and_must_be_challenged() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bodyguard.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: true,
        })
        .expect("play Bodyguard exerted");
    let bodyguard = machine.state().object_for_instance(card).expect("played object");
    assert!(
        !machine.state().objects.get(&bodyguard).expect("object").ready,
        "Bodyguard's optional entry applies as the card enters play"
    );

    let (_, other) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine.state_mut().exert_object(other).expect("exert other defender");
    let (_, challenger) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");

    // CR 8.3.3: entering exerted makes the Bodyguard able to be challenged,
    // so the opponent cannot choose the other exerted character instead.
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: other }));
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));
    machine.submit(TurnCommand::Challenge { challenger, defender: bodyguard }).expect("challenge");
}

#[test]
fn a_bodyguard_must_be_challenged_if_able() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, bodyguard) = arrange_in_play(&mut machine, p2, &f.bodyguard);
    let (_, other) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(bodyguard).expect("exert bodyguard");
    machine.state_mut().exert_object(other).expect("exert other");

    // CR 8.3.3: the challenger must choose the Bodyguard if able.
    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: other }));
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));
    machine.submit(TurnCommand::Challenge { challenger, defender: bodyguard }).expect("challenge");
}

#[test]
fn bodyguard_eligibility_ends_when_it_leaves_play() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, bodyguard) = arrange_in_play(&mut machine, p2, &f.bodyguard);
    let (_, other) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(bodyguard).expect("exert bodyguard");
    machine.state_mut().exert_object(other).expect("exert other");
    let bodyguard_top = machine.state().objects.get(&bodyguard).expect("object").top_instance();
    machine
        .state_mut()
        .move_object(bodyguard, Zone::Discard, p2, Visibility::FaceUp)
        .expect("remove bodyguard");
    assert!(machine.state().object_for_instance(bodyguard_top.expect("top")).is_none());

    machine.submit(TurnCommand::Challenge { challenger, defender: other }).expect("challenge");
}

#[test]
fn challenger_bonus_applies_during_damage_and_ends_after_the_challenge() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.challenger_bonus);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // Challenger +2 on strength 3 deals 5 damage, banishing the defender
    // through the post-damage game-state check (CR 8.5.1, CR 1.8.1.4).
    assert!(machine.state().object_for_instance(defender_top).is_none());
    assert!(machine
        .state()
        .zones
        .cards_in_zone(Zone::Discard, p2)
        .expect("discard")
        .contains(&defender_top));
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    // The bonus does not persist outside the challenge (CR 8.5.1, CR 4.6.7).
    assert_eq!(
        machine
            .state()
            .effective_characteristic(challenger, Characteristic::Strength)
            .expect("strength"),
        3
    );
}

#[test]
fn reckless_cannot_quest_but_may_still_exert_for_abilities() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, reckless) = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
    inkwell(&mut machine, p1, &f.filler.id, 1);

    let rejected = rejection(machine.submit(TurnCommand::Quest { object: reckless }));
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));

    // CR 8.7.4: a Reckless character can still exert to use abilities.
    machine
        .submit(TurnCommand::ActivateAbility {
            object: reckless,
            ability: AbilityId::new("ping").expect("id"),
        })
        .expect("activate");
}

#[test]
fn reckless_blocks_the_end_of_turn_only_while_a_target_exists() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, reckless) = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // CR 8.7.3: a ready Reckless character with a legal target blocks the
    // end of the turn.
    let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
    assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));

    // Exerting the Reckless character resolves the requirement.
    machine.state_mut().exert_object(reckless).expect("exert reckless");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
}

#[test]
fn reaching_twenty_lore_ends_the_game_at_the_checkpoint() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, quester) = arrange_in_play(&mut machine, p1, &f.quester);
    machine.state_mut().gain_lore(p1, 18).expect("arrange lore");

    // CR 1.8.1.1 with CR 1.8.5: the quest's game-state check sees 20 lore
    // and ends the game at the checkpoint, not at the end of the turn.
    let outcome = machine.submit(TurnCommand::Quest { object: quester }).expect("quest");
    let TurnOutcome::GameEnded { result } = outcome else {
        panic!("expected the game to end, got {outcome:?}");
    };
    assert_eq!(result.winner, p1);
    assert_eq!(result.reason, GameEndReason::LoreReached20);

    // CR 2.3.3: the ended game rejects every command.
    let rejected = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
    assert!(matches!(rejected.kind, RejectionKind::GameEnded { .. }));
}

#[test]
fn simultaneous_twenty_lore_resolves_in_turn_order_from_the_active_player() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("pass the turn to p2");
    machine.state_mut().gain_lore(p1, 20).expect("arrange lore");
    machine.state_mut().gain_lore(p2, 20).expect("arrange lore");

    // CR 1.8.4: simultaneous results resolve in turn order starting at the
    // active player, so p2 wins even though p1 comes first in player order.
    let outcome = machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
    let TurnOutcome::GameEnded { result } = outcome else {
        panic!("expected the game to end, got {outcome:?}");
    };
    assert_eq!(result.winner, p2);
    assert_eq!(result.reason, GameEndReason::LoreReached20);
}

#[test]
fn ending_the_turn_with_an_empty_deck_loses_the_game() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    // CR 1.8.1.2 with CR 2.3.3.2: a player whose turn ends with no cards
    // in their deck loses the game.
    let deck: Vec<_> = machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec();
    for card in deck {
        machine
            .state_mut()
            .move_card(card, Zone::Discard, p1, Visibility::FaceUp, None)
            .expect("discard deck card");
    }

    let outcome = machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    let TurnOutcome::GameEnded { result } = outcome else {
        panic!("expected the game to end, got {outcome:?}");
    };
    assert_eq!(result.winner, p2);
    assert_eq!(result.reason, GameEndReason::DeckOut);

    let rejected = rejection(machine.submit(TurnCommand::EndTurn { player: p2 }));
    assert!(matches!(rejected.kind, RejectionKind::GameEnded { .. }));
}

#[test]
fn a_drying_reckless_character_does_not_block_the_end_of_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // The Reckless character was played this turn, so it is drying; the
    // exerted opposing character exists but cannot legally be challenged
    // by a drying character without Rush (CR 8.9.1 with CR 8.7.3).
    let (_, reckless) = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
    machine.state_mut().objects.get_mut(&reckless).expect("reckless").drying = true;
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("drying reckless allows end turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end p2's turn");

    // Once the character is dry it must challenge if able again: re-exert
    // a defender (it readied during its controller's turn) and the same
    // position blocks the end of the turn (CR 8.7.3).
    machine.state_mut().exert_object(defender).expect("re-exert defender");
    let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
    assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));
}

#[test]
fn reckless_allows_the_end_of_turn_when_no_legal_target_exists() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, _reckless) = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.evasive);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // The only opposing exerted character has Evasive and the Reckless
    // character does not, so no legal challenge exists (CR 8.6.1).
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
}

#[test]
fn rush_challenges_on_the_turn_played() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // The character entered play this turn, so it is drying (CR 1.7.5).
    let (_, rusher) = arrange_in_play(&mut machine, p1, &f.rusher);
    machine.state_mut().objects.get_mut(&rusher).expect("object").drying = true;
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // CR 8.9.1: Rush challenges as though it were in play at the beginning
    // of the turn.
    machine.submit(TurnCommand::Challenge { challenger: rusher, defender }).expect("challenge");
}

#[test]
fn rush_does_not_override_the_ready_requirement() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, rusher) = arrange_in_play(&mut machine, p1, &f.rusher);
    machine.state_mut().objects.get_mut(&rusher).expect("object").drying = true;
    machine.state_mut().exert_object(rusher).expect("exert rusher");
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger: rusher, defender }));
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
}

#[test]
fn support_adds_resolved_strength_to_another_character_until_the_turn_ends() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, supporter) = arrange_in_play(&mut machine, p1, &f.supporter);
    let (ally_card, ally) = arrange_in_play(&mut machine, p1, &f.quester);
    let (opponent_card, _) = arrange_in_play(&mut machine, p2, &f.bully);

    machine.submit(TurnCommand::Quest { object: supporter }).expect("quest");
    // The Support trigger waits in the bag with the quest triggers
    // (CR 8.13.1, CR 4.5.2).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");

    // The optional Support clause awaits acceptance.
    assert!(
        matches!(machine.pending_choice().expect("pending").request, ChoiceRequest::Optional),
        "Support's 'you may' awaits the controller"
    );
    machine.submit_optional(OptionalAnswer::Accepted).expect("accept");
    let ChoiceRequest::Cards { candidates, quantity: _ } =
        machine.pending_choice().expect("pending").request
    else {
        panic!("expected the target choice");
    };
    // "another chosen character" (CR 8.13.1): any character in play except
    // the questing one, opposing characters included.
    assert_eq!(candidates.len(), 2);
    assert!(candidates.contains(&ally_card));
    assert!(candidates.contains(&opponent_card));

    machine.submit_cards(&[ally_card]).expect("choose the ally");
    let boosted =
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength");
    assert_eq!(boosted, 5, "the ally gained the supporter's current strength of 3");

    // The stored amount does not follow later source changes.
    machine
        .state_mut()
        .add_modifier(
            supporter,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(2),
            AmountTiming::Continuous,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
            p1,
        )
        .expect("buff supporter");
    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        5,
        "the resolved Support amount does not change with the source"
    );

    // The Support bonus ends at the end of the turn (CR 8.13.1, CR 3.4.1.2).
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        2,
        "the Support modifier expired with the turn"
    );
}

#[test]
fn support_records_the_chosen_character_for_watchers() {
    // The recording clause inside Support publishes the choice as a
    // CardChosen event (CR 8.13.1), so "whenever one of your characters is
    // chosen for Support" abilities can watch it. The event carries the
    // supporter as its source and the chosen character as its subject, and
    // recording does not change the resolution outcome.
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, supporter) = arrange_in_play(&mut machine, p1, &f.supporter);
    let (ally_card, _) = arrange_in_play(&mut machine, p1, &f.quester);

    machine.submit(TurnCommand::Quest { object: supporter }).expect("quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");
    machine.submit_optional(OptionalAnswer::Accepted).expect("accept");
    machine.submit_cards(&[ally_card]).expect("choose the ally");

    let event = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::CardChosen)
        .expect("the choice was published")
        .clone();
    assert_eq!(event.source, Some(supporter), "the supporter is the event's source");
    assert_eq!(event.affected_cards, vec![ally_card], "the chosen character is the subject");
    assert_eq!(
        machine
            .state()
            .events
            .log
            .iter()
            .filter(|event| event.kind == EventKind::CardChosen)
            .count(),
        1,
        "the choice was published exactly once"
    );
    assert!(machine.pending_choice().is_none(), "recording the choice leaves no pending work");
}

#[test]
fn support_may_be_declined() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, supporter) = arrange_in_play(&mut machine, p1, &f.supporter);
    let (_, ally) = arrange_in_play(&mut machine, p1, &f.quester);

    machine.submit(TurnCommand::Quest { object: supporter }).expect("quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");
    machine.submit_optional(OptionalAnswer::Declined).expect("decline");

    assert!(
        machine.pending_choice().is_none(),
        "the declined Support clause resolved with no effect"
    );
    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        2
    );
}

#[test]
fn support_with_no_legal_target_resolves_with_no_effect() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, supporter) = arrange_in_play(&mut machine, p1, &f.supporter);

    machine.submit(TurnCommand::Quest { object: supporter }).expect("quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");
    machine.submit_optional(OptionalAnswer::Accepted).expect("accept");
    assert!(
        machine.pending_choice().is_none(),
        "Support with no legal target resolved with no effect"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the quest still gained lore");
}

#[test]
fn ward_blocks_an_opponents_target_choice() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (caster_card, caster) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, warded) = arrange_in_play(&mut machine, p2, &f.ward);
    let warded_card = machine.state().objects.get(&warded).expect("object").top_instance();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let hex = deal_to_hand(&mut machine, p1, &f.hex.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: hex,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play hex");
    let ChoiceRequest::Cards { candidates, quantity: _ } =
        machine.pending_choice().expect("pending").request
    else {
        panic!("expected the target choice");
    };
    assert_eq!(
        candidates,
        vec![caster_card],
        "the opponent's Ward character is not offered (CR 8.15.1)"
    );
    assert!(
        machine.submit_cards(&[warded_card.expect("ward top")]).is_err(),
        "submitting a Ward character is illegal"
    );
    machine.submit_cards(&[caster_card]).expect("choose own character");
    assert_eq!(
        machine
            .state()
            .effective_characteristic(caster, Characteristic::Strength)
            .expect("strength"),
        4,
        "the hex resolved on the legal target"
    );
}

#[test]
fn ward_does_not_block_its_controller() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, _other) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, warded) = arrange_in_play(&mut machine, p1, &f.ward);
    let warded_card = machine.state().objects.get(&warded).expect("object").top_instance();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let hex = deal_to_hand(&mut machine, p1, &f.hex.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: hex,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play hex");
    let ChoiceRequest::Cards { candidates, quantity: _ } =
        machine.pending_choice().expect("pending").request
    else {
        panic!("expected the target choice");
    };
    assert!(
        candidates.contains(&warded_card.expect("ward top")),
        "the controller's own Ward character is offered"
    );
    machine.submit_cards(&[warded_card.expect("ward top")]).expect("choose own ward character");
    assert_eq!(
        machine
            .state()
            .effective_characteristic(warded, Characteristic::Strength)
            .expect("strength"),
        4,
        "the controller's Ward character received the modifier"
    );
    let _ = p2;
}

#[test]
fn a_second_quest_in_one_turn_queues_exactly_one_support_trigger() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, supporter) = arrange_in_play(&mut machine, p1, &f.supporter);
    let (_, _ally) = arrange_in_play(&mut machine, p1, &f.quester);

    // First quest resolves its Support trigger (declined).
    machine.submit(TurnCommand::Quest { object: supporter }).expect("quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");
    machine.submit_optional(OptionalAnswer::Declined).expect("decline");

    // Readied by an effect, the character quests again the same turn. The
    // still-live first carrier must not fire a second trigger for the new
    // quest event (CR 8.13.1).
    machine.state_mut().ready_object(supporter).expect("ready");
    machine.submit(TurnCommand::Quest { object: supporter }).expect("second quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve support trigger");
    machine.submit_optional(OptionalAnswer::Declined).expect("decline");

    assert!(
        machine.pending_choice().is_none(),
        "no further choice waits after the second quest's Support trigger"
    );
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "exactly one Support trigger queued for the second quest"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 2, "both quests gained lore");
}

#[test]
fn a_drying_reckless_rusher_still_blocks_the_end_of_turn() {
    // CR 8.9.1: Rush challenges as though the character were in play at the
    // beginning of the turn, so drying does not lift the requirement.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let mut reckless_rusher = f.reckless_pinger.clone();
    reckless_rusher.keywords.push(Keyword::Rush);
    machine.state_mut().add_definition(reckless_rusher.clone());
    let (_, reckless) = arrange_in_play(&mut machine, p1, &reckless_rusher);
    machine.state_mut().objects.get_mut(&reckless).expect("object").drying = true;
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
    assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));
}

#[test]
fn the_reckless_probe_applies_the_full_challenge_legality() {
    // CR 8.7.3: the requirement applies only while a legal challenge
    // actually exists — prevention, the Evasive limiter, non-character
    // objects, and the Bodyguard limiter all lift or redirect it.
    let (p1, p2) = player_ids();

    // Generated challenge prevention lifts the requirement.
    {
        let (mut machine, f) = machine();
        let (_, reckless) = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
        let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
        machine.state_mut().exert_object(defender).expect("exert defender");
        machine
            .state_mut()
            .add_rule_modifier(
                reckless,
                Permission::Challenge,
                None,
                Duration::ThisTurn,
                None,
                p1,
                None,
            )
            .expect("prevent challenge");
        machine
            .submit(TurnCommand::EndTurn { player: p1 })
            .expect("prevention lifts the requirement");
    }

    // A grounded Reckless character has no legal target while the only
    // exerted opposing character has Evasive.
    {
        let (mut machine, f) = machine();
        let _ = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
        let (_, evasive) = arrange_in_play(&mut machine, p2, &f.evasive);
        machine.state_mut().exert_object(evasive).expect("exert evasive");
        machine.submit(TurnCommand::EndTurn { player: p1 }).expect("no reachable target");
    }

    // Exerted non-character objects are not challenge targets.
    {
        let (mut machine, f) = machine();
        let _ = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
        let (_, location) = arrange_in_play(&mut machine, p2, &f.location);
        machine.state_mut().exert_object(location).expect("exert location");
        machine.submit(TurnCommand::EndTurn { player: p1 }).expect("locations are not targets");
    }

    // The Bodyguard limiter redirects the probe: the ordinary exerted
    // character is not a legal target while an able Bodyguard stands.
    {
        let (mut machine, f) = machine();
        let _ = arrange_in_play(&mut machine, p1, &f.reckless_pinger);
        let (_, other) = arrange_in_play(&mut machine, p2, &f.weakling);
        let (_, bodyguard) = arrange_in_play(&mut machine, p2, &f.bodyguard);
        machine.state_mut().exert_object(other).expect("exert other");
        machine.state_mut().exert_object(bodyguard).expect("exert bodyguard");
        let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
        assert!(matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }));
    }
}
