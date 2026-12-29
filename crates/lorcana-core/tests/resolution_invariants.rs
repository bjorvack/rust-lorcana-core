//! Invariant coverage for the resolution machine: fixpoint termination,
//! bag exhaustion, replay determinism, and rollback without partial
//! events.

use lorcana_core::expression::cost::{CostExpr, Placement};
use lorcana_core::expression::effects::{DestinationOwner, EffectExpr};
use lorcana_core::expression::values::{
    CardQuery, CardSelection, Chooser, Distinctness, KindFilter, PlayerRef, Quantity,
    SelectionVisibility, ShuffleScope, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::resolution::{ChoiceRequest, PendingChoice, ResolutionOutcome, Resolver};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
use lorcana_core::state::queue::{BagEntry, EffectContext, QueuedPayload};
use lorcana_core::state::{
    GameState, ObjectInstanceId, Player, PlayerId, Visibility, Zone as StateZone,
};

fn gain(amount: i32) -> EffectExpr {
    EffectExpr::GainLore {
        player: PlayerRef::You,
        amount: Box::new(ValueExpr::Fixed(amount)),
        bind: None,
    }
}

#[expect(
    clippy::expect_used,
    reason = "shared test builder; failures inside a test builder are loud by design"
)]
fn character(id: &str, cost: u8, willpower: i32) -> CardDefinition {
    CardDefinition {
        id: id.parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: id.replace('-', " "), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
        cost,
        inkable: true,
        kind: CardKind::Character { version: "1".to_string(), strength: 2, willpower, lore: 1 },
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

#[expect(
    clippy::expect_used,
    reason = "shared test builder; failures inside a test builder are loud by design"
)]
fn play_state() -> (GameState, ObjectInstanceId) {
    let player = Player::new(PlayerId::new(1));
    let other = Player::new(PlayerId::new(2));
    let mut state = GameState::new(0, &[player, other]).expect("valid state");
    let def = character("test-bear", 2, 5);
    let id = def.id.clone();
    state.add_definition(def);
    let card = state.create_instance(id, PlayerId::new(1)).expect("create");
    state
        .place_card(
            card,
            StateZone::Play,
            PlayerId::new(1),
            Visibility::FaceUp,
            Some(PlayerId::new(1)),
        )
        .expect("play");
    let object = state.object_for_instance(card).expect("object");
    for _ in 0..4 {
        let ink = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create ink");
        state
            .place_card(ink, StateZone::Inkwell, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("ink");
    }
    (state, object)
}

fn context_for(object: ObjectInstanceId) -> EffectContext {
    let mut context = EffectContext::for_controller(PlayerId::new(1));
    context.source = Some(object);
    context
}

#[test]
fn a_wide_simultaneous_state_check_terminates() {
    let (mut state, object) = play_state();
    // Fifty characters at lethal damage: one fixpoint pass finds all
    // conditions, applies all results together, and terminates.
    for _ in 0..50 {
        let card = state
            .create_instance("test-bear".parse::<CardDefinitionId>().expect("id"), PlayerId::new(1))
            .expect("create");
        state
            .place_card(
                card,
                StateZone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("play");
        let target = state.object_for_instance(card).expect("object");
        state.objects.get_mut(&target).expect("object").damage = 5;
    }
    let mut resolver = Resolver::for_effect(gain(0), context_for(object));
    resolver.run(&mut state).expect("the fixpoint terminates");

    // Only the undamaged source object remains in play.
    let in_play = state.objects.values().filter(|object| object.is_in_play()).count();
    assert_eq!(in_play, 1, "every lethal object banished in the check");
}

#[test]
fn the_step_limit_bounds_every_resolution() {
    let (mut state, object) = play_state();
    // A pathological sequence cannot loop forever: the step limit is the
    // universal termination bound.
    let effect = EffectExpr::Sequence((0..5000).map(|_| gain(1)).collect());
    let mut resolver = Resolver::for_effect(effect, context_for(object)).with_limits(
        lorcana_core::resolution::ResolutionLimits { max_steps: 100, max_frame_depth: 256 },
    );
    assert!(matches!(
        resolver.run(&mut state),
        Err(lorcana_core::resolution::ResolutionError::StepLimitExceeded { .. })
    ));
}

#[test]
fn the_bag_exhausts_with_each_ability_resolved_once() {
    let (mut state, object) = play_state();
    for _ in 0..20 {
        let ability = lorcana_core::expression::ability::TriggeredAbility {
            id: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: gain(1),
            usage_policy: UsagePolicy::Unlimited,
        };
        let entry = BagEntry::new(
            state.next_effect_id().expect("id"),
            QueuedPayload::Ability(Box::new(ability)),
            EffectContext::for_controller(PlayerId::new(1)),
        );
        state.zones.add_to_bag(entry, PlayerId::new(1)).expect("queue");
    }

    let mut resolver = Resolver::for_effect(gain(0), context_for(object));
    let mut resolutions = 0;
    loop {
        match resolver.run(&mut state).expect("run") {
            ResolutionOutcome::Completed => break,
            ResolutionOutcome::AwaitingChoice(PendingChoice {
                request: ChoiceRequest::BagAbility { entries },
                ..
            }) => {
                resolutions += 1;
                assert!(resolutions <= 20, "each ability resolves exactly once");
                resolver.submit_bag_ability(entries[0]).expect("resolve");
            }
            other @ ResolutionOutcome::AwaitingChoice(_) => {
                panic!("unexpected choice in the bag loop: {other:?}")
            }
            ResolutionOutcome::AwaitingPayment(_) => {
                panic!("unexpected payment pending")
            }
        }
    }
    assert_eq!(resolutions, 20);
    assert_eq!(state.lore_of(PlayerId::new(1)).expect("lore"), 20);
    assert_eq!(state.zones.bag(PlayerId::new(1)).expect("bag"), []);
}

#[test]
fn identical_resolutions_replay_identically() {
    let run = |seed: u64| {
        let (mut state, object) = play_state();
        // `play_state` builds with seed 0; reseeding must replace the rng,
        // not just the descriptive field — a shuffle reads only the rng.
        state.seed = seed;
        state.rng = lorcana_core::state::DeterministicRng::new(seed);
        // Shuffle the deck (RNG-driven), then resolve a fixed flow with a
        // selection so choices and randomness both participate.
        for _ in 0..6 {
            let card = state
                .create_instance(
                    "test-bear".parse::<CardDefinitionId>().expect("id"),
                    PlayerId::new(1),
                )
                .expect("create");
            state
                .place_card(card, StateZone::Deck, PlayerId::new(1), Visibility::FaceDown, None)
                .expect("deal");
        }
        state.shuffle_deck(PlayerId::new(1)).expect("shuffle");
        let effect = EffectExpr::Sequence(vec![
            EffectExpr::Shuffle { zone: Zone::Deck, owner: ShuffleScope::Player(PlayerRef::You) },
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::Fixed(2)),
                bind: None,
            },
            EffectExpr::MoveCards {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Hand,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Any,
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
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                destination: Zone::Discard,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                enter_exerted: false,
                bind: None,
            },
        ]);
        let mut resolver = Resolver::for_effect(effect, context_for(object));
        let mut picks = Vec::new();
        loop {
            match resolver.run(&mut state).expect("run") {
                ResolutionOutcome::Completed => break,
                ResolutionOutcome::AwaitingChoice(pending) => {
                    if let ChoiceRequest::Cards { candidates, .. } = pending.request {
                        let chosen = candidates[0];
                        picks.push(chosen);
                        resolver.submit_cards(&[chosen]).expect("submit");
                    } else {
                        panic!("unexpected choice {:?}", pending.request);
                    }
                }
                other @ ResolutionOutcome::AwaitingPayment(_) => {
                    panic!("unexpected outcome {other:?}")
                }
            }
        }
        (
            state.lore_of(PlayerId::new(1)).expect("lore"),
            state.events.log.iter().map(|event| event.kind).collect::<Vec<_>>(),
            state.zones.cards_in_zone(StateZone::Deck, PlayerId::new(1)).expect("deck").to_vec(),
            picks,
        )
    };
    let first = run(7);
    let second = run(7);
    assert_eq!(first, second, "same seed and choices reproduce everything");
    // Without a divergent-seed run a seed-ignoring RNG would satisfy the
    // equality above: identical output twice proves nothing about seed use.
    let other_seed = run(8);
    assert_ne!(first, other_seed, "a different seed must drive different randomness");
}

#[test]
fn a_failed_resolution_leaves_no_partial_events() {
    let (mut state, object) = play_state();
    // The payment commits atomically; its dependent effect then reaches an
    // unsupported capability and fails loudly. No half-applied operations
    // or partial event sequences remain.
    let cost = CostExpr::Ink(ValueExpr::Fixed(2));
    let effect = EffectExpr::PayThen {
        cost: Box::new(cost),
        effect: Box::new(EffectExpr::Unencoded { text: "unsupported test effect".to_owned() }),
        bind_payment: None,
    };
    let mut resolver = Resolver::for_effect(effect, context_for(object));
    let result = resolver.run(&mut state);
    assert!(matches!(result, Err(lorcana_core::resolution::ResolutionError::Unsupported(_))));

    // The payment is all-or-nothing: exactly two ink exerted with one
    // payment event, and nothing else.
    assert_eq!(state.available_ink(PlayerId::new(1)).expect("ink"), 2);
    let payment_events = state
        .events
        .log
        .iter()
        .filter(|event| event.kind == lorcana_core::expression::values::EventKind::PaymentApplied)
        .count();
    assert_eq!(payment_events, 1);
    assert!(
        state
            .events
            .log
            .iter()
            .all(|event| event.kind != lorcana_core::expression::values::EventKind::LoreGained),
        "the dependent clause never ran"
    );
}
