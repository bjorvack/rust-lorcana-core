//! Replay determinism: full command sequences and primitive families across turn boundaries.

use crate::support::{deal_to_hand, fixtures, inkwell, player_ids, run_primitive_integration};
use lorcana_core::expression::values::Zone;
use lorcana_core::state::Player;
use lorcana_core::turn::{TurnCommand, TurnMachine};

// ----------------------------------------------------------------------
// Full-flow replay determinism
// ----------------------------------------------------------------------

#[test]
fn a_full_command_sequence_replays_identically() {
    let run = |seed: u64| {
        let (p1, p2) = player_ids();
        let f = fixtures();
        let definitions = vec![f.quester.clone(), f.filler.clone(), f.bully.clone()];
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
            machine.submit(TurnCommand::Mulligan { player, cards: Vec::new() }).expect("keep");
        }
        // Turn 1: ink, play, quest.
        inkwell(&mut machine, p1, &f.filler.id, 3);
        let quester = deal_to_hand(&mut machine, p1, &f.quester.id, 1).remove(0);
        machine.submit(TurnCommand::Ink { card: quester }).expect("ink");
        let bully = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
        machine
            .submit(TurnCommand::PlayCard {
                card: bully,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play");
        machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
        // Turn 2: opponent quests nothing; end immediately.
        machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
        (
            machine.state().events.log.iter().map(|event| event.kind).collect::<Vec<_>>(),
            machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec(),
            machine.state().resources.lore.clone(),
        )
    };
    assert_eq!(run(11), run(11), "the same seed reproduces the whole turn cycle");
    assert_ne!(run(11).1, run(12).1, "a different seed changes the deck order");
}

// ----------------------------------------------------------------------
// Integration gate: the primitive families replay across turn boundaries
// ----------------------------------------------------------------------

#[test]
fn primitive_families_replay_identically_across_turn_boundaries() {
    assert_eq!(
        run_primitive_integration(),
        run_primitive_integration(),
        "the same seed reproduces the whole primitive pipeline"
    );
}
