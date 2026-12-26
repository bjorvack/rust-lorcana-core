//! Turn lifecycle: setup and mulligan replay identity, start-of-turn and end-of-turn ordering.

use crate::support::{
    arrange_in_play, character, fixtures, machine, pending_bag_entry, pending_outcome, player_ids,
    rejection,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ConditionTiming, TriggeredAbility,
};
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    Characteristic, Duration, PlayerRef, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::state::{
    AmountTiming, ApplicationMode, CardInstanceId, ModifierOperation, Player, TurnPhase, Visibility,
};
use lorcana_core::turn::{RejectionKind, TurnCommand, TurnMachine, TurnOutcome};

// ----------------------------------------------------------------------
// Task 1.1: deterministic setup and mulligan
// ----------------------------------------------------------------------

#[test]
fn seeded_setup_and_mulligan_choices_replay_identically() {
    let run = |seed: u64, mulligan_p1: bool| {
        let (p1, p2) = player_ids();
        let f = fixtures();
        let definitions = vec![f.filler.clone(), f.quester.clone()];
        let mut decks = std::collections::BTreeMap::new();
        let mut hero_deck = vec![f.filler.id.clone(); 40];
        for slot in hero_deck.iter_mut().step_by(3) {
            *slot = f.quester.id.clone();
        }
        decks.insert(p1, hero_deck);
        decks.insert(p2, vec![f.filler.id.clone(); 40]);
        let mut machine =
            TurnMachine::setup(seed, &[Player::new(p1), Player::new(p2)], definitions, &decks)
                .expect("setup");
        while let Some(player) = machine.awaiting_mulligan() {
            let cards = if player == p1 && mulligan_p1 {
                let hand: Vec<CardInstanceId> =
                    machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
                hand[..2].to_vec()
            } else {
                Vec::new()
            };
            machine.submit(TurnCommand::Mulligan { player, cards }).expect("mulligan");
        }
        let p1_deck = machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec();
        let p1_hand = machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
        let events: Vec<_> =
            machine.state().events.log.iter().map(|event| (event.kind, event.sequence)).collect();
        (p1_deck, p1_hand, events)
    };

    let first = run(42, true);
    let replay = run(42, true);
    assert_eq!(first, replay, "same seed and recorded choices reproduce everything");
    let other_seed = run(43, true);
    assert_ne!(first.0, other_seed.0, "a different seed shuffles the deck differently");
}

#[test]
fn mulligan_returns_selected_cards_and_redraws_to_seven() {
    let (p1, p2) = player_ids();
    let f = fixtures();
    let definitions = vec![f.quester.clone(), f.filler.clone()];
    let mut decks = std::collections::BTreeMap::new();
    let mut hero_deck = vec![f.filler.id.clone(); 40];
    for slot in hero_deck.iter_mut().step_by(3) {
        *slot = f.quester.id.clone();
    }
    decks.insert(p1, hero_deck);
    decks.insert(p2, vec![f.filler.id.clone(); 40]);
    let mut machine =
        TurnMachine::setup(7, &[Player::new(p1), Player::new(p2)], definitions, &decks)
            .expect("setup");
    // Player 1 mulligans the first two cards of their hand.
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    let sent_back: Vec<CardInstanceId> = hand[..2].to_vec();
    machine.submit(TurnCommand::Mulligan { player: p1, cards: sent_back.clone() }).expect("go");
    machine.submit(TurnCommand::Mulligan { player: p2, cards: Vec::new() }).expect("keep");

    let hand_now = machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand");
    assert_eq!(hand_now.len(), 7, "the hand refills to seven");
    // CR 2.2.2.3: a player who altered their hand shuffles afterward, so
    // the returned cards are back in the deck in arbitrary positions.
    let deck_now = machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck");
    for card in &sent_back {
        assert!(deck_now.contains(card), "the returned card went back to the deck");
    }
    assert_eq!(deck_now.len() + hand_now.len(), 40, "no cards were lost or duplicated");
    // Player 2 kept their hand, so their deck was never shuffled.
    let p2_hand = machine.state().zones.cards_in_zone(Zone::Hand, p2).expect("hand");
    assert_eq!(p2_hand.len(), 7);
    let _ = f;
}

// ----------------------------------------------------------------------
// Task 1.2: start-of-turn ordering
// ----------------------------------------------------------------------

#[test]
fn start_of_turn_readies_and_draws_before_main_opens() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // Turn 1: the starting player skips the draw step (CR 3.2.3.1).
    let hand_before = machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").len();
    assert_eq!(hand_before, 7, "the first turn draws no card");
    assert_eq!(machine.state().turn.phase, TurnPhase::Main);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    assert!(matches!(pending_outcome(&machine), TurnOutcome::AwaitingAction));
    assert_eq!(machine.state().turn.active_player, p2);
    // CR 3.3.2: ending the turn is the active player's declaration; a
    // non-active player's command is rejected.
    let end_rejected = rejection(machine.submit(TurnCommand::EndTurn { player: p1 }));
    assert!(matches!(end_rejected.kind, RejectionKind::NotActivePlayer { .. }));
    // Player 2 drew during their start-of-turn phase (CR 3.2.3.1).
    let p2_hand = machine.state().zones.cards_in_zone(Zone::Hand, p2).expect("hand").len();
    assert_eq!(p2_hand, 8, "player 2 drew one card before the Main Phase opened");

    // An exerted object and exerted ink ready during the next Ready step,
    // before main-phase commands are accepted again.
    let (_, object) = arrange_in_play(&mut machine, p2, &f.quester);
    machine.state_mut().exert_object(object).expect("exert");
    let ink_card = machine.state_mut().create_instance(f.filler.id.clone(), p2).expect("create");
    machine
        .state_mut()
        .place_card(ink_card, Zone::Inkwell, p2, Visibility::FaceDown, None)
        .expect("ink");
    machine.state_mut().exert_ink(ink_card).expect("exert ink");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 3");

    let ready = machine.state().objects.get(&object).expect("object").ready;
    assert!(ready, "the Ready step readied the character before the Main Phase");
    assert!(
        !machine.state().resources.exerted_ink.contains(&ink_card),
        "the Ready step readied the inkwell"
    );
    assert_eq!(machine.state().turn.active_player, p2);
}

#[test]
fn commands_are_rejected_while_turn_structure_is_running() {
    let (p1, p2) = player_ids();
    let f = fixtures();
    let definitions = vec![f.quester.clone(), f.filler.clone()];
    let mut decks = std::collections::BTreeMap::new();
    decks.insert(p1, vec![f.filler.id.clone(); 40]);
    decks.insert(p2, vec![f.filler.id.clone(); 40]);
    let mut machine =
        TurnMachine::setup(7, &[Player::new(p1), Player::new(p2)], definitions, &decks)
            .expect("setup");
    // Setup is not complete until every mulligan decision arrived.
    let rejection = rejection(machine.submit(TurnCommand::Ink { card: CardInstanceId::new(999) }));
    assert!(matches!(rejection.kind, RejectionKind::TurnStructurePending));
}

// ----------------------------------------------------------------------
// Task 1.3: end-of-turn ordering
// ----------------------------------------------------------------------

#[test]
fn end_of_turn_resolves_triggers_while_this_turn_effects_still_apply() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, object) = arrange_in_play(&mut machine, p1, &f.endwatcher);

    // A "this turn" strength modifier is active through the End-of-Turn
    // Phase so end-of-turn triggers still read it (CR 3.4.1.1).
    machine
        .state_mut()
        .add_modifier(
            object,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(2),
            AmountTiming::ResolvedOnce,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
            p1,
        )
        .expect("add modifier");
    let modified =
        machine.state().effective_characteristic(object, Characteristic::Strength).expect("stat");
    assert_eq!(modified, 4);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    // The end-of-turn trigger waits in the bag; the phase cannot advance
    // past the trigger step until it resolves.
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    // The trigger resolved while the modifier applied: it gained the
    // modified strength as lore, not the printed value.
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 4, "trigger read the modified value");
    // The "this turn" effect ended during the phase (CR 3.4.1.2).
    assert!(
        machine
            .state()
            .modifier_registry
            .characteristic
            .values()
            .all(|m| m.duration != Duration::ThisTurn),
        "this-turn modifiers expired"
    );
    let after =
        machine.state().effective_characteristic(object, Characteristic::Strength).expect("stat");
    assert_eq!(after, 2, "the strength reverted after expiry");
    // The bag drained and the next turn began with its final check done.
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert!(machine.state().zones.bag_is_empty(p2).expect("bag"));
    assert_eq!(machine.state().turn.active_player, p2);
}

#[test]
fn a_card_drawn_trigger_fires_for_an_opponent_draw_on_their_own_turn() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // Diablo's shape: "During each opponent's turn, whenever they draw a
    // card ... you may draw a card." The CardDrawn trigger scopes to the
    // opponent's draws made during the drawer's own turn; diablo's "while
    // this character is exerted" is its own guard, tested at the card level.
    let watcher = character(
        "card-drawn-watcher",
        "Watcher",
        "Drawn",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("draw_lore").expect("ability id")),
            trigger: TriggerExpr::CardDrawn { player: Some(PlayerRef::Opponent), own_turn: true },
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
        }))],
    );
    machine.state_mut().add_definition(watcher.clone());
    arrange_in_play(&mut machine, p1, &watcher);

    // Turn 2 begins with the opponent active: the opponent draws at the
    // start of their turn (CR 3.2.3.1), and the watcher's trigger queues
    // because the draw is the opponent's, on their own turn.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the draw trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the opponent's own-turn draw fired the CardDrawn trigger"
    );
}
