//! Behavior tests for encoded Set 1 cards using the real catalog data.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]
#![expect(clippy::panic, reason = "test-shape mismatches stay loud by design")]

mod support;

use lorcana_core::expression::values::{Characteristic, EventKind, PaymentPurpose};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::events::EventCause;
use lorcana_core::state::{PlayerId, Visibility, Zone};
use lorcana_core::turn::{TurnCommand, TurnMachine};
use support::{
    arrange_in_play, deal_to_hand, inkwell, load_registry, machine_with_catalog, pending_bag_entry,
    BehaviorScenario, ChoiceScript, EventExpectation, ObjectArrangement,
};

#[test]
fn ursula_power_hungry_lore_loss_drives_optional_draw() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ursula", p1, "ursula-power-hungry")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .lore(p2, 1)
        .script([ChoiceScript::bag_from_source("ursula"), ChoiceScript::accept()])
        .begin_behavior()
        .play_card("ursula");

    scenario
        .expect_lore(p2, 0)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_in_play("ursula", p1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn friends_on_the_other_side_draws_two_cards() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("friends", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .play_card("friends");

    scenario
        .expect_zone_count(Zone::Hand, p1, 2)
        .expect_in_zone("friends", Zone::Discard, p1)
        .expect_event_order(&[EventKind::PlayedCard, EventKind::CardDrawn, EventKind::CardDrawn]);
}

#[test]
fn jafar_keeper_of_secrets_strength_tracks_hand_size_continuously() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let jafar: CardDefinitionId = "jafar-keeper-of-secrets".parse().expect("jafar id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let object = arrange_in_play(&mut machine, p1, &jafar);
    let strength = |machine: &TurnMachine| {
        machine
            .state()
            .effective_characteristic(object, Characteristic::Strength)
            .expect("strength")
    };

    // Setup deals an opening hand; clear it so the count is controlled.
    let opening: Vec<_> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for card in opening {
        machine
            .state_mut()
            .move_card(card, Zone::Discard, p1, Visibility::FaceUp, None)
            .expect("clear hand");
    }
    assert_eq!(strength(&machine), 0, "printed zero with an empty hand");

    let dealt = (0..3).map(|_| deal_to_hand(&mut machine, p1, &filler)).collect::<Vec<_>>();
    assert_eq!(strength(&machine), 3, "+1 per card in hand, no refresh event");
    machine
        .state_mut()
        .move_card(dealt[0], Zone::Discard, p1, Visibility::FaceUp, None)
        .expect("discard one");
    assert_eq!(strength(&machine), 2, "the count drops immediately");
}

#[test]
fn hades_king_of_olympus_counts_other_villains_once_each() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario.card_in_play("first", p1, "hades-king-of-olympus");
    scenario.expect_characteristic("first", Characteristic::Lore, 1);

    scenario.card_in_play("second", p1, "hades-king-of-olympus");
    scenario.expect_characteristic("first", Characteristic::Lore, 2).expect_characteristic(
        "second",
        Characteristic::Lore,
        2,
    );

    scenario.card_in_play("opposing", p2, "ursula-power-hungry");
    scenario.expect_characteristic("first", Characteristic::Lore, 2);

    scenario.card_in_play("friendly", p1, "ursula-power-hungry");
    scenario.expect_characteristic("first", Characteristic::Lore, 3);
    let friendly = scenario.object("friendly");
    scenario
        .machine_mut()
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish ursula");
    scenario.expect_characteristic("first", Characteristic::Lore, 2);
}

#[test]
fn starkey_hooks_henchman_gains_lore_only_while_a_captain_is_in_play() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let starkey: CardDefinitionId = "starkey-hooks-henchman".parse().expect("starkey id");
    let hook: CardDefinitionId = "captain-hook-forceful-duelist".parse().expect("hook id");
    let mut machine = machine_with_catalog(&registry);
    let object = arrange_in_play(&mut machine, p1, &starkey);
    let lore = |machine: &TurnMachine| {
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore")
    };
    assert_eq!(lore(&machine), 1, "printed lore with no Captain");

    arrange_in_play(&mut machine, p2, &hook);
    assert_eq!(lore(&machine), 1, "an opponent's Captain does not satisfy the condition");

    let friendly = arrange_in_play(&mut machine, p1, &hook);
    assert_eq!(lore(&machine), 2, "your Captain turns the bonus on immediately");
    machine
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish hook");
    assert_eq!(lore(&machine), 1, "and losing the Captain turns it off again");
}

use lorcana_core::expression::keyword::KeywordKind;

fn has_keyword(
    machine: &TurnMachine,
    object: lorcana_core::state::ObjectInstanceId,
    kind: KeywordKind,
) -> bool {
    machine.state().has_keyword(object, kind).expect("keyword query")
}

#[test]
fn aurora_dreaming_guardian_grants_ward_to_other_characters_only() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let aurora: CardDefinitionId = "aurora-dreaming-guardian".parse().expect("aurora id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let aurora_object = arrange_in_play(&mut machine, p1, &aurora);
    let ally = arrange_in_play(&mut machine, p1, &filler);

    assert!(has_keyword(&machine, ally, KeywordKind::Ward), "the ally gains Ward");
    assert!(!has_keyword(&machine, aurora_object, KeywordKind::Ward), "Aurora excludes herself");

    machine
        .state_mut()
        .move_object(aurora_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish aurora");
    assert!(!has_keyword(&machine, ally, KeywordKind::Ward), "Ward ceases with its source");
}

#[test]
fn pascal_gains_evasive_only_with_another_character_in_play() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let pascal: CardDefinitionId = "pascal-rapunzels-companion".parse().expect("pascal id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let pascal_object = arrange_in_play(&mut machine, p1, &pascal);

    assert!(!has_keyword(&machine, pascal_object, KeywordKind::Evasive), "alone, no Evasive");
    let ally = arrange_in_play(&mut machine, p1, &filler);
    assert!(has_keyword(&machine, pascal_object, KeywordKind::Evasive), "an ally switches it on");
    assert!(!has_keyword(&machine, ally, KeywordKind::Evasive), "the ally itself is unaffected");
    machine
        .state_mut()
        .move_object(ally, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish ally");
    assert!(!has_keyword(&machine, pascal_object, KeywordKind::Evasive), "alone again, off");
}

#[test]
fn robin_hood_gains_evasive_only_during_the_controllers_turn() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let robin: CardDefinitionId = "robin-hood-unrivaled-archer".parse().expect("robin id");
    let mut machine = machine_with_catalog(&registry);
    let object = arrange_in_play(&mut machine, p1, &robin);

    assert_eq!(machine.state().turn.active_player, p1, "fixture sanity");
    assert!(has_keyword(&machine, object, KeywordKind::Evasive), "on during the controller's turn");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert!(!has_keyword(&machine, object, KeywordKind::Evasive), "off during the opponent's turn");
}

#[test]
fn flotsam_and_jetsam_grant_each_other_across_names() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let flotsam: CardDefinitionId = "flotsam-ursulas-spy".parse().expect("flotsam id");
    let jetsam: CardDefinitionId = "jetsam-ursulas-spy".parse().expect("jetsam id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let flotsam_object = arrange_in_play(&mut machine, p1, &flotsam);
    let jetsam_object = arrange_in_play(&mut machine, p1, &jetsam);
    let ally = arrange_in_play(&mut machine, p1, &filler);

    assert!(has_keyword(&machine, jetsam_object, KeywordKind::Rush), "Flotsam grants Jetsam Rush");
    assert!(
        has_keyword(&machine, flotsam_object, KeywordKind::Evasive),
        "Jetsam grants Flotsam Evasive"
    );
    // Flotsam carries printed Rush and Jetsam printed Evasive; the grants are
    // scoped by printed name, so an unrelated ally gains neither.
    assert!(!has_keyword(&machine, ally, KeywordKind::Rush), "an unrelated ally is untouched");
    assert!(!has_keyword(&machine, ally, KeywordKind::Evasive), "an unrelated ally is untouched");

    // A second copy of Jetsam does not double up the boolean grant, and the
    // name-scoped grant still reaches the first Jetsam only.
    let second_jetsam = arrange_in_play(&mut machine, p1, &jetsam);
    assert!(has_keyword(&machine, jetsam_object, KeywordKind::Rush), "still exactly granted");
    assert!(has_keyword(&machine, second_jetsam, KeywordKind::Rush), "every Jetsam benefits");
}

#[test]
fn mother_gothel_prevents_opposing_quests_only_while_exerted() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("gothel", p1, "mother-gothel-selfish-manipulator")
        .arrange_object("gothel", ObjectArrangement::new().exerted().dry())
        .card_in_play("opposing", p2, "abu-mischievous-monkey")
        .arrange_object("opposing", ObjectArrangement::new().ready().dry())
        .active_player(p2)
        .begin_behavior();

    let opposing = scenario.object("opposing");
    scenario.expect_command_rejected(TurnCommand::Quest { object: opposing });

    scenario.arrange_object("gothel", ObjectArrangement::new().ready());
    scenario.quest("opposing").expect_object_state("opposing", false, false, 0);
}

#[test]
fn ariel_on_human_legs_cannot_sing_but_can_quest() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let ariel: CardDefinitionId = "ariel-on-human-legs".parse().expect("ariel id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let ariel_object = arrange_in_play(&mut machine, p1, &ariel);
    machine.state_mut().ready_object(ariel_object).expect("ready ariel");
    machine.state_mut().objects.get_mut(&ariel_object).expect("object").drying = false;
    let plain = arrange_in_play(&mut machine, p1, &filler);
    machine.state_mut().ready_object(plain).expect("ready filler");
    machine.state_mut().objects.get_mut(&plain).expect("object").drying = false;

    // Ariel costs 3: high enough for cheap songs, ready, and dry — yet never
    // a singing candidate, while an unaffected character is.
    let candidates = lorcana_core::state::planner::singing_candidates(machine.state(), p1, 2)
        .expect("candidates");
    assert!(!candidates.contains(&ariel_object), "Ariel cannot exert to sing");
    assert!(candidates.contains(&plain), "the unaffected character still sings");

    // The prevention is scoped to singing: questing stays legal.
    machine.submit(TurnCommand::Quest { object: ariel_object }).expect("ariel can still quest");
}

#[test]
fn captain_hook_ruthless_pirate_makes_evasive_opponents_reckless_while_exerted() {
    let registry = load_registry();
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let hook: CardDefinitionId = "captain-hook-ruthless-pirate".parse().expect("hook id");
    let jetsam: CardDefinitionId = "jetsam-ursulas-spy".parse().expect("evasive id");
    let filler: CardDefinitionId = "abu-mischievous-monkey".parse().expect("filler id");
    let mut machine = machine_with_catalog(&registry);
    let hook_object = arrange_in_play(&mut machine, p1, &hook);
    // Jetsam carries printed Evasive; the filler does not.
    let evasive_object = arrange_in_play(&mut machine, p2, &jetsam);
    let plain_object = arrange_in_play(&mut machine, p2, &filler);
    machine.state_mut().exert_object(hook_object).expect("exert hook");

    assert!(
        has_keyword(&machine, evasive_object, KeywordKind::Reckless),
        "the Evasive opposing character gains Reckless"
    );
    assert!(
        !has_keyword(&machine, plain_object, KeywordKind::Reckless),
        "the non-Evasive opposing character does not"
    );

    machine.state_mut().ready_object(hook_object).expect("ready hook");
    assert!(
        !has_keyword(&machine, evasive_object, KeywordKind::Reckless),
        "the grant lifts the moment Hook readies"
    );
}

// ----------------------------------------------------------------------
// Vanilla playability and replay fixtures (tasks 1.3 and 2.1)
// ----------------------------------------------------------------------

#[test]
fn vanilla_representatives_play_and_resolve_across_the_turn_boundary() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("mickey", p1, "mickey-mouse-true-friend")
        .card_in_hand("dinglehopper", p1, "dinglehopper")
        .card_in_hand("chill", p1, "sudden-chill")
        .card_in_hand("opponent-card", p2, "aladdin-cornered-swordsman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .begin_behavior()
        .play_card("mickey");

    // A played character is drying and cannot quest this turn (CR 4.3.7).
    let mickey = scenario.object("mickey");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: mickey });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario
        .play_card("dinglehopper")
        .script([ChoiceScript::cards(&["opponent-card"])])
        .play_card("chill")
        .end_turn(p1)
        .end_turn(p2);

    scenario.expect_in_play("mickey", p1);
    scenario.expect_in_play("dinglehopper", p1);
    scenario.expect_in_zone("chill", Zone::Discard, p1);
    scenario.expect_in_zone("opponent-card", Zone::Discard, p2);

    scenario.quest("mickey").expect_lore(p1, 2);
}

#[test]
fn a_catalog_scenario_replays_identically() {
    let run = || {
        let p1 = PlayerId::new(1);
        let p2 = PlayerId::new(2);
        let mut scenario = BehaviorScenario::new();
        scenario
            .card_in_hand("mickey", p1, "mickey-mouse-true-friend")
            .card_in_hand("chill", p1, "sudden-chill")
            .card_in_hand("opponent-card", p2, "aladdin-cornered-swordsman")
            .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
            .begin_behavior()
            .play_card("mickey")
            .script([ChoiceScript::cards(&["opponent-card"])])
            .play_card("chill")
            .end_turn(p1)
            .end_turn(p2)
            .quest("mickey");

        let state = scenario.machine().state();
        (
            state.events.log.iter().map(|event| event.kind).collect::<Vec<_>>(),
            state.resources.lore.clone(),
            state
                .zones
                .cards_in_zone(Zone::Discard, p1)
                .expect("discard")
                .iter()
                .map(|card| {
                    state
                        .instances
                        .get(card)
                        .map(|instance| instance.definition_id.to_string())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>(),
            scenario.machine().state().zones.cards_in_zone(Zone::Hand, p2).expect("hand").len(),
        )
    };

    assert_eq!(run(), run(), "the same catalog scenario replays identically");
}

// ----------------------------------------------------------------------
// Task 2.2: applied stat modifiers, expiry, and printed-value preservation
// ----------------------------------------------------------------------

#[test]
fn applied_strength_modifiers_expire_without_touching_printed_values() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ally", p2, "abu-mischievous-monkey")
        .card_in_hand("temper", p1, "control-your-temper")
        .card_in_hand("betrayal", p1, "vicious-betrayal")
        .card_in_play("goons", p1, "goons-maleficents-underlings")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["ally"])])
        .play_card("temper")
        .script([ChoiceScript::cards(&["goons"])])
        .play_card("betrayal");
    // The debuff and the conditional buff are applied to the chosen
    // objects; Goons are not Villains, so they get the +2 branch (CR 6.6).
    scenario.expect_characteristic("ally", Characteristic::Strength, 1);
    scenario.expect_characteristic("goons", Characteristic::Strength, 4);
    let registry = load_registry();
    let abu = registry
        .definitions()
        .find(|definition| definition.id == "abu-mischievous-monkey".parse().expect("abu id"))
        .expect("abu definition");
    let goons = registry
        .definitions()
        .find(|definition| {
            definition.id == "goons-maleficents-underlings".parse().expect("goons id")
        })
        .expect("goons definition");
    let printed_strength = |definition: &CardDefinition| match &definition.kind {
        lorcana_core::schema::CardKind::Character { strength, .. } => Some(*strength),
        _ => None,
    };
    assert_eq!(printed_strength(abu), Some(3), "the printed strength is preserved");
    assert_eq!(printed_strength(goons), Some(2), "the printed strength is preserved");

    // The modifiers end at the turn boundary (CR 6.1.13.4).
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("ally", Characteristic::Strength, 3);
    scenario.expect_characteristic("goons", Characteristic::Strength, 2);
}

#[test]
fn a_play_trigger_applies_a_chosen_strength_modifier() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "abu-mischievous-monkey")
        .card_in_hand("megara", p1, "megara-pulling-the-strings")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("megara"), ChoiceScript::cards(&["victim"])])
        .play_card("megara");

    scenario.expect_characteristic("victim", Characteristic::Strength, 5);
    scenario.end_turn(p1).end_turn(p2);
    scenario.expect_characteristic("victim", Characteristic::Strength, 3);
}

// ----------------------------------------------------------------------
// Task 2.3: basic effect families with event traces
// ----------------------------------------------------------------------

#[test]
fn basic_damage_heal_banish_and_ready_families_trace_their_events() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "maui-demigod")
        .card_in_hand("cannons", p1, "fire-the-cannons")
        .card_in_hand("glow", p1, "healing-glow")
        .card_in_hand("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("cannons");

    // Damage: the event names the source and the victim.
    scenario.expect_object_state("victim", true, false, 2).expect_behavior_event(
        EventExpectation::new().kind(EventKind::DamageDealt).affected(&["victim"]),
    );

    // Healing: removing damage restores the object state.
    scenario
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("glow")
        .expect_object_state("victim", true, false, 0)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DamageRemoved));

    // Banish: the victim leaves play with provenance.
    scenario.script([ChoiceScript::cards(&["victim"])]).play_card("fire").expect_behavior_event(
        EventExpectation::new().kind(EventKind::Banished).affected(&["victim"]),
    );
    assert!(scenario.machine().state().object_for_instance(scenario.card("victim")).is_none());

    // Exert through a card's activated ability (Freeze), ending its turn.
    scenario
        .card_in_play("sleeper", p2, "abu-mischievous-monkey")
        .card_in_play("elsa", p1, "elsa-snow-queen")
        .script([ChoiceScript::cards(&["sleeper"])])
        .activate_ability("elsa", "freeze")
        .expect_object_state("sleeper", false, false, 0)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::ObjectExerted).affected(&["sleeper"]),
        );
}

#[test]
fn lore_gain_and_loss_moves_both_directions() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("aladdin", p1, "aladdin-street-rat")
        .card_in_hand("rapunzel", p1, "rapunzel-letting-down-her-hair")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .lore(p2, 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("aladdin")])
        .play_card("aladdin");

    // Each opponent loses 1 lore when Aladdin is played (CR 6.2 triggers).
    scenario.expect_lore(p2, 1);
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::LoreLost).affecting_players(&[p2]).affected(&[]),
    );
}

#[test]
fn rapunzel_tangle_makes_each_opponent_lose_one_lore() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("rapunzel", p1, "rapunzel-letting-down-her-hair")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 6)
        .lore(p2, 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("rapunzel")])
        .play_card("rapunzel");

    // TANGLE: each opponent loses 1 lore when Rapunzel is played, and the
    // controller loses none (CR 6.2).
    scenario.expect_lore(p2, 2).expect_lore(p1, 0);
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::LoreLost).affecting_players(&[p2]).affected(&[]),
    );
}

// ----------------------------------------------------------------------
// Task 3.1–3.4: the newly unblocked ability families in the real catalog
// ----------------------------------------------------------------------

#[test]
fn anna_prevents_the_chosen_characters_next_ready() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("elsa", p1, "elsa-snow-queen")
        .card_in_play("target", p2, "abu-mischievous-monkey")
        .arrange_object("target", ObjectArrangement::new().exerted().dry())
        .card_in_hand("anna", p1, "anna-heir-to-arendelle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("anna"), ChoiceScript::cards(&["target"])])
        .play_card("anna")
        .end_turn(p1);

    // During the target's next turn the ready step skips it (CR 6.1.13).
    scenario.end_turn(p2).expect_object_state("target", false, false, 0);
    scenario.end_turn(p1);
    scenario.end_turn(p2).expect_object_state("target", true, false, 0);
}

#[test]
fn anna_does_not_offer_own_characters_as_choices() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("elsa", p1, "elsa-snow-queen")
        .card_in_play("own", p1, "abu-mischievous-monkey")
        .card_in_play("opposing", p2, "abu-mischievous-monkey")
        .card_in_hand("anna", p1, "anna-heir-to-arendelle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4);
    let anna = scenario.card("anna");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: anna,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play anna");

    // The trigger sits in the bag; resolving it opens the target choice.
    let anna_bag = pending_bag_entry(scenario.machine());
    scenario.machine_mut().submit_bag_ability(anna_bag).expect("resolve anna's trigger");

    let ChoiceRequest::Cards { candidates, .. } =
        scenario.machine().pending_choice().expect("pending").request
    else {
        panic!("expected the target choice");
    };
    let own = scenario.card("own");
    let opposing = scenario.card("opposing");
    assert!(
        !candidates.contains(&own),
        "Anna's own character must not be offered for 'choose an opposing character': {candidates:?}"
    );
    assert!(
        candidates.contains(&opposing),
        "the opposing character must be offered: {candidates:?}"
    );
    assert!(
        scenario.machine_mut().submit_cards(&[own]).is_err(),
        "submitting the controller's own character must be illegal"
    );

    scenario.machine_mut().submit_cards(&[opposing]).expect("choose the opposing character");
    scenario.pump().expect("anna resolves");
}

#[test]
fn befuddle_cannot_choose_an_opposing_ward_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("own-ward", p1, "aladdin-prince-ali")
        .card_in_play("opposing-ward", p2, "aladdin-prince-ali")
        .card_in_hand("befuddle", p1, "befuddle")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1);
    let befuddle = scenario.card("befuddle");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: befuddle,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play befuddle");

    let ChoiceRequest::Cards { candidates, .. } =
        scenario.machine().pending_choice().expect("pending").request
    else {
        panic!("expected the return-to-hand choice");
    };
    let opposing_ward = scenario.card("opposing-ward");
    let own_ward = scenario.card("own-ward");
    assert!(
        !candidates.contains(&opposing_ward),
        "an opposing Ward character is not offered (CR 8.15.1): {candidates:?}"
    );
    assert!(
        candidates.contains(&own_ward),
        "the controller's own Ward character is offered: {candidates:?}"
    );

    scenario.machine_mut().submit_cards(&[own_ward]).expect("return the own Ward character");
    scenario.pump().expect("befuddle resolves");
    scenario.expect_in_zone("own-ward", Zone::Hand, p1);
}

#[test]
fn iago_grants_reckless_for_the_targets_next_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("iago", p1, "iago-loud-mouthed-parrot")
        .card_in_play("target", p2, "maui-demigod")
        .arrange_object("target", ObjectArrangement::new().ready().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["target"])])
        .activate_ability("iago", "you_got_a_problem");
    scenario.end_turn(p1);

    // The grant is inactive until the target's next turn starts (CR 6.1.13).
    scenario.expect_keyword("target", KeywordKind::Reckless, true);

    // Reckless prevents questing during the target's next turn (CR 8.7).
    let quest = TurnCommand::Quest { object: scenario.object("target") };
    let rejection = scenario.expect_command_rejected(quest);
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    // A ready Reckless character with a legal target must challenge before
    // its controller's turn can end (CR 8.7.3).
    scenario.challenge("target", "iago");
    scenario.end_turn(p2).end_turn(p1);
    scenario.expect_keyword("target", KeywordKind::Reckless, false);
    scenario.quest("target").expect_lore(p2, 3);
}
#[test]
fn genie_plays_a_cheap_action_for_free() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("genie", p1, "genie-powers-unleashed")
        .arrange_object("genie", ObjectArrangement::new().ready().dry())
        .card_in_hand("chill", p1, "sudden-chill")
        .card_in_hand("victim", p2, "aladdin-cornered-swordsman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("genie"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["chill"]),
            ChoiceScript::cards(&["victim"]),
        ])
        .quest("genie");

    // The accepted free play resolves the action through the shared play
    // seam, and the action still moves to the discard after its own
    // per-player choice (CR 1.5.5.3, CR 6.7.8).
    scenario.expect_in_zone("chill", Zone::Discard, p1).expect_in_zone("victim", Zone::Discard, p2);
    scenario.expect_behavior_event(
        EventExpectation::new()
            .kind(EventKind::PlayedCard)
            .affected(&["chill"])
            .cause(EventCause::Ability),
    );
}

#[test]
fn gramma_tala_returns_to_her_inkwell_exerted_when_banished() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("gramma", p1, "gramma-tala-storyteller")
        .card_in_play("dragon", p1, "mickey-mouse-true-friend")
        .card_in_hand("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&["gramma"]),
            ChoiceScript::bag_from_source("gramma"),
            ChoiceScript::accept(),
        ])
        .play_card("fire");

    let card = scenario.card("gramma");
    let state = scenario.machine().state();
    let location =
        state.instances.get(&card).and_then(|instance| instance.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
    assert!(state.resources.exerted_ink.contains(&card), "the returned ink entered exerted");
}

#[test]
fn all_set_one_bodyguard_characters_may_enter_play_exerted() {
    let registry = load_registry();
    let bodyguards: Vec<_> = registry
        .definitions()
        .filter(|definition| {
            definition.keywords.iter().any(|keyword| keyword.kind() == KeywordKind::Bodyguard)
        })
        .collect();
    assert_eq!(bodyguards.len(), 6, "Set 1's complete Bodyguard roster");

    for definition in bodyguards {
        let p1 = PlayerId::new(1);
        let mut machine = machine_with_catalog(&registry);
        let card = deal_to_hand(&mut machine, p1, &definition.id);
        inkwell(&mut machine, p1, &definition.id, usize::from(definition.cost));

        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: true,
            })
            .expect("play a catalog Bodyguard exerted");

        let object = machine.state().object_for_instance(card).expect("played object");
        assert!(
            !machine.state().objects.get(&object).expect("object").ready,
            "{} entered play ready despite its exerted entry",
            definition.id
        );
    }
}

/// Lantern's Birthday Lights reduces the cost of the next character played this turn.
///
/// Exerting this Item costs nothing beyond its own exert (the item is already in play).
/// The ability creates a payment reduction of 1 ink for the next character played.
#[test]
fn lantern_birthday_lights_reduces_next_character_cost() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();

    // Place lantern in play and a 2-cost character in hand; the reduction
    // must bring it to 1, payable from a 1-card inkwell.
    scenario
        .card_in_play("lantern", p1, "lantern")
        .card_in_hand("next_char", p1, "aladdin-cornered-swordsman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        // Activate Birthday Lights (cost: ExertSource — exert the lantern).
        .activate_ability("lantern", "birthday_lights")
        // Play the character (cost 2) — the reduction should make it cost 1.
        .play_card("next_char");

    // Verify the character entered play (drying on the turn it was played).
    scenario.expect_object_state("next_char", true, true, 0);

    // Verify the play's payment was recorded for the character play.
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::PaymentApplied).paid_for(PaymentPurpose::PlayCard),
    );

    // Verify the lantern was exerted as the ability's activation cost.
    scenario.expect_object_state("lantern", false, false, 0);
}

#[test]
fn musketeer_tabard_draws_when_a_bodyguard_is_banished() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("tabard", p1, "musketeer-tabard")
        .card_in_play("guard", p1, "donald-duck-musketeer")
        .arrange_object("guard", ObjectArrangement::new().exerted().dry().damage(4))
        .card_in_play("attacker", p2, "maui-demigod")
        .active_player(p2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("tabard"), ChoiceScript::accept()])
        .challenge("attacker", "guard");

    // The banished Bodyguard triggered the tabard's optional draw, and the
    // banisher's card stays banished (CR 7.4.3, CR 7.1.6).
    scenario.pump().expect("the banish trigger resolves");
    scenario.expect_zone_count(Zone::Hand, p1, 1);
}

#[test]
fn magic_broom_shuffles_a_discard_card_into_its_owners_deck() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("stray", p2, "aladdin-cornered-swordsman")
        .card_in_hand("broom", p1, "magic-broom-bucket-brigade")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("broom"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["stray"]),
        ])
        .play_card("broom");

    scenario.expect_in_zone("stray", Zone::Deck, p2);
    scenario.expect_behavior_event(EventExpectation::new().kind(EventKind::DeckShuffled));
}

#[test]
fn belle_strange_but_special_permits_one_extra_ink_action() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("belle", p1, "belle-strange-but-special")
        .card_in_hand("first", p1, "sudden-chill")
        .card_in_hand("second", p1, "aladdin-cornered-swordsman")
        .card_in_hand("third", p1, "mickey-mouse-true-friend")
        .begin_behavior();

    let first = scenario.card("first");
    let second = scenario.card("second");
    let third = scenario.card("third");
    scenario.machine_mut().submit(TurnCommand::Ink { card: first }).expect("ink");
    scenario
        .machine_mut()
        .submit(TurnCommand::Ink { card: second })
        .expect("the additional allowance permits a second ink action (CR 4.2.3.1)");
    let rejection = scenario.expect_command_rejected(TurnCommand::Ink { card: third });
    assert_eq!(rejection.kind, lorcana_core::turn::RejectionKind::AlreadyInkedThisTurn);
}

#[test]
fn captain_hook_blocks_cheap_challengers_only_against_himself() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hook", p1, "captain-hook-thinking-a-happy-thought")
        .arrange_object("hook", ObjectArrangement::new().exerted().dry())
        .card_in_play("goons", p1, "goons-maleficents-underlings")
        .arrange_object("goons", ObjectArrangement::new().exerted().dry())
        .card_in_play("cheap", p2, "abu-mischievous-monkey")
        .arrange_object("cheap", ObjectArrangement::new().ready().dry())
        .card_in_play("expensive", p2, "maui-demigod")
        .arrange_object("expensive", ObjectArrangement::new().ready().dry())
        .active_player(p2)
        .begin_behavior();

    let hook = scenario.object("hook");
    let goons = scenario.object("goons");
    let cheap = scenario.object("cheap");
    let expensive = scenario.object("expensive");

    let rejection = scenario
        .expect_command_rejected(TurnCommand::Challenge { challenger: cheap, defender: hook });
    assert!(matches!(rejection.kind, lorcana_core::turn::RejectionKind::IllegalTarget { .. }));
    // The limiter is relational: the same cheap challenger may hit another
    // object, and an expensive challenger may hit Hook (CR 4.6.4.3).
    scenario
        .machine_mut()
        .submit(TurnCommand::Challenge { challenger: cheap, defender: goons })
        .expect("the unprotected defender is challengeable");
    scenario
        .machine_mut()
        .submit(TurnCommand::Challenge { challenger: expensive, defender: hook })
        .expect("the expensive challenger is not blocked");
}

// ----------------------------------------------------------------------
// Task 4.2: documented Set 1 golden-card scenarios
// ----------------------------------------------------------------------

#[test]
fn steal_from_the_rich_floats_for_every_quest_this_turn() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quester", p1, "mickey-mouse-true-friend")
        .card_in_hand("steal", p1, "steal-from-the-rich")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .lore(p2, 3)
        .begin_behavior()
        .play_card("steal")
        .script([ChoiceScript::FirstBag])
        .quest("quester");

    // The floating trigger fires for every quest this turn (CR 6.2.7.1).
    scenario.expect_lore(p2, 2);

    // A second quest the same turn fires the floating trigger again.
    let quester = scenario.object("quester");
    scenario.machine_mut().state_mut().ready_object(quester).expect("ready for a second quest");
    scenario.script([ChoiceScript::FirstBag]);
    scenario.quest("quester");
    scenario.expect_lore(p2, 1);
}

#[test]
fn be_prepared_banishes_every_character_in_play() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("mine", p1, "abu-mischievous-monkey")
        .card_in_play("theirs", p2, "mickey-mouse-true-friend")
        .card_in_hand("prepared", p1, "be-prepared")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .play_card("prepared");

    assert!(scenario.machine().state().object_for_instance(scenario.card("mine")).is_none());
    assert!(scenario.machine().state().object_for_instance(scenario.card("theirs")).is_none());
}

#[test]
fn a_whole_new_world_swaps_every_hand() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("mine", p1, "sudden-chill")
        .card_in_hand("theirs", p2, "aladdin-cornered-swordsman")
        .card_in_hand("world", p1, "a-whole-new-world")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("world");

    scenario
        .expect_in_zone("mine", Zone::Discard, p1)
        .expect_in_zone("theirs", Zone::Discard, p2)
        .expect_zone_count(Zone::Hand, p1, 7)
        .expect_zone_count(Zone::Hand, p2, 7);
}

#[test]
fn cheshire_cat_takes_its_challenger_down_with_it() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("challenger", p1, "maui-demigod")
        .card_in_play("cheshire", p2, "cheshire-cat-not-all-there")
        .arrange_object("cheshire", ObjectArrangement::new().exerted().dry())
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("cheshire")])
        .challenge("challenger", "cheshire");

    // The victim's trigger banishes the challenger through the bag.
    scenario.pump().expect("the challenge-banish trigger resolves");
    assert!(scenario.machine().state().object_for_instance(scenario.card("challenger")).is_none());
    assert!(scenario.machine().state().object_for_instance(scenario.card("cheshire")).is_none());
}

#[test]
fn moana_readies_other_princesses_but_blocks_their_questing() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("moana", p1, "moana-of-motunui")
        .card_in_play("princess", p1, "ariel-on-human-legs")
        .arrange_object("princess", ObjectArrangement::new().exerted().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::accept()])
        .quest("moana");

    // The Princess readied, but cannot quest for the rest of this turn
    // (the Moana of Motunui + Ariel – Spectacular Singer official line).
    scenario.expect_object_state("princess", true, false, 0);
    let quest = TurnCommand::Quest { object: scenario.object("princess") };
    let rejection = scenario.expect_command_rejected(quest);
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));
}

#[test]
fn stitch_carefree_surfer_needs_two_other_characters_to_draw() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("stitch", p1, "stitch-carefree-surfer")
        .card_in_play("ally", p1, "abu-mischievous-monkey")
        .card_in_play("other", p1, "mickey-mouse-true-friend")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("stitch"), ChoiceScript::accept()])
        .play_card("stitch")
        .expect_zone_count(Zone::Hand, p1, 2);
}

#[test]
fn stitch_carefree_surfer_does_not_trigger_with_fewer_than_two_others() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("stitch", p1, "stitch-carefree-surfer")
        .card_in_play("ally", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior()
        .play_card("stitch");

    // The guard blocks queueing entirely: no bag choice, no draw
    // (CR 6.2.2 trigger guards).
    assert!(scenario.machine().pending_choice().is_none());
    scenario.expect_zone_count(Zone::Hand, p1, 0);
}

// ----------------------------------------------------------------------
// Task 6.2: the last untested cards
// ----------------------------------------------------------------------

#[test]
fn poisoned_apple_exerts_or_banishes_by_princess() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("princess", p2, "ariel-on-human-legs")
        .arrange_object("princess", ObjectArrangement::new().ready().dry())
        .card_in_play("bystander", p2, "abu-mischievous-monkey")
        .arrange_object("bystander", ObjectArrangement::new().ready().dry())
        .card_in_play("apple", p1, "poisoned-apple")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["princess"])])
        .activate_ability("apple", "take_a_bite");

    // A chosen Princess is banished instead of exerted, and the item's
    // banish cost removed it from play (CR 8.14.3).
    scenario.expect_in_zone("princess", Zone::Discard, p2);
    assert!(scenario.machine().state().object_for_instance(scenario.card("apple")).is_none());

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("bystander", p2, "abu-mischievous-monkey")
        .arrange_object("bystander", ObjectArrangement::new().ready().dry())
        .card_in_play("princess", p2, "ariel-on-human-legs")
        .arrange_object("princess", ObjectArrangement::new().ready().dry())
        .card_in_play("apple", p1, "poisoned-apple")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["bystander"])])
        .activate_ability("apple", "take_a_bite");

    // A non-Princess choice is only exerted (CR 8.14.3).
    scenario.expect_object_state("bystander", false, false, 0);
    assert!(scenario.machine().state().object_for_instance(scenario.card("bystander")).is_some());
}

#[test]
fn rapunzel_gifted_with_healing_draws_for_removed_damage() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("wounded", p1, "maui-demigod")
        .arrange_object("wounded", ObjectArrangement::new().ready().dry().damage(3))
        .card_in_hand("rapunzel", p1, "rapunzel-gifted-with-healing")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("rapunzel"), ChoiceScript::cards(&["wounded"])])
        .play_card("rapunzel");

    // Up to 3 damage is removed (deterministically all of it) and one card
    // is drawn per damage removed (CR 6.1.5.2).
    scenario
        .expect_object_state("wounded", true, false, 0)
        .expect_zone_count(Zone::Hand, p1, 3)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::CardDrawn));
}

#[test]
fn jasmine_caretaker_triggers_once_for_play_and_once_for_quest() {
    // CARETAKER is one ability with two trigger occurrences: "when you play
    // this character and whenever she quests" both remove damage (CR 6.2).
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ally", p1, "maui-demigod")
        .arrange_object("ally", ObjectArrangement::new().damage(2))
        .card_in_hand("jasmine", p1, "jasmine-queen-of-agrabah")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::accept()])
        .play_card("jasmine")
        .expect_object_state("ally", true, false, 0);

    // Fresh damage after the play trigger; the quest occurrence fires the
    // same named ability a second time.
    scenario
        .arrange_object("jasmine", ObjectArrangement::new().ready().dry())
        .arrange_object("ally", ObjectArrangement::new().damage(2))
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::accept()])
        .quest("jasmine")
        .expect_object_state("ally", true, false, 0);
}

#[test]
fn tamatoa_so_shiny_counts_items_and_returns_them() {
    let p1 = PlayerId::new(1);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("item", p1, "dinglehopper")
        .card_in_discard("lost", p1, "ursulas-shell-necklace")
        .card_in_hand("tamatoa", p1, "tamatoa-so-shiny")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 8)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("tamatoa"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["lost"]),
        ])
        .play_card("tamatoa");

    // The play trigger returned the item from the discard, and the static
    // counts the items in play for lore (CR 6.2, CR 6.4.2.3).
    scenario.expect_in_zone("lost", Zone::Hand, p1).expect_characteristic(
        "tamatoa",
        Characteristic::Lore,
        2,
    );
}

// ----------------------------------------------------------------------
// Vanilla character tests (batch processing)
// ----------------------------------------------------------------------

#[test]
fn archimedes_highly_educated_owl_plays_and_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("archimedes", p1, "archimedes-highly-educated-owl")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 1)
        .begin_behavior()
        .play_card("archimedes");

    // Character is drying after play, cannot quest this turn.
    let archimedes = scenario.object("archimedes");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: archimedes });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario.end_turn(p1).end_turn(p2);

    scenario.expect_in_play("archimedes", p1);
    scenario.quest("archimedes").expect_lore(p1, 1);
}

#[test]
fn aurora_regal_princess_plays_and_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("aurora", p1, "aurora-regal-princess")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .play_card("aurora");

    // Character is drying after play, cannot quest this turn.
    let aurora = scenario.object("aurora");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: aurora });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario.end_turn(p1).end_turn(p2);

    scenario.expect_in_play("aurora", p1);
    scenario.quest("aurora").expect_lore(p1, 2);
}

#[test]
fn captain_colonels_lieutenant_plays_and_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("captain", p1, "captain-colonels-lieutenant")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("captain");

    // Character is drying after play, cannot quest this turn.
    let captain = scenario.object("captain");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: captain });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario.end_turn(p1).end_turn(p2);

    scenario.expect_in_play("captain", p1);
    scenario.quest("captain").expect_lore(p1, 1);
}

#[test]
fn cerberus_three_headed_dog_plays_and_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("cerberus", p1, "cerberus-three-headed-dog")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("cerberus");

    // Character is drying after play, cannot quest this turn.
    let cerberus = scenario.object("cerberus");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: cerberus });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario.end_turn(p1).end_turn(p2);

    scenario.expect_in_play("cerberus", p1);
    scenario.quest("cerberus").expect_lore(p1, 1);
}

#[test]
fn donald_duck_boisterous_fowl_plays_and_quests() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("donald", p1, "donald-duck-boisterous-fowl")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .play_card("donald");

    // Character is drying after play, cannot quest this turn.
    let donald = scenario.object("donald");
    let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object: donald });
    assert!(matches!(
        rejection.kind,
        lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
    ));

    scenario.end_turn(p1).end_turn(p2);

    scenario.expect_in_play("donald", p1);
    scenario.quest("donald").expect_lore(p1, 1);
}

#[test]
fn break_banishes_the_chosen_item() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "dinglehopper")
        .card_in_hand("break", p1, "break")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("break");

    // Banish: the victim leaves play.
    scenario.expect_behavior_event(
        EventExpectation::new().kind(EventKind::Banished).affected(&["victim"]),
    );
    assert!(scenario.machine().state().object_for_instance(scenario.card("victim")).is_none());
}

#[test]
fn smash_deals_three_damage_to_chosen_character() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("victim", p2, "maui-demigod")
        .arrange_object("victim", ObjectArrangement::new().ready().dry())
        .card_in_hand("smash", p1, "smash")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::cards(&["victim"])])
        .play_card("smash");

    // The chosen character took the 3 damage from the ability.
    scenario
        .expect_behavior_event(
            EventExpectation::new()
                .cause(EventCause::Ability)
                .kind(EventKind::DamageDealt)
                .affected(&["victim"]),
        )
        .expect_object_state("victim", true, false, 3);
}

// ----------------------------------------------------------------------
// Coverage-deepening scenarios audited against the printed card text
// ----------------------------------------------------------------------

/// MUSICAL DEBUT (ariel-spectacular-singer): the UpTo(1) song take drives all
/// three shapes. Declining the take buries all four looked cards in the
/// chosen order with no reveal, a look without songs offers no take choice at
/// all, and taking the song reveals it, moves it to the hand, and orders only
/// the rest (CR 6.5, CR 6.1.5.2).
#[test]
fn ariel_spectacular_singer_declined_empty_and_full_look_edges() {
    let p1 = PlayerId::new(1);

    // A song is available but the player takes none: no reveal, all four
    // looked cards go under the deck in the chosen order.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ariel", p1, "ariel-spectacular-singer")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("break", p1, "break")
        .card_in_deck("song", p1, "sudden-chill")
        .card_in_deck("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("ariel"),
            ChoiceScript::cards(&[]),
            ChoiceScript::ordering(&["cannons", "break", "song", "fire"]),
        ])
        .play_card("ariel");

    scenario.expect_zone_count(Zone::Hand, p1, 0).expect_not_in_zone("song", Zone::Hand, p1);
    assert!(
        !scenario
            .behavior_events()
            .iter()
            .any(|event| event.kind == EventKind::CardRevealed && !event.affected_cards.is_empty()),
        "declining the take reveals nothing"
    );
    let deck = scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck");
    assert_eq!(
        &deck[..4],
        &[
            scenario.card("cannons"),
            scenario.card("break"),
            scenario.card("song"),
            scenario.card("fire"),
        ],
        "all four looked cards went to the bottom in the chosen order"
    );

    // No song among the looked four: no take choice is offered at all.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ariel", p1, "ariel-spectacular-singer")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("break", p1, "break")
        .card_in_deck("smash", p1, "smash")
        .card_in_deck("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("ariel"),
            ChoiceScript::ordering(&["cannons", "break", "smash", "fire"]),
        ])
        .play_card("ariel");

    scenario.expect_zone_count(Zone::Hand, p1, 0);
    let deck = scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck");
    assert_eq!(
        &deck[..4],
        &[
            scenario.card("cannons"),
            scenario.card("break"),
            scenario.card("smash"),
            scenario.card("fire"),
        ],
        "the songless look buried all four without offering a take choice"
    );

    // Taking the song: it is revealed, moves to the hand, and only the rest
    // is ordered under the deck.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ariel", p1, "ariel-spectacular-singer")
        .card_in_deck("cannons", p1, "fire-the-cannons")
        .card_in_deck("break", p1, "break")
        .card_in_deck("song", p1, "sudden-chill")
        .card_in_deck("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("ariel"),
            ChoiceScript::cards(&["song"]),
            ChoiceScript::ordering(&["cannons", "break", "fire"]),
        ])
        .play_card("ariel");

    scenario
        .expect_in_zone("song", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1)
        .expect_behavior_event(
            EventExpectation::new().kind(EventKind::CardRevealed).affected(&["song"]),
        );
    let deck = scenario.machine().state().zones.cards_in_zone(Zone::Deck, p1).expect("deck");
    assert_eq!(
        &deck[..3],
        &[scenario.card("cannons"), scenario.card("break"), scenario.card("fire")],
        "only the rest went to the bottom in the chosen order"
    );
}

/// GLEAM AND GLOW (rapunzel-gifted-with-healing): the draw follows the damage
/// actually removed — 2 damage draws 2 (fewer than the printed 3), a
/// zero-damage target removes nothing and draws nothing, and every own
/// character including Rapunzel herself is offered (CR 6.1.5.2).
#[test]
fn rapunzel_gifted_with_healing_clamps_the_draw_to_damage_actually_removed() {
    let p1 = PlayerId::new(1);

    // Partial removal: 2 of the printed up-to-3 damage removed, 2 drawn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("wounded", p1, "maui-demigod")
        .arrange_object("wounded", ObjectArrangement::new().ready().dry().damage(2))
        .card_in_hand("rapunzel", p1, "rapunzel-gifted-with-healing")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("rapunzel"), ChoiceScript::cards(&["wounded"])])
        .play_card("rapunzel")
        .expect_object_state("wounded", true, false, 0)
        .expect_zone_count(Zone::Hand, p1, 2);

    // A zero-damage target: nothing is removed and no card is drawn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("healthy", p1, "maui-demigod")
        .card_in_hand("rapunzel", p1, "rapunzel-gifted-with-healing")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("rapunzel"), ChoiceScript::cards(&["healthy"])])
        .play_card("rapunzel")
        .expect_object_state("healthy", true, false, 0)
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "zero damage removed draws nothing"
    );

    // "One of your characters" offers every own character, Rapunzel
    // herself included, and the chosen one is healed fully.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("wounded", p1, "maui-demigod")
        .arrange_object("wounded", ObjectArrangement::new().damage(2))
        .card_in_play("ally", p1, "abu-mischievous-monkey")
        .arrange_object("ally", ObjectArrangement::new().damage(1))
        .card_in_hand("rapunzel", p1, "rapunzel-gifted-with-healing")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 4);
    let rapunzel = scenario.card("rapunzel");
    scenario
        .machine_mut()
        .submit(TurnCommand::PlayCard {
            card: rapunzel,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play rapunzel");
    let entry = pending_bag_entry(scenario.machine());
    scenario.machine_mut().submit_bag_ability(entry).expect("resolve the trigger");

    let ChoiceRequest::Cards { candidates, .. } =
        scenario.machine().pending_choice().expect("pending").request
    else {
        panic!("expected the heal choice");
    };
    let wounded = scenario.card("wounded");
    assert!(
        candidates.contains(&rapunzel),
        "Rapunzel herself is one of your characters: {candidates:?}"
    );
    assert!(candidates.contains(&wounded), "the wounded ally is offered");
    assert!(candidates.contains(&scenario.card("ally")), "the other damaged character is offered");

    scenario.machine_mut().submit_cards(&[wounded]).expect("choose the wounded character");
    scenario.pump().expect("rapunzel resolves");
    scenario
        .expect_object_state("wounded", true, false, 0)
        .expect_object_state("ally", true, false, 1)
        .expect_zone_count(Zone::Hand, p1, 2);
}

/// WE CAN FIX IT (moana-of-motunui): declining readies nothing and leaves no
/// lingering quest ban, one acceptance readies every other Princess at once
/// (and bans all of them from questing this turn), and with no other Princess
/// the accepted trigger resolves quietly (CR 6.2).
#[test]
fn moana_of_motunui_declines_readies_every_princess_and_stays_quiet_without_any() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Declined: the exerted Princess stays exerted — and once she readies
    // naturally she quests freely, so no CanQuest ban lingers.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("moana", p1, "moana-of-motunui")
        .card_in_play("princess", p1, "ariel-on-human-legs")
        .arrange_object("princess", ObjectArrangement::new().exerted().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::decline()])
        .quest("moana")
        .expect_object_state("princess", false, false, 0);
    scenario.end_turn(p1).end_turn(p2);
    // The quest resolving at all proves no CanQuest ban lingers; the lore
    // total is Moana's 3 plus Ariel – On Human Legs' 2.
    scenario.quest("princess").expect_lore(p1, 5);

    // Several exerted Princesses: one acceptance readies them all, and none
    // of them may quest for the rest of the turn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("moana", p1, "moana-of-motunui")
        .card_in_play("ariel", p1, "ariel-on-human-legs")
        .arrange_object("ariel", ObjectArrangement::new().exerted().dry())
        .card_in_play("aurora", p1, "aurora-regal-princess")
        .arrange_object("aurora", ObjectArrangement::new().exerted().dry())
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::accept()])
        .quest("moana")
        .expect_object_state("ariel", true, false, 0)
        .expect_object_state("aurora", true, false, 0);
    for label in ["ariel", "aurora"] {
        let object = scenario.object(label);
        let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object });
        assert!(matches!(
            rejection.kind,
            lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
        ));
    }

    // No other Princess in play: the accepted trigger resolves with no
    // further choice (the pump succeeding on exactly these scripts proves it).
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("moana", p1, "moana-of-motunui")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::accept()])
        .quest("moana")
        .expect_in_play("moana", p1);
    assert!(scenario.machine().pending_choice().is_none());
}

/// WE CAN FIX IT on a mixed board (the committed First Chapter wording,
/// golden matrix case 12: the older printing's selection has no state
/// filter and the quest ban targets the selected set independently): the
/// selection is all other Princesses at once — there is no subset choice
/// (SN9 Fabled Q&A: "you can't choose only some of them"). One acceptance
/// readies the exerted Princess, leaves the already-ready Princess ready
/// (readying an already-ready object is no readying, CR 3.2.1.1), and bans
/// every selected Princess from questing — including the ready one. The
/// state assertions below only pass if no card-selection choice interrupted
/// the resolution, which is the all-or-nothing evidence.
#[test]
fn moana_of_motunui_ready_selection_is_all_or_nothing_across_a_mixed_board() {
    let p1 = PlayerId::new(1);

    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("moana", p1, "moana-of-motunui")
        .card_in_play("exerted-princess", p1, "ariel-on-human-legs")
        .arrange_object("exerted-princess", ObjectArrangement::new().exerted().dry())
        .card_in_play("ready-princess", p1, "aurora-regal-princess")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 3)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("moana"), ChoiceScript::accept()])
        .quest("moana");

    // The whole selected group is readied in one acceptance (CR 6.2.5
    // trigger resolution): the exerted Princess transitions to ready, the
    // ready Princess stays ready with no readied event (CR 3.2.1.1).
    scenario.expect_object_state("exerted-princess", true, false, 0).expect_object_state(
        "ready-princess",
        true,
        false,
        0,
    );

    // "They can't quest" applies to the entire selected set regardless of
    // prior readiness (golden matrix case 12, older-wording shape: the
    // modifier targets the selection independently of the ready outcome).
    for label in ["exerted-princess", "ready-princess"] {
        let object = scenario.object(label);
        let rejection = scenario.expect_command_rejected(TurnCommand::Quest { object });
        assert!(matches!(
            rejection.kind,
            lorcana_core::turn::RejectionKind::CharacterNotAvailable { .. }
        ));
    }
}

/// IT'S TOO EASY! (ursula-power-hungry): declining keeps the lost lore lost
/// and draws nothing; an opponent already at 0 lore loses nothing (no
/// `LoreLost` event), the optional draw is still offered, and accepting it
/// draws zero cards (CR 1.11.1, CR 6.1.5.2).
#[test]
fn ursula_power_hungry_declines_and_clamps_lore_loss_at_zero() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Declined: the lore loss stands and no card is drawn.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ursula", p1, "ursula-power-hungry")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .lore(p2, 1)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("ursula"), ChoiceScript::decline()])
        .play_card("ursula")
        .expect_lore(p2, 0)
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "the declined draw draws nothing"
    );

    // The opponent is already at 0 lore: the loss clamps at 0, the optional
    // draw is still offered (the accepted script is consumed), and it draws 0.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("ursula", p1, "ursula-power-hungry")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("ursula"), ChoiceScript::accept()])
        .play_card("ursula")
        .expect_lore(p2, 0)
        .expect_zone_count(Zone::Hand, p1, 0);
    assert_eq!(
        scenario.behavior_events().iter().filter(|event| event.kind == EventKind::LoreLost).count(),
        0,
        "a 0-lore opponent loses nothing"
    );
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        0,
        "a summed draw of 0 draws nothing"
    );
}

/// CARETAKER (jasmine-queen-of-agrabah): declining either occurrence — play
/// and quest — leaves the damage standing, and accepting removes at most 2
/// per character: a 3-damage character keeps 1 and an undamaged character is
/// untouched (CR 6.2).
#[test]
fn jasmine_queen_of_agrabah_declines_both_occurrences_and_clamps_at_two() {
    let p1 = PlayerId::new(1);

    // Declined on play and on quest: the 2 damage stands through both.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("ally", p1, "maui-demigod")
        .arrange_object("ally", ObjectArrangement::new().damage(2))
        .card_in_hand("jasmine", p1, "jasmine-queen-of-agrabah")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::decline()])
        .play_card("jasmine")
        .expect_object_state("ally", true, false, 2);
    scenario
        .arrange_object("jasmine", ObjectArrangement::new().ready().dry())
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::decline()])
        .quest("jasmine")
        .expect_object_state("ally", true, false, 2)
        .expect_lore(p1, 2);

    // Accepted: at most 2 per character — 3 damage leaves 1 — and the
    // undamaged bystander is untouched.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("hurt", p1, "maui-demigod")
        .arrange_object("hurt", ObjectArrangement::new().damage(3))
        .card_in_play("bystander", p1, "abu-mischievous-monkey")
        .card_in_hand("jasmine", p1, "jasmine-queen-of-agrabah")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("jasmine"), ChoiceScript::accept()])
        .play_card("jasmine")
        .expect_object_state("hurt", true, false, 1)
        .expect_object_state("bystander", true, false, 0);
}

/// PHENOMENAL COSMIC POWER! (genie-powers-unleashed): declining plays
/// nothing, and the free-play choice offers only actions with printed cost 5
/// or less — a cost-7 action and a character are not offered, and the
/// expensive action is refused at the choice seam (CR 6.7.8).
#[test]
fn genie_powers_unleashed_filters_the_free_play_by_kind_and_cost() {
    let p1 = PlayerId::new(1);

    // Declined: the action stays in hand.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("genie", p1, "genie-powers-unleashed")
        .arrange_object("genie", ObjectArrangement::new().ready().dry())
        .card_in_hand("friends", p1, "friends-on-the-other-side")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("genie"), ChoiceScript::decline()])
        .quest("genie")
        .expect_in_zone("friends", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 1);

    // The offered candidates: the cost-3 action only.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("genie", p1, "genie-powers-unleashed")
        .arrange_object("genie", ObjectArrangement::new().ready().dry())
        .card_in_hand("friends", p1, "friends-on-the-other-side")
        .card_in_hand("pricey", p1, "be-prepared")
        .card_in_hand("character", p1, "olaf-friendly-snowman")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2);
    let genie = scenario.object("genie");
    scenario.machine_mut().submit(TurnCommand::Quest { object: genie }).expect("quest is legal");
    let entry = pending_bag_entry(scenario.machine());
    scenario.machine_mut().submit_bag_ability(entry).expect("resolve the quest trigger");
    scenario.machine_mut().submit_optional(OptionalAnswer::Accepted).expect("accept the offer");

    let ChoiceRequest::Cards { candidates, .. } =
        scenario.machine().pending_choice().expect("pending").request
    else {
        panic!("expected the free-play choice");
    };
    assert!(
        candidates.contains(&scenario.card("friends")),
        "the cost-3 action is offered: {candidates:?}"
    );
    assert!(
        !candidates.contains(&scenario.card("pricey")),
        "the cost-7 action exceeds the printed 'cost 5 or less': {candidates:?}"
    );
    assert!(
        !candidates.contains(&scenario.card("character")),
        "only actions are offered: {candidates:?}"
    );
    let pricey = scenario.card("pricey");
    let friends = scenario.card("friends");
    assert!(
        scenario.machine_mut().submit_cards(&[pricey]).is_err(),
        "the too-expensive action is refused at the choice seam"
    );

    scenario.machine_mut().submit_cards(&[friends]).expect("play the cheap action for free");
    scenario.pump().expect("the free play resolves");
    scenario
        .expect_in_zone("friends", Zone::Discard, p1)
        .expect_in_zone("pricey", Zone::Hand, p1)
        .expect_in_zone("character", Zone::Hand, p1)
        .expect_zone_count(Zone::Hand, p1, 4);
}

/// SWEEP (magic-broom-bucket-brigade): declining moves nothing; the search
/// reaches the controller's own discard; and with every discard empty the
/// accepted trigger resolves with no choice and moves nothing (CR 6.1.5.2).
#[test]
fn magic_broom_bucket_brigade_declines_own_discard_and_empty_discard_edges() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Declined: both discards untouched.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("stray", p2, "aladdin-cornered-swordsman")
        .card_in_hand("broom", p1, "magic-broom-bucket-brigade")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("broom"), ChoiceScript::decline()])
        .play_card("broom")
        .expect_in_zone("stray", Zone::Discard, p2);

    // The controller's own discard is equally searchable.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_discard("stray", p1, "aladdin-cornered-swordsman")
        .card_in_hand("broom", p1, "magic-broom-bucket-brigade")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([
            ChoiceScript::bag_from_source("broom"),
            ChoiceScript::accept(),
            ChoiceScript::cards(&["stray"]),
        ])
        .play_card("broom")
        .expect_in_zone("stray", Zone::Deck, p1)
        .expect_behavior_event(EventExpectation::new().kind(EventKind::DeckShuffled));

    // Both discards empty: the accepted search has no candidate — no choice
    // is offered and nothing moves.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("broom", p1, "magic-broom-bucket-brigade")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("broom"), ChoiceScript::accept()])
        .play_card("broom")
        .expect_in_play("broom", p1)
        .expect_zone_count(Zone::Discard, p1, 0)
        .expect_zone_count(Zone::Discard, p2, 0);
    assert!(scenario.machine().pending_choice().is_none());
}

/// STEAL FROM THE RICH: the floating trigger is scoped to the controller's
/// own quests — an opponent's quest fires nothing while the trigger is live —
/// and an opponent already at 0 lore loses nothing (CR 6.2.7.1, CR 1.11.1).
#[test]
fn steal_from_the_rich_ignores_opponent_quests_and_clamps_at_zero_lore() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // The opponent's quest does not fire the trigger. The turn switch is a
    // synthetic arrangement (only the active player may quest) that isolates
    // the trigger's player scope while the ThisTurn trigger is still live.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quester", p1, "mickey-mouse-true-friend")
        .card_in_play("opposing", p2, "maui-demigod")
        .arrange_object("opposing", ObjectArrangement::new().ready().dry())
        .card_in_hand("steal", p1, "steal-from-the-rich")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("steal")
        .active_player(p2)
        .quest("opposing");

    assert!(scenario.machine().pending_choice().is_none(), "the opponent's quest fires nothing");
    scenario.expect_lore(p1, 0).expect_lore(p2, 3);
    assert_eq!(
        scenario.behavior_events().iter().filter(|event| event.kind == EventKind::LoreLost).count(),
        0,
        "no opponent lost lore to the opponent's own quest"
    );

    // The opponent is at 0 lore: the loss clamps at 0 and no LoreLost event
    // is recorded, while the questing character still gains its own lore.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("quester", p1, "mickey-mouse-true-friend")
        .card_in_hand("steal", p1, "steal-from-the-rich")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 7)
        .begin_behavior()
        .play_card("steal")
        .script([ChoiceScript::FirstBag])
        .quest("quester")
        .expect_lore(p2, 0)
        .expect_lore(p1, 2);
    assert_eq!(
        scenario.behavior_events().iter().filter(|event| event.kind == EventKind::LoreLost).count(),
        0,
        "a 0-lore opponent loses nothing"
    );
}

/// A WHOLE NEW WORLD: with both hands empty each player still draws the full
/// 7 (the discard phase discards nothing), the resolving song itself stays in
/// the discard instead of being re-discarded or drawn, and the inkwell is
/// untouched (CR 6.7, CR 1.11).
#[test]
fn a_whole_new_world_empty_hands_leave_the_song_and_inkwell_untouched() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_hand("world", p1, "a-whole-new-world")
        .labeled_ink("kept", p1, "abu-mischievous-monkey")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .play_card("world");

    scenario
        .expect_in_zone("world", Zone::Discard, p1)
        .expect_zone_count(Zone::Hand, p1, 7)
        .expect_zone_count(Zone::Hand, p2, 7)
        .expect_in_zone("kept", Zone::Inkwell, p1);
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDiscarded)
            .count(),
        0,
        "the empty hands discarded nothing"
    );
    assert_eq!(
        scenario
            .behavior_events()
            .iter()
            .filter(|event| event.kind == EventKind::CardDrawn)
            .count(),
        14,
        "both players drew the full 7"
    );
}

/// I WILL BE WITH YOU (gramma-tala-storyteller): declining leaves the card in
/// the discard after an effect banish, and the trigger also fires when she is
/// banished as a challenge victim — accepted there, she returns to her
/// owner's inkwell exerted (CR 6.2, CR 7.1.6).
#[test]
fn gramma_tala_storyteller_declines_and_returns_after_a_challenge_banish() {
    let p1 = PlayerId::new(1);
    let p2 = PlayerId::new(2);

    // Declined after an effect banish: the card stays in the discard and
    // never enters the inkwell.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("gramma", p1, "gramma-tala-storyteller")
        .card_in_play("dragon", p1, "mickey-mouse-true-friend")
        .card_in_hand("fire", p1, "dragon-fire")
        .cards_in_inkwell(p1, "abu-mischievous-monkey", 5)
        .begin_behavior()
        .script([
            ChoiceScript::cards(&["gramma"]),
            ChoiceScript::bag_from_source("gramma"),
            ChoiceScript::decline(),
        ])
        .play_card("fire")
        .expect_in_zone("gramma", Zone::Discard, p1);
    assert!(
        !scenario.machine().state().resources.exerted_ink.contains(&scenario.card("gramma")),
        "the declined card never entered the inkwell"
    );

    // Challenge banish: the same trigger fires for the challenge victim.
    let mut scenario = BehaviorScenario::new();
    scenario
        .card_in_play("gramma", p1, "gramma-tala-storyteller")
        .arrange_object("gramma", ObjectArrangement::new().exerted().dry())
        .card_in_play("attacker", p2, "maui-demigod")
        .arrange_object("attacker", ObjectArrangement::new().ready().dry())
        .active_player(p2)
        .begin_behavior()
        .script([ChoiceScript::bag_from_source("gramma"), ChoiceScript::accept()])
        .challenge("attacker", "gramma")
        .pump()
        .expect("the banish trigger resolves");

    let card = scenario.card("gramma");
    let state = scenario.machine().state();
    let location =
        state.instances.get(&card).and_then(|instance| instance.location).expect("moved");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
    assert!(state.resources.exerted_ink.contains(&card), "the returned ink entered exerted");
}
