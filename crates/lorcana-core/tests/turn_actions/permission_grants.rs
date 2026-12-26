//! Permission grants: challenging ready characters under an active grant
//! (Cinderella – Stouthearted's shape, CR 4.6.4.2 with a typed waiver).

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{
    arrange_in_play, challenge_ready_static_grantor, character, machine, player_ids, rejection,
    sidekick_character, sidekick_in_play,
};
use lorcana_core::expression::ability::{ConditionTiming, PermissionGrant, TriggeredAbility};
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::values::{
    Duration, KindFilter, PlayerRef, TriggerExpr, UsagePolicy, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// Cinderella – Stouthearted's shape: "Whenever you play a song, this
/// character may challenge ready characters this turn."
fn cinderella() -> CardDefinition {
    let mut def = character("test-cinderella", "Cinderella", "Stouthearted", 4, [3, 4, 1], vec![]);
    def.abilities = vec![lorcana_core::expression::ability::AbilityExpr::Triggered(Box::new(
        TriggeredAbility {
            id: Some(
                lorcana_core::expression::ability::AbilityId::new("ready_challenges")
                    .expect("ability id"),
            ),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Song,
                player: PlayerRef::You,
                filter: None,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GrantPermission {
                target: lorcana_core::expression::effects::ObjectRef::Source,
                grant: PermissionGrant::ChallengeReadyCharacters,
                duration: Duration::ThisTurn,
            },
            usage_policy: UsagePolicy::Unlimited,
        },
    ))];
    def
}

/// A ready defender that survives one challenge: high willpower.
fn durable_defender() -> CardDefinition {
    let mut def = character("test-ready-defender", "Ready Defender", "Test", 3, [1, 9, 1], vec![]);
    def.abilities.clear();
    def
}

/// Grants the challenge-ready permission directly to `object` for this turn.
fn grant_ready_challenges(
    machine: &mut lorcana_core::turn::TurnMachine,
    object: lorcana_core::state::ObjectInstanceId,
) {
    let controller = machine.state().players.active();
    machine
        .state_mut()
        .add_permission_modifier(
            object,
            PermissionGrant::ChallengeReadyCharacters,
            None,
            Duration::ThisTurn,
            None,
            controller,
        )
        .expect("grant permission");
}

#[test]
fn without_the_grant_a_ready_character_cannot_be_challenged() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    // The defender stays ready.

    let rejection = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the exerted-defender requirement stands without a grant"
    );
}

#[test]
fn the_grant_permits_challenging_a_ready_character_this_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    machine.state_mut().add_definition(durable_defender());
    let (_, defender) = arrange_in_play(&mut machine, p2, &durable_defender());
    grant_ready_challenges(&mut machine, challenger);

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    assert_eq!(
        machine.state().objects.get(&defender).expect("object").damage,
        3,
        "the ready defender took the challenge damage"
    );
}

#[test]
fn the_grant_expires_at_the_next_turn() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    machine.state_mut().add_definition(durable_defender());
    let (_, defender) = arrange_in_play(&mut machine, p2, &durable_defender());
    grant_ready_challenges(&mut machine, challenger);

    // Both turns pass so the same challenger acts again next turn.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
    let rejection = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the expired grant no longer waives the requirement"
    );
}

#[test]
fn a_static_grant_waives_the_ready_requirement_while_its_condition_holds() {
    // The Piglet shape: a conditional continuous grant ("while your
    // condition holds, this character can challenge ready characters")
    // exists exactly while its source is in play and its condition holds.
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let grantor = challenge_ready_static_grantor("static-grantor", Some(sidekick_in_play()));
    machine.state_mut().add_definition(grantor.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &grantor);
    machine.state_mut().add_definition(durable_defender());
    let (_, defender) = arrange_in_play(&mut machine, p2, &durable_defender());

    // Without the Sidekick the condition fails and the requirement stands.
    let rejection = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the failed condition drops the continuous grant"
    );

    // The Sidekick arriving flips the gate; the same challenge is legal.
    let sidekick = sidekick_character("sidekick-ally");
    machine.state_mut().add_definition(sidekick.clone());
    arrange_in_play(&mut machine, p1, &sidekick);
    machine
        .submit(TurnCommand::Challenge { challenger, defender })
        .expect("the static grant waives the exerted-defender requirement");
    assert_eq!(
        machine.state().objects.get(&defender).expect("object").damage,
        2,
        "the ready defender took the challenge damage"
    );
}

#[test]
fn the_static_grant_lapses_when_its_condition_stops_holding() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let grantor = challenge_ready_static_grantor("static-grantor", Some(sidekick_in_play()));
    machine.state_mut().add_definition(grantor.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &grantor);
    let sidekick = sidekick_character("sidekick-ally");
    machine.state_mut().add_definition(sidekick.clone());
    let (_, sidekick_object) = arrange_in_play(&mut machine, p1, &sidekick);
    machine.state_mut().add_definition(durable_defender());
    let (_, defender) = arrange_in_play(&mut machine, p2, &durable_defender());

    // The Sidekick leaving play ends the grant even though the granter
    // itself stays in play.
    machine
        .state_mut()
        .move_object(sidekick_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("the Sidekick leaves play");
    let rejection = rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the lapsed condition drops the continuous grant"
    );
}

#[test]
fn a_ready_bodyguard_satisfies_the_limiter_under_the_grant() {
    // Without the grant the ready Bodyguard is not a legal target, so it
    // cannot satisfy the limiter: challenging the exerted victim is legal.
    let (p1, p2) = player_ids();
    let (mut ungranted, f) = machine();
    let (_, challenger) = arrange_in_play(&mut ungranted, p1, &f.bully);
    let (_, _bodyguard) = arrange_in_play(&mut ungranted, p2, &f.bodyguard);
    let (_, victim) = arrange_in_play(&mut ungranted, p2, &f.weakling);
    ungranted.state_mut().exert_object(victim).expect("exert victim");

    ungranted
        .submit(TurnCommand::Challenge { challenger, defender: victim })
        .expect("challenge without the grant");

    // Under the grant the ready Bodyguard is challengeable, so the limiter
    // forces choosing it; challenging the victim is rejected.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, bodyguard) = arrange_in_play(&mut machine, p2, &f.bodyguard);
    let (_, victim) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(victim).expect("exert victim");
    grant_ready_challenges(&mut machine, challenger);

    let rejection =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender: victim }));
    assert!(
        matches!(rejection.kind, RejectionKind::IllegalTarget { .. }),
        "the ready Bodyguard must be chosen if able under the grant"
    );
    machine
        .submit(TurnCommand::Challenge { challenger, defender: bodyguard })
        .expect("challenge the ready bodyguard");
}

#[test]
fn the_printed_trigger_grants_the_permission_through_a_song_play() {
    // The full printed shape: playing a song queues Cinderella's ability;
    // resolving it grants the permission to her, unlocking a ready target.
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let cinderella_def = cinderella();
    machine.state_mut().add_definition(cinderella_def.clone());
    let (_, cinderella_object) = arrange_in_play(&mut machine, p1, &cinderella_def);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);

    // No grant yet: the ready defender is illegal.
    let rejection = rejection(
        machine.submit(TurnCommand::Challenge { challenger: cinderella_object, defender }),
    );
    assert!(matches!(rejection.kind, RejectionKind::IllegalTarget { .. }));

    // A song in hand played through the normal play process; its no-op
    // effect resolves and Cinderella's grant queues at the game-state check.
    let mut song = crate::support::action(
        "test-song",
        "Test Song",
        1,
        true,
        vec![EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(lorcana_core::expression::values::ValueExpr::Fixed(0)),
            bind: None,
        }],
    );
    song.inkable = false;
    machine.state_mut().add_definition(song.clone());
    crate::support::inkwell(&mut machine, p1, &f.filler.id, 2);
    let song_card = crate::support::deal_to_hand(&mut machine, p1, &song.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: song_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the song");
    // Cinderella's trigger queued; resolve it from the bag.
    let entry = crate::support::pending_bag_entry(&machine);
    machine.submit_bag_ability(entry).expect("resolve the grant");

    // The turn is still p1's: the ready defender is now legal for her.
    machine
        .submit(TurnCommand::Challenge { challenger: cinderella_object, defender })
        .expect("challenge the ready defender under the granted permission");
}
