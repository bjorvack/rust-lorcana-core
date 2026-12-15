//! General banishment triggers and post-zone card references.

use crate::support::{
    arrange_in_play, banish_action, character, deal_to_hand, gain_lore_trigger, inkwell, item,
    machine, pending_bag_entry, player_ids, return_triggering_card_trigger,
};
use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::cost::Placement;
use lorcana_core::expression::effects::{DestinationOwner, EffectExpr};
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{
    BanishedCardFilter, BanishedCardSource, ChallengeParticipation, Duration, EventKind, PlayerRef,
    ReferenceExpr, TriggerExpr, Zone,
};
use lorcana_core::schema::Classification;
use lorcana_core::turn::TurnCommand;

// ----------------------------------------------------------------------
// General banishment triggers and post-zone card references
// ----------------------------------------------------------------------

#[test]
fn a_general_self_banishment_trigger_returns_the_banished_card_after_an_effect_banish() {
    let (p1, _p2) = player_ids();
    let survivor = character(
        "gramma-shaped",
        "Gramma Shaped",
        "Test",
        1,
        [1, 1, 1],
        vec![return_triggering_card_trigger(
            "return_self",
            TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    source: BanishedCardSource::Source,
                    ..BanishedCardFilter::default()
                },
            },
        )],
    );
    let smite = banish_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(survivor.clone());
    machine.state_mut().add_definition(smite.clone());
    let (victim_card, victim) = arrange_in_play(&mut machine, p1, &survivor);
    let (decoy_card, _decoy) = arrange_in_play(&mut machine, p1, &f.weakling);
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let smite_cards = deal_to_hand(&mut machine, p1, &smite.id, 2);

    machine
        .submit(TurnCommand::PlayCard {
            card: smite_cards[0],
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play first smite");
    machine.submit_cards(&[decoy_card]).expect("choose another victim");
    assert!(machine.pending_choice().is_none(), "another character's banishment did not trigger");

    machine
        .submit(TurnCommand::PlayCard {
            card: smite_cards[1],
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play second smite");
    machine.submit_cards(&[victim_card]).expect("choose the victim");
    assert!(!machine.state().objects.contains_key(&victim), "the victim left play");

    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the return trigger");
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&victim_card),
        "the exact banished card returned to hand"
    );
    assert!(
        !machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&victim_card),
        "the card did not remain in the discard"
    );
}

#[test]
fn a_general_self_banishment_trigger_also_matches_a_challenge_banishment() {
    let (p1, p2) = player_ids();
    let victim_definition = character(
        "marshmallow-shaped",
        "Marshmallow Shaped",
        "Test",
        1,
        [1, 1, 1],
        vec![return_triggering_card_trigger(
            "return_self",
            TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    source: BanishedCardSource::Source,
                    ..BanishedCardFilter::default()
                },
            },
        )],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_definition.clone());
    let (_, victim) = arrange_in_play(&mut machine, p1, &victim_definition);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger: victim, defender }).expect("challenge");
    assert!(!machine.state().objects.contains_key(&victim), "the victim was banished");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve the return trigger");

    let victim_card = machine
        .state()
        .events
        .log
        .iter()
        .find(|event| event.kind == EventKind::CharacterBanishedInChallenge)
        .and_then(|event| event.affected_cards.first())
        .copied()
        .expect("victim card");
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&victim_card),
        "the challenge-banished card returned to hand"
    );
}

#[test]
fn general_banishment_filters_read_controller_and_the_victims_effective_keywords() {
    let (p1, p2) = player_ids();
    let tabard = item("tabard-shaped", "Tabard Shaped", 1);
    let mut tabard = tabard;
    tabard.abilities = vec![gain_lore_trigger(
        "bodyguard_banished",
        TriggerExpr::CharacterBanished {
            filter: BanishedCardFilter {
                owner: Some(PlayerRef::You),
                keyword: Some(KeywordKind::Bodyguard),
                ..BanishedCardFilter::default()
            },
        },
    )];
    let smite = banish_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(tabard.clone());
    machine.state_mut().add_definition(smite.clone());
    arrange_in_play(&mut machine, p1, &tabard);
    let (opposing_card, opposing) = arrange_in_play(&mut machine, p2, &f.rusher);
    let (own_card, own) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine
        .state_mut()
        .grant_keyword(opposing, Keyword::Bodyguard, None, Duration::ThisTurn, p2, None)
        .expect("grant opposing bodyguard");
    machine
        .state_mut()
        .grant_keyword(own, Keyword::Bodyguard, None, Duration::ThisTurn, p1, None)
        .expect("grant bodyguard");
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let smite_cards = deal_to_hand(&mut machine, p1, &smite.id, 2);

    // An opposing character is outside "one of your characters" even when
    // it otherwise satisfies the keyword filter.
    machine
        .submit(TurnCommand::PlayCard {
            card: smite_cards[0],
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play first smite");
    machine.submit_cards(&[opposing_card]).expect("choose the opposing victim");
    assert!(machine.pending_choice().is_none(), "the opposing victim did not trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0);

    // A controlled character with only effect-granted Bodyguard still had
    // that effective keyword when banished.
    machine
        .submit(TurnCommand::PlayCard {
            card: smite_cards[1],
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play second smite");
    machine.submit_cards(&[own_card]).expect("choose the controlled victim");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the effective keyword matched");
}

#[test]
fn challenge_banishment_filters_can_require_a_victim_classification_and_return_that_card() {
    let (p1, p2) = player_ids();
    let mut broom = character("broom-shaped", "Broom Shaped", "Test", 1, [1, 1, 1], vec![]);
    broom.classifications = vec![Classification::from_unchecked("Broom".to_owned())];
    let sorcerer = character(
        "sorcerer-shaped",
        "Sorcerer Shaped",
        "Test",
        2,
        [2, 3, 1],
        vec![return_triggering_card_trigger(
            "return_broom",
            TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::AnotherControlledVictim,
                filter: Some(BanishedCardFilter {
                    classifications: Some(vec![Classification::from_unchecked("Broom".to_owned())]),
                    ..BanishedCardFilter::default()
                }),
            },
        )],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(broom.clone());
    machine.state_mut().add_definition(sorcerer.clone());
    arrange_in_play(&mut machine, p1, &sorcerer);
    let (broom_card, broom_object) = arrange_in_play(&mut machine, p1, &broom);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine
        .submit(TurnCommand::Challenge { challenger: broom_object, defender })
        .expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve return");
    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&broom_card),
        "the banished Broom card returned to hand"
    );

    let (plain_card, plain) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine
        .submit(TurnCommand::Challenge { challenger: plain, defender })
        .expect("challenge with a non-Broom");
    assert!(machine.pending_choice().is_none(), "the non-Broom victim did not trigger");
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&plain_card),
        "the non-Broom victim remained in the discard"
    );
}

#[test]
fn a_post_zone_reference_does_not_follow_the_card_after_another_trigger_moves_it() {
    let (p1, _p2) = player_ids();
    let self_banished = TriggerExpr::CharacterBanished {
        filter: BanishedCardFilter {
            source: BanishedCardSource::Source,
            ..BanishedCardFilter::default()
        },
    };
    let mut inkwell_trigger = return_triggering_card_trigger("ink_self", self_banished.clone());
    if let AbilityExpr::Triggered(ability) = &mut inkwell_trigger {
        ability.effect = EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::TriggeringCard,
            expected_zone: Some(Zone::Discard),
            destination: Zone::Inkwell,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            reveal: false,
            enter_exerted: false,
            bind: None,
        };
    }
    let victim_definition = character(
        "gramma-order-shaped",
        "Gramma Order Shaped",
        "Test",
        1,
        [1, 1, 1],
        vec![return_triggering_card_trigger("return_self", self_banished), inkwell_trigger],
    );
    let smite = banish_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(victim_definition.clone());
    machine.state_mut().add_definition(smite.clone());
    let (victim_card, _) = arrange_in_play(&mut machine, p1, &victim_definition);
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
    machine.submit_cards(&[victim_card]).expect("choose victim");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve return first");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve inkwell second");

    assert!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").contains(&victim_card),
        "the first trigger moved the card to hand"
    );
    assert!(
        !machine
            .state()
            .zones
            .cards_in_zone(Zone::Inkwell, p1)
            .expect("inkwell")
            .contains(&victim_card),
        "the second trigger found no card remaining in the discard"
    );
}
