//! Statics that shape legality: keyword grants, prevention, and keyword-filtered target queries.

use crate::support::{
    active_turn_self_keyword_static, ally_keyword_static, arrange_in_play, character, machine,
    opposing_quest_preventer, play_query, player_ids, rejection, ruthless_hook_like,
    voiceless_character,
};
use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{Duration, PlayerRef, Zone};
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand, TurnMachine};

// ----------------------------------------------------------------------
// Task 2.3: static keyword grants and legality
// ----------------------------------------------------------------------

#[test]
fn static_keyword_grants_apply_once_per_copy_and_cease_with_the_source() {
    let (p1, p2) = player_ids();
    let aurora_like = ally_keyword_static("ward-granter", [2, 2, 2], Keyword::Ward);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(aurora_like.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &aurora_like);
    let (_, ally) = arrange_in_play(&mut machine, p1, &f.weakling);
    let has_ward = |machine: &TurnMachine, object| {
        machine.state().has_keyword(object, KeywordKind::Ward).expect("ward")
    };

    assert!(has_ward(&machine, ally), "the ally gains Ward");
    assert!(!has_ward(&machine, first), "the source excludes itself");
    assert!(
        !machine.state().has_keyword(ally, KeywordKind::Evasive).expect("evasive"),
        "no unrelated keyword appears"
    );

    // A second copy grants the first copy Ward; the ally still has Ward
    // exactly as a boolean — duplicates do not stack (CR 8.1.2).
    let (_, second) = arrange_in_play(&mut machine, p1, &aurora_like);
    assert!(has_ward(&machine, first), "the second copy grants the first");
    assert!(has_ward(&machine, second), "and vice versa");
    assert!(has_ward(&machine, ally), "the ally keeps Ward");

    // An opponent's character is outside the owner scope.
    let (_, opposing) = arrange_in_play(&mut machine, p2, &f.weakling);
    assert!(!has_ward(&machine, opposing), "an opponent's character never gains the grant");

    machine
        .state_mut()
        .move_object(first, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish one granter");
    assert!(has_ward(&machine, ally), "the surviving copy still grants");
    assert!(!has_ward(&machine, second), "the banished granter's copy no longer receives it");
    machine
        .state_mut()
        .move_object(second, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish the other");
    assert!(!has_ward(&machine, ally), "the grant ceases when no source remains");
}

#[test]
fn a_static_evasive_grant_flows_into_challenge_legality() {
    let (p1, p2) = player_ids();
    let donald_like = ally_keyword_static("evasive-granter", [2, 2, 2], Keyword::Evasive);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(donald_like.clone());
    let (_, granter) = arrange_in_play(&mut machine, p1, &donald_like);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.weakling);
    let (_, second_challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.evasive);
    machine.state_mut().exert_object(defender).expect("exert defender");

    // The granted Evasive lets the otherwise plain challenger attack an
    // Evasive defender (CR 8.6.1), without any effect-created grant.
    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // Banish the granter and the same declaration is illegal again; a fresh
    // exerted defender stands in for the one the first challenge banished.
    machine
        .state_mut()
        .move_object(granter, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish granter");
    let (_, second_defender) = arrange_in_play(&mut machine, p2, &f.evasive);
    machine.state_mut().exert_object(second_defender).expect("exert defender");
    let rejected = rejection(machine.submit(TurnCommand::Challenge {
        challenger: second_challenger,
        defender: second_defender,
    }));
    assert!(matches!(rejected.kind, RejectionKind::IllegalTarget { .. }));
}

#[test]
fn a_conditional_self_grant_follows_turn_activity() {
    let (p1, _p2) = player_ids();
    let robin_like = active_turn_self_keyword_static("turn-archer", [4, 3, 2], Keyword::Evasive);
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(robin_like.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &robin_like);
    let has_evasive = |machine: &TurnMachine| {
        machine.state().has_keyword(object, KeywordKind::Evasive).expect("evasive")
    };

    assert!(has_evasive(&machine), "the controller is the active player on their own turn");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end the turn");
    assert!(machine.state().turn.active_player != p1, "the turn passed to the opponent");
    assert!(!has_evasive(&machine), "the grant switches off on the opponent's turn");
}

#[test]
fn valued_static_keyword_grants_stack_across_copies() {
    let (p1, _p2) = player_ids();
    let granter = ally_keyword_static("challenger-granter", [2, 2, 2], Keyword::Challenger(1));
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(granter.clone());
    arrange_in_play(&mut machine, p1, &granter);
    arrange_in_play(&mut machine, p1, &granter);
    let (_, ally) = arrange_in_play(&mut machine, p1, &f.weakling);

    // Valued keywords stack (CR 8.1.2): each granting copy contributes
    // its own Challenger instance to the same ally.
    assert_eq!(
        machine.state().challenger_bonus(ally).expect("bonus"),
        2,
        "two granting copies contribute one instance each"
    );
}

// ----------------------------------------------------------------------
// Task 2.3 continued: static prevention and source-state conditions
// ----------------------------------------------------------------------

#[test]
fn static_quest_prevention_applies_only_while_the_source_is_exerted() {
    let (p1, p2) = player_ids();
    let preventer = opposing_quest_preventer("quest-preventer", [3, 6, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(preventer.clone());
    let (_, source) = arrange_in_play(&mut machine, p1, &preventer);
    let (_, opposing_quester) = arrange_in_play(&mut machine, p2, &f.bully);
    let (_, own_quester) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine.state_mut().exert_object(source).expect("exert the preventer");

    // Pass the turn to the opponent: their quest is prevented (CR 1.2.2).
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert_eq!(machine.state().turn.active_player, p2);
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: opposing_quester }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "an opposing character cannot quest while the exerted source is in play, got {:?}",
        rejected.kind,
    );

    // Ready the source and the prevention lifts immediately.
    machine.state_mut().ready_object(source).expect("ready the source");
    machine.submit(TurnCommand::Quest { object: opposing_quester }).expect("quest once readied");

    // Re-exert and banish the source: prevention ends with it leaving play.
    let (_, second_opposing) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(source).expect("exert again");
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: second_opposing }));
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish the source");
    machine.submit(TurnCommand::Quest { object: second_opposing }).expect("quest after banish");

    // The controller's own characters are outside the opposing scope even
    // while a fresh exerted preventer is in play.
    let (_, second_source) = arrange_in_play(&mut machine, p1, &preventer);
    machine.state_mut().exert_object(second_source).expect("exert second");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn back");
    assert_eq!(machine.state().turn.active_player, p1);
    machine.submit(TurnCommand::Quest { object: own_quester }).expect("own quest is unaffected");
}

#[test]
fn static_quest_prevention_reads_each_copys_own_exertion() {
    let (p1, p2) = player_ids();
    let preventer = opposing_quest_preventer("quest-preventer-dup", [3, 6, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(preventer.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &preventer);
    let (_, second) = arrange_in_play(&mut machine, p1, &preventer);
    let (_, opposing_quester) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(first).expect("exert the first copy only");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: opposing_quester }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "one exerted copy is enough"
    );

    // The ready copy never contributes: readying the exerted copy switches
    // the prevention off even though the second copy remains in play.
    machine.state_mut().ready_object(first).expect("ready the first");
    assert!(machine.state().objects.get(&second).expect("second").ready, "fixture sanity");
    machine.submit(TurnCommand::Quest { object: opposing_quester }).expect("no copy is exerted");
}

#[test]
fn static_sing_prevention_excludes_the_voiceless_singer() {
    let (p1, _p2) = player_ids();
    let voiceless = voiceless_character("voiceless-singer", [3, 4, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(voiceless.clone());
    let (_, voiceless_object) = arrange_in_play(&mut machine, p1, &voiceless);
    machine.state_mut().ready_object(voiceless_object).expect("ready");
    let (_, plain) = arrange_in_play(&mut machine, p1, &f.bully);
    machine.state_mut().ready_object(plain).expect("ready");

    // The voiceless character is not a singing candidate even though it is
    // ready, dry, and costly enough (CR 1.2.2, CR 5.4.4.2); the plain one is.
    let candidates = lorcana_core::state::planner::singing_candidates(machine.state(), p1, 2)
        .expect("candidates");
    assert!(!candidates.contains(&voiceless_object), "the prevention excludes the singer");
    assert!(candidates.contains(&plain), "an unaffected character still sings");

    // A character entering play after the prevention already applies is
    // equally affected (CR 6.4.2.3): a second voiceless copy is excluded too.
    let (_, second_voiceless) = arrange_in_play(&mut machine, p1, &voiceless);
    machine.state_mut().ready_object(second_voiceless).expect("ready");
    let candidates = lorcana_core::state::planner::singing_candidates(machine.state(), p1, 2)
        .expect("candidates");
    assert!(!candidates.contains(&second_voiceless), "late-entering copies are prevented as well");
}

// ----------------------------------------------------------------------
// Task 2.3 continued: keyword-filtered static target queries
// ----------------------------------------------------------------------

#[test]
fn keyword_filtered_grants_match_the_effective_keyword_set() {
    let (p1, p2) = player_ids();
    let hook = ruthless_hook_like("ruthless-hook", [5, 4, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(hook.clone());
    let (_, source) = arrange_in_play(&mut machine, p1, &hook);
    let (_, printed_evasive) = arrange_in_play(&mut machine, p2, &f.evasive);
    let (_, plain) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(source).expect("exert the hook");
    let reckless = |machine: &TurnMachine, object| {
        machine.state().has_keyword(object, KeywordKind::Reckless).expect("reckless")
    };

    assert!(reckless(&machine, printed_evasive), "printed Evasive matches");
    assert!(!reckless(&machine, plain), "a plain character does not");
    assert!(!reckless(&machine, source), "the source is outside the opposing scope");

    // Effective means effective (CR 8.1.2, CR 8.2.2): an effect-granted
    // Evasive qualifies exactly like a printed one.
    machine
        .state_mut()
        .grant_keyword(plain, Keyword::Evasive, None, Duration::ThisTurn, p2, None)
        .expect("grant evasive");
    assert!(reckless(&machine, plain), "granted Evasive qualifies");

    // Readying the source or removing it ends the grant immediately.
    machine.state_mut().ready_object(source).expect("ready the hook");
    assert!(!reckless(&machine, printed_evasive), "the grant lifts when the source readies");
    machine.state_mut().exert_object(source).expect("exert again");
    assert!(reckless(&machine, printed_evasive), "and returns when exerted again");
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish the hook");
    assert!(!reckless(&machine, printed_evasive), "the grant ends with the source leaving play");

    // Reckless is not cosmetic: the affected character cannot quest
    // (CR 8.7.2). Set up a fresh exerted hook and pass the turn.
    let (_, second_hook) = arrange_in_play(&mut machine, p1, &hook);
    machine.state_mut().exert_object(second_hook).expect("exert second hook");
    machine.state_mut().ready_object(printed_evasive).expect("ready the evasive");
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    assert_eq!(machine.state().turn.active_player, p2);
    let rejected = rejection(machine.submit(TurnCommand::Quest { object: printed_evasive }));
    assert!(matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
}

#[test]
fn keyword_filtered_grants_chain_through_other_statics_but_cycles_fail_loudly() {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let (p1, p2) = player_ids();
    let hook = ruthless_hook_like("chain-hook", [5, 4, 2]);
    let donald_like = ally_keyword_static("chain-donald", [2, 2, 2], Keyword::Evasive);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(hook.clone());
    machine.state_mut().add_definition(donald_like.clone());
    let (_, source) = arrange_in_play(&mut machine, p1, &hook);
    machine.state_mut().exert_object(source).expect("exert the hook");
    let (_, opposing_donald) = arrange_in_play(&mut machine, p2, &donald_like);
    let (_, opposing_ally) = arrange_in_play(&mut machine, p2, &f.weakling);
    let reckless = |machine: &TurnMachine, object| {
        machine.state().has_keyword(object, KeywordKind::Reckless).expect("reckless")
    };

    // The opponent's Donald-like granter gives the weakling Evasive through
    // a continuous static; Hook's keyword filter reads that effective grant
    // without special casing — an acyclic cross-static dependency.
    assert!(reckless(&machine, opposing_ally), "static-granted Evasive qualifies");
    assert!(!reckless(&machine, opposing_donald), "the granter itself never gained Evasive");

    // A cyclic encoding — granting a keyword to objects filtered by that
    // same keyword — cannot terminate; the depth cap fails loudly instead
    // of recursing forever or silently dropping the clause.
    let mut cyclic_query = play_query(PlayerRef::Any);
    cyclic_query.keyword = Some(KeywordKind::Ward);
    let cyclic = character(
        "cyclic-ward-granter",
        "Cyclic",
        "Test",
        2,
        [2, 2, 2],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Query(Box::new(cyclic_query)),
                keyword: Keyword::Ward,
            },
        }))],
    );
    machine.state_mut().add_definition(cyclic.clone());
    arrange_in_play(&mut machine, p1, &cyclic);
    assert!(
        machine.state().has_keyword(opposing_ally, KeywordKind::Ward).is_err(),
        "a cyclic keyword dependency fails loudly"
    );
}

#[test]
fn keyword_filtered_grants_read_each_copys_own_exertion() {
    let (p1, p2) = player_ids();
    let hook = ruthless_hook_like("dup-hook", [5, 4, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(hook.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &hook);
    arrange_in_play(&mut machine, p1, &hook);
    let (_, evasive) = arrange_in_play(&mut machine, p2, &f.evasive);
    let reckless = |machine: &TurnMachine| {
        machine.state().has_keyword(evasive, KeywordKind::Reckless).expect("reckless")
    };

    assert!(!reckless(&machine), "no copy exerted, no grant");
    machine.state_mut().exert_object(first).expect("exert the first copy");
    assert!(reckless(&machine), "one exerted copy applies the grant");
    machine.state_mut().ready_object(first).expect("ready it again");
    assert!(!reckless(&machine), "the ready copy never contributed");
}
