//! Challenge-banishment trigger predicates (CR 1.8.1.4).

use crate::support::{
    arrange_in_play, banish_action, challenge_banish_watcher, character, damage_action,
    deal_to_hand, inkwell, machine, pending_bag_entry, player_ids,
};
use lorcana_core::expression::ability::{AbilityExpr, AbilityId, TriggeredAbility};
use lorcana_core::expression::effects::{EffectExpr, ObjectRef, ObjectTarget};
use lorcana_core::expression::values::{
    ChallengeParticipation, EventKind, TriggerExpr, UsagePolicy,
};
use lorcana_core::state::events::ChallengeRole;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// Challenge-banishment trigger predicates (CR 1.8.1.4)
// ----------------------------------------------------------------------

#[test]
fn banishing_another_character_in_a_challenge_triggers_the_banisher() {
    let (p1, p2) = player_ids();
    let watcher = challenge_banish_watcher(
        "watcher-slayer",
        "Slayer",
        [4, 5, 1],
        &[(ChallengeParticipation::Banisher, 1)],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    let (_, slayer) = arrange_in_play(&mut machine, p1, &watcher);
    let (_, victim) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(victim).expect("exert defender");

    machine
        .submit(TurnCommand::Challenge { challenger: slayer, defender: victim })
        .expect("challenge");

    // The weakling (willpower 2) takes 4 damage and is banished; its 2
    // damage back does not kill the watcher (willpower 5).
    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    assert!(machine.state().objects.contains_key(&slayer), "the banisher survived");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the trigger waits in the bag");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the banisher trigger resolved");

    // The banishment is provenance-distinct from an effect banishment and
    // exposes both participants (CR 1.8.1.4).
    let event = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::CharacterBanishedInChallenge)
        .expect("challenge banish event");
    assert_eq!(event.source, Some(victim), "the victim is the event's subject");
    assert_eq!(event.controller, p2, "the victim's controller is recorded");
    let provenance = event.challenge.expect("challenge provenance");
    assert_eq!(provenance.banisher, slayer, "the banisher is exposed");
    assert_eq!(provenance.victim_role, ChallengeRole::Defender, "the victim was challenged");
}

#[test]
fn a_challenge_banish_trigger_can_reference_the_banishing_character() {
    let (p1, p2) = player_ids();
    let retaliator = character(
        "watcher-retaliator",
        "Retaliator",
        "Retaliator",
        2,
        [0, 1, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("banish_the_banisher").expect("ability id")),
            trigger: TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::DefenderVictim,
                filter: None,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(retaliator.clone());
    let (_, attacker) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, victim) = arrange_in_play(&mut machine, p2, &retaliator);
    machine.state_mut().exert_object(victim).expect("exert defender");

    machine
        .submit(TurnCommand::Challenge { challenger: attacker, defender: victim })
        .expect("challenge");
    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    assert!(machine.state().objects.contains_key(&attacker), "the banisher survives combat");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve retaliation");

    assert!(
        !machine.state().objects.contains_key(&attacker),
        "the trigger banishes the character whose challenge damage banished the victim"
    );
}

#[test]
fn a_challenged_and_banished_character_triggers_despite_leaving_play() {
    let (p1, p2) = player_ids();
    // One victim carrying both the role-specific and the role-agnostic
    // victim trigger: the lore total proves both fired.
    let victim_watcher = challenge_banish_watcher(
        "watcher-doomed",
        "Doomed",
        [1, 2, 1],
        &[(ChallengeParticipation::DefenderVictim, 1), (ChallengeParticipation::Victim, 2)],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_watcher.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_watcher);
    machine.state_mut().exert_object(victim).expect("exert victim");
    let (_, attacker) = arrange_in_play(&mut machine, p1, &f.bully);

    machine
        .submit(TurnCommand::Challenge { challenger: attacker, defender: victim })
        .expect("challenge");

    // The victim left play, yet its banishment trigger still queued: the
    // scan reads the victim card's abilities through event provenance.
    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve first trigger");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve second trigger");
    assert_eq!(
        machine.state().lore_of(p2).expect("lore"),
        3,
        "both victim triggers resolved for the victim's controller"
    );
    assert!(machine.state().zones.bag_is_empty(p2).expect("bag"));
}

#[test]
fn a_challenger_banished_by_the_defender_triggers_as_challenger_victim() {
    let (p1, p2) = player_ids();
    let victim_watcher = challenge_banish_watcher(
        "watcher-reckless",
        "Reckless",
        [1, 2, 1],
        &[(ChallengeParticipation::ChallengerVictim, 1)],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_watcher.clone());
    let (_, victim) = arrange_in_play(&mut machine, p1, &victim_watcher);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger: victim, defender }).expect("challenge");

    // The bully (strength 3) kills the challenger (willpower 2); the
    // challenger's 1 damage does not kill the bully (willpower 4).
    assert!(!machine.state().objects.contains_key(&victim), "the challenger was banished");
    assert!(machine.state().objects.contains_key(&defender), "the defender survived");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the challenger victim trigger resolved"
    );
    let event = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::CharacterBanishedInChallenge)
        .expect("challenge banish event");
    assert_eq!(
        event.challenge.expect("provenance").victim_role,
        ChallengeRole::Challenger,
        "the victim was the challenging character"
    );
}

#[test]
fn effect_banishment_never_matches_challenge_banish_triggers() {
    let (p1, _p2) = player_ids();
    // The most permissive victim participation: if even this never matches
    // an effect banishment, no victim participation does.
    let victim_watcher = challenge_banish_watcher(
        "watcher-doomed",
        "Doomed",
        [1, 2, 1],
        &[(ChallengeParticipation::Victim, 1)],
    );
    let smite = banish_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_watcher.clone());
    machine.state_mut().add_definition(smite.clone());
    let (victim_card, victim) = arrange_in_play(&mut machine, p1, &victim_watcher);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let smite_card = deal_to_hand(&mut machine, p1, &smite.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: smite_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play smite");
    machine.submit_cards(&[victim_card]).expect("choose the victim");

    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    let banish = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::Banished)
        .expect("a plain banish event");
    assert!(banish.challenge.is_none(), "an effect banishment carries no challenge provenance");
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .all(|event| event.kind != EventKind::CharacterBanishedInChallenge),
        "no challenge banishment was recorded"
    );
    assert!(machine.pending_choice().is_none(), "no trigger queued for the effect banishment");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0);
}

#[test]
fn a_banisher_banished_in_the_same_damage_still_triggers() {
    let (p1, p2) = player_ids();
    // Strength 3 banishes the weakling (willpower 1 or 2 is enough); the
    // weakling's 2 damage back banishes this watcher (willpower 2) in the
    // same simultaneous damage step.
    let watcher = challenge_banish_watcher(
        "watcher-doomed-slayer",
        "Doomed Slayer",
        [3, 2, 1],
        &[(ChallengeParticipation::Banisher, 1)],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    let (_, slayer) = arrange_in_play(&mut machine, p1, &watcher);
    let (_, victim) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(victim).expect("exert defender");

    machine
        .submit(TurnCommand::Challenge { challenger: slayer, defender: victim })
        .expect("challenge");

    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    assert!(
        !machine.state().objects.contains_key(&slayer),
        "the banisher was banished in the same damage step"
    );
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the banisher trigger still resolved though the banisher left play"
    );
}

#[test]
fn a_challenger_victim_trigger_ignores_being_challenged() {
    let (p1, p2) = player_ids();
    let victim_watcher = challenge_banish_watcher(
        "watcher-reckless",
        "Reckless",
        [1, 2, 1],
        &[(ChallengeParticipation::ChallengerVictim, 1)],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_watcher.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_watcher);
    machine.state_mut().exert_object(victim).expect("exert victim");
    let (_, attacker) = arrange_in_play(&mut machine, p1, &f.bully);

    machine
        .submit(TurnCommand::Challenge { challenger: attacker, defender: victim })
        .expect("challenge");

    // The victim really was banished in the challenge, but as the
    // challenged character: the challenger-only participation must not match.
    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .any(|event| event.kind == EventKind::CharacterBanishedInChallenge),
        "a challenge banishment happened, so the negative result is not vacuous"
    );
    assert!(
        machine.pending_choice().is_none(),
        "the defender's challenger-victim trigger did not queue"
    );
    assert!(machine.state().zones.bag_is_empty(p2).expect("bag"));
    assert_eq!(machine.state().lore_of(p2).expect("lore"), 0);
}

#[test]
fn lethal_effect_damage_after_an_earlier_challenge_is_not_a_challenge_banish() {
    let (p1, p2) = player_ids();
    // Willpower 3: the challenge's 2 damage is survived; the later effect
    // damage is what pushes the victim to lethal.
    let victim_watcher = challenge_banish_watcher(
        "watcher-hardy",
        "Hardy",
        [1, 3, 1],
        &[(ChallengeParticipation::Victim, 1)],
    );
    let bolt = damage_action(1);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_watcher.clone());
    machine.state_mut().add_definition(bolt.clone());
    let (_, victim) = arrange_in_play(&mut machine, p2, &victim_watcher);
    machine.state_mut().exert_object(victim).expect("exert victim");
    let (_, attacker) = arrange_in_play(&mut machine, p1, &f.quester);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let bolt_card = deal_to_hand(&mut machine, p1, &bolt.id, 1).remove(0);

    machine
        .submit(TurnCommand::Challenge { challenger: attacker, defender: victim })
        .expect("challenge");
    assert_eq!(
        machine.state().objects.get(&victim).expect("object").damage,
        2,
        "the victim survived the challenge with damage"
    );
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .all(|event| event.kind != EventKind::CharacterBanishedInChallenge),
        "nobody was banished in the challenge"
    );

    // CR 1.8.1.4: only damage taken since the last game state check
    // attributes the banishment; the old challenge damage no longer counts.
    machine
        .submit(TurnCommand::PlayCard {
            card: bolt_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play bolt");
    let victim_card =
        machine.state().objects.get(&victim).and_then(lorcana_core::state::Object::top_instance);
    machine.submit_cards(&[victim_card.expect("victim top")]).expect("choose the victim");

    assert!(!machine.state().objects.contains_key(&victim), "the victim died to lethal damage");
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .all(|event| event.kind != EventKind::CharacterBanishedInChallenge),
        "the banishment is not attributed to the old challenge"
    );
    assert!(machine.pending_choice().is_none(), "no challenge-banish trigger queued");
    assert_eq!(machine.state().lore_of(p2).expect("lore"), 0);
}

#[test]
fn another_controlled_victim_triggers_the_watcher_but_not_for_itself() {
    let (p1, p2) = player_ids();
    let watcher = challenge_banish_watcher(
        "watcher-shepherd",
        "Shepherd",
        [1, 4, 1],
        &[(ChallengeParticipation::AnotherControlledVictim, 1)],
    );
    let ogre = character("ogre-big", "Ogre", "Big", 2, [4, 5, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(ogre.clone());
    let (_, shepherd) = arrange_in_play(&mut machine, p1, &watcher);
    let (_, weakling) = arrange_in_play(&mut machine, p1, &f.weakling);
    let (_, defender) = arrange_in_play(&mut machine, p2, &ogre);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // The weakling challenges the ogre and dies: another character of the
    // watcher's controller was banished in the challenge.
    machine.submit(TurnCommand::Challenge { challenger: weakling, defender }).expect("challenge");
    assert!(!machine.state().objects.contains_key(&weakling), "the weakling was banished");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        1,
        "the watcher triggered for the other victim"
    );
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));

    // The watcher itself challenges and dies: its own banishment is not
    // "one of your other characters".
    machine.state_mut().exert_object(defender).expect("exert defender again");
    machine.submit(TurnCommand::Challenge { challenger: shepherd, defender }).expect("challenge");
    assert!(!machine.state().objects.contains_key(&shepherd), "the watcher was banished");
    assert!(
        machine
            .state()
            .events
            .log
            .iter()
            .filter(|event| event.kind == EventKind::CharacterBanishedInChallenge)
            .count()
            == 2,
        "both banishments were challenge banishments, so the negative result is not vacuous"
    );
    assert!(machine.pending_choice().is_none(), "no trigger queued for the watcher itself");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "no further trigger resolved");
}
