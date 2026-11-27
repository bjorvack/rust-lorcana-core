//! Behavior coverage for the turn machine: deterministic setup, turn
//! phases, core player actions, action-local checkpoints, rollback, and
//! unsupported-action diagnostics (openspec change `add-turn-actions`).

use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ActivatedAbility, TriggeredAbility,
};
use lorcana_core::expression::cost::{
    CostExpr, Placement, PlayOption, PlayOptionKind, ShiftTargetRequirement,
};
use lorcana_core::expression::effects::{DestinationOwner, EffectExpr, ObjectRef, ObjectTarget};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, Characteristic, Chooser, Distinctness, Duration,
    EventKind, KindFilter, PlayerRef, Quantity, ReferenceExpr, SelectionVisibility, TriggerExpr,
    UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
use lorcana_core::state::{
    AmountTiming, ApplicationMode, CardInstanceId, EffectInstanceId, ModifierOperation,
    ObjectInstanceId, Player, PlayerId, TurnPhase, Visibility,
};
use lorcana_core::turn::{ActionRejection, RejectionKind, TurnCommand, TurnMachine, TurnOutcome};

fn player_ids() -> (PlayerId, PlayerId) {
    (PlayerId::new(1), PlayerId::new(2))
}

/// A triggered ability that gains its controller one lore when it resolves.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn gain_lore_trigger(id: &str, trigger: TriggerExpr) -> AbilityExpr {
    AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new(id).expect("ability id")),
        trigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn character(
    id: &str,
    name: &str,
    version: &str,
    cost: u8,
    stats: [i32; 3],
    abilities: Vec<AbilityExpr>,
) -> CardDefinition {
    let [strength, willpower, lore] = stats;
    CardDefinition {
        id: id.parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
        cost,
        inkable: true,
        kind: CardKind::Character { version: version.to_string(), strength, willpower, lore },
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities,
        effects: vec![],
        play_options: vec![],
    }
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn action(id: &str, name: &str, cost: u8, song: bool, effects: Vec<EffectExpr>) -> CardDefinition {
    CardDefinition {
        id: id.parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
        cost,
        inkable: false,
        kind: CardKind::Action { song },
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects,
        play_options: vec![],
    }
}

/// A triggered ability that gains lore when the card itself quested.
fn quested_trigger(id: &str) -> AbilityExpr {
    gain_lore_trigger(
        id,
        TriggerExpr::CharacterQuested { card: Some(Box::new(ReferenceExpr::ThisCard)) },
    )
}

/// A plain fixture table: every card used by more than one test.
struct Fixtures {
    quester: CardDefinition,
    singer: CardDefinition,
    bully: CardDefinition,
    weakling: CardDefinition,
    pinger: CardDefinition,
    greedy: CardDefinition,
    young_hero: CardDefinition,
    grown_hero: CardDefinition,
    tale: CardDefinition,
    endwatcher: CardDefinition,
    challenger_trigger: CardDefinition,
    self_banisher: CardDefinition,
    filler: CardDefinition,
    location: CardDefinition,
    evasive: CardDefinition,
    bodyguard: CardDefinition,
    reckless_pinger: CardDefinition,
    rusher: CardDefinition,
    challenger_bonus: CardDefinition,
    supporter: CardDefinition,
    ward: CardDefinition,
    hex: CardDefinition,
}

#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "test fixture table; one definition per behavior family keeps every test's card data in one place"
)]
fn fixtures() -> Fixtures {
    let quester = character("quester-eager", "Quester", "Eager", 1, [2, 3, 2], vec![]);
    let singer = character(
        "singer-of-tales-legend",
        "Singer of Tales",
        "Legend",
        2,
        [2, 3, 2],
        vec![quested_trigger("quest_lore")],
    );
    let bully = character("bully-big", "Bully", "Big", 2, [3, 4, 1], vec![]);
    let weakling = character("weakling-small", "Weakling", "Small", 1, [2, 2, 1], vec![]);
    let pinger = character(
        "pinger-tapping",
        "Pinger",
        "Tapping",
        1,
        [1, 3, 1],
        vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("ping").expect("ability id"),
            cost: CostExpr::Ink(ValueExpr::Fixed(1)),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))],
    );
    let greedy = character(
        "greedy-costly",
        "Greedy",
        "Costly",
        1,
        [1, 3, 1],
        vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("drain").expect("ability id"),
            cost: CostExpr::Ink(ValueExpr::Fixed(5)),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))],
    );
    let mut young_hero = character("hero-young", "Hero", "Young", 1, [1, 3, 1], vec![]);
    young_hero.name = CardName { name: "Hero".to_string(), also_named: vec![] };
    let mut grown_hero = character(
        "hero-grown",
        "Hero",
        "Grown",
        2,
        [3, 4, 2],
        vec![gain_lore_trigger("played_lore", TriggerExpr::ThisCardPlayed)],
    );
    grown_hero.name = CardName { name: "Hero".to_string(), also_named: vec![] };
    grown_hero.play_options = vec![PlayOption {
        kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
        cost: CostExpr::Ink(ValueExpr::Fixed(1)),
    }];
    grown_hero.keywords = vec![Keyword::Shift {
        cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
        target_requirement: ShiftTargetRequirement::SameName,
    }];
    // The action's optional clause parks the resolution so tests can
    // observe the card mid-process; the amount counts the discard, which
    // must exclude the resolving action itself.
    let tale = action(
        "tale-told",
        "Tale Told",
        1,
        false,
        vec![
            EffectExpr::Optional {
                effect: Box::new(EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(0)),
                    bind: None,
                }),
                bind_outcome: Some(
                    BindingId::new("told").map_err(|e| e.to_string()).expect("binding"),
                ),
            },
            EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Count(Box::new(
                    lorcana_core::expression::values::CountSource::Query(Box::new(CardQuery {
                        zone: Zone::Discard,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Any,
                        classifications: None,
                        name: None,
                        inks: None,
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                    })),
                ))),
                bind: None,
            },
        ],
    );
    // Reads its own (modified) strength when the end-of-turn trigger
    // resolves, proving triggers run while ThisTurn effects still apply.
    let endwatcher = character(
        "endwatcher-patient",
        "Endwatcher",
        "Patient",
        2,
        [2, 4, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("end_stat_lore").expect("ability id")),
            trigger: TriggerExpr::EndOfTurn,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Strength,
                    of: Box::new(ReferenceExpr::Source),
                }),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let challenger_trigger = character(
        "defiant-guardian",
        "Defiant Guardian",
        "First",
        2,
        [2, 4, 1],
        vec![gain_lore_trigger("challenged_lore", TriggerExpr::ChallengeDeclared)],
    );
    let self_banisher = character(
        "self-banisher-fleeting",
        "Self Banisher",
        "Fleeting",
        1,
        [2, 2, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("flee").expect("ability id")),
            trigger: TriggerExpr::ChallengeDeclared,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Source)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let filler = character("filler-blank", "Filler", "Blank", 1, [1, 1, 1], vec![]);
    let with_keyword = |id: &str, name: &str, version: &str, stats: [i32; 3], keyword: Keyword| {
        let mut definition = character(id, name, version, 1, stats, vec![]);
        definition.keywords = vec![keyword];
        definition
    };
    let evasive = with_keyword("warden-evasive", "Warden", "Evasive", [2, 2, 1], Keyword::Evasive);
    let bodyguard =
        with_keyword("guard-bodyguard", "Guard", "Bodyguard", [2, 3, 1], Keyword::Bodyguard);
    let mut reckless_pinger = pinger.clone();
    reckless_pinger.id = "pinger-reckless".parse::<CardDefinitionId>().expect("valid id");
    reckless_pinger.name = CardName { name: "Reckless Pinger".to_string(), also_named: vec![] };
    reckless_pinger.keywords = vec![Keyword::Reckless];
    let rusher = with_keyword("sprinter-rush", "Sprinter", "Rush", [2, 2, 1], Keyword::Rush);
    let challenger_bonus = with_keyword(
        "veteran-challenger",
        "Veteran",
        "Challenger",
        [3, 3, 1],
        Keyword::Challenger(2),
    );
    let supporter = with_keyword("ally-support", "Ally", "Support", [3, 4, 1], Keyword::Support);
    let ward = with_keyword("mystic-ward", "Mystic", "Ward", [2, 3, 1], Keyword::Ward);
    // A targeting action: one chosen character in play gains strength this
    // turn, so its pending choice exercises the Ward filter.
    let hex = action(
        "hex-strengthen",
        "Hex of Strength",
        1,
        false,
        vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
                        classifications: None,
                        name: None,
                        inks: None,
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(BindingId::new("chosen").expect("binding")),
                characteristic: lorcana_core::expression::effects::ModifierCharacteristic::Strength,
                amount: lorcana_core::expression::effects::ValueTiming::Resolved(Box::new(
                    ValueExpr::Fixed(2),
                )),
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                duration: Duration::ThisTurn,
            },
        ])],
    );
    let mut location = filler.clone();
    location.id = "star-haven-first".parse::<CardDefinitionId>().expect("valid id");
    location.name = CardName { name: "Star Haven".to_string(), also_named: vec![] };
    location.kind =
        CardKind::Location { version: "First".to_string(), move_cost: 2, willpower: 3, lore: 1 };
    location.inkable = false;

    Fixtures {
        quester,
        singer,
        bully,
        weakling,
        pinger,
        greedy,
        young_hero,
        grown_hero,
        tale,
        endwatcher,
        challenger_trigger,
        self_banisher,
        filler,
        location,
        evasive,
        bodyguard,
        reckless_pinger,
        rusher,
        challenger_bonus,
        supporter,
        ward,
        hex,
    }
}

/// A ready-to-play machine: both players keep their opening hands, turn 1
/// is open for the active player, and every fixture definition is loaded.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn machine() -> (TurnMachine, Fixtures) {
    let (p1, p2) = player_ids();
    let f = fixtures();
    let definitions = vec![
        f.quester.clone(),
        f.singer.clone(),
        f.bully.clone(),
        f.weakling.clone(),
        f.pinger.clone(),
        f.greedy.clone(),
        f.young_hero.clone(),
        f.grown_hero.clone(),
        f.tale.clone(),
        f.endwatcher.clone(),
        f.challenger_trigger.clone(),
        f.self_banisher.clone(),
        f.filler.clone(),
        f.location.clone(),
        f.evasive.clone(),
        f.bodyguard.clone(),
        f.reckless_pinger.clone(),
        f.rusher.clone(),
        f.challenger_bonus.clone(),
        f.supporter.clone(),
        f.ward.clone(),
        f.hex.clone(),
    ];
    let mut decks = std::collections::BTreeMap::new();
    decks.insert(p1, vec![f.filler.id.clone(); 40]);
    decks.insert(p2, vec![f.filler.id.clone(); 40]);
    let mut machine =
        TurnMachine::setup(7, &[Player::new(p1), Player::new(p2)], definitions, &decks)
            .expect("setup");
    // Both players keep their opening hand.
    while let Some(player) = machine.awaiting_mulligan() {
        machine.submit(TurnCommand::Mulligan { player, cards: Vec::new() }).expect("keep hand");
    }
    assert!(matches!(pending_outcome(&machine), TurnOutcome::AwaitingAction));
    (machine, f)
}

#[expect(clippy::panic, reason = "test helper; failures stay loud by design")]
fn rejection(result: Result<TurnOutcome, lorcana_core::turn::TurnError>) -> ActionRejection {
    match result {
        Err(lorcana_core::turn::TurnError::Rejected(rejection)) => rejection,
        other => panic!("expected a rejection, got {other:?}"),
    }
}

/// The outcome the machine currently waits on.
fn pending_outcome(machine: &TurnMachine) -> TurnOutcome {
    if let Some(choice) = machine.pending_choice() {
        return TurnOutcome::AwaitingChoice(choice);
    }
    match machine.awaiting_mulligan() {
        Some(player) => TurnOutcome::AwaitingMulligan { player },
        None => TurnOutcome::AwaitingAction,
    }
}

/// Creates `count` card instances of `definition` in `player`'s hand, as
/// if they had been dealt there.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn deal_to_hand(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinitionId,
    count: usize,
) -> Vec<CardInstanceId> {
    let mut dealt = Vec::new();
    for _ in 0..count {
        let card = machine.state_mut().create_instance(definition.clone(), player).expect("create");
        machine
            .state_mut()
            .place_card(card, Zone::Hand, player, Visibility::FaceDown, None)
            .expect("deal to hand");
        dealt.push(card);
    }
    dealt
}

/// Places `count` ready ink cards into `player`'s inkwell.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn inkwell(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinitionId,
    count: usize,
) {
    for _ in 0..count {
        let card = machine.state_mut().create_instance(definition.clone(), player).expect("create");
        machine
            .state_mut()
            .place_card(card, Zone::Inkwell, player, Visibility::FaceDown, None)
            .expect("ink");
    }
}

/// Places a definition directly into play for `player`, ready and dry, as
/// if it had been there since a previous turn.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn arrange_in_play(
    machine: &mut TurnMachine,
    player: PlayerId,
    definition: &CardDefinition,
) -> (CardInstanceId, ObjectInstanceId) {
    let card = machine.state_mut().create_instance(definition.id.clone(), player).expect("create");
    machine
        .state_mut()
        .place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player))
        .expect("enter play");
    let object = machine.state().object_for_instance(card).expect("object");
    (card, object)
}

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
            machine.state().event_log.iter().map(|event| (event.kind, event.sequence)).collect();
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
    assert!(!machine.state().exerted_ink.contains(&ink_card), "the Ready step readied the inkwell");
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
        machine.state().modifiers.values().all(|m| m.duration != Duration::ThisTurn),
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

// ----------------------------------------------------------------------
// Task 2.1: the ink action
// ----------------------------------------------------------------------

#[test]
fn inking_moves_the_card_facedown_and_is_limited_to_once_per_turn() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let mut dealt = deal_to_hand(&mut machine, p1, &f.quester.id, 2);
    let not_inkable = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    let inkable = dealt.remove(0);
    let second_inkable = dealt.remove(0);

    machine.submit(TurnCommand::Ink { card: inkable }).expect("ink");
    let instance = machine.state().instances.get(&inkable).expect("instance");
    assert_eq!(
        instance.location.map(|location| location.zone),
        Some(Zone::Inkwell),
        "the card moved to the inkwell"
    );
    assert_eq!(instance.visibility, Visibility::FaceDown, "ink enters facedown");

    // A rejected action changes nothing: state, events, and resources.
    let before = machine.state().clone();
    let ink_rejected = rejection(machine.submit(TurnCommand::Ink { card: not_inkable }));
    assert!(matches!(ink_rejected.kind, RejectionKind::NotInkable));
    assert_eq!(*machine.state(), before, "a rejected ink commits nothing");

    let second_ink_rejected = rejection(machine.submit(TurnCommand::Ink { card: second_inkable }));
    assert!(matches!(second_ink_rejected.kind, RejectionKind::AlreadyInkedThisTurn));
    assert_eq!(*machine.state(), before, "the second ink attempt commits nothing");
}

// ----------------------------------------------------------------------
// Task 2.2: the play-card process
// ----------------------------------------------------------------------

#[test]
fn playing_a_character_pays_before_it_enters_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);

    machine.submit(TurnCommand::PlayCard { card, option: None, shift_target: None }).expect("play");

    // The card is in play under its controller.
    let object = machine.state().object_for_instance(card).expect("played object");
    let played = machine.state().objects.get(&object).expect("object");
    assert!(played.is_in_play());
    assert_eq!(played.controller, p1);
    assert!(played.drying, "a character enters play drying (CR 5.1.1.11)");

    // Cost-produced context is available to later effects: the payment
    // record carries purpose, source, and the exerted ink (CR 4.3.2.4).
    let record = machine.state().payment_history.last().expect("payment");
    assert_eq!(record.source_instance, Some(card));
    assert_eq!(record.quoted_ink, 2);
    assert_eq!(record.paid_ink_cards.len(), 2);
    assert_eq!(record.purpose, lorcana_core::expression::values::PaymentPurpose::PlayCard);

    // The payment committed before the card entered play (CR 4.3.2.4).
    let events: Vec<_> = machine.state().event_log.iter().map(|event| event.kind).collect();
    let payment_index =
        events.iter().position(|kind| *kind == EventKind::PaymentApplied).expect("payment event");
    let played_index =
        events.iter().position(|kind| *kind == EventKind::PlayedCard).expect("play event");
    assert!(payment_index < played_index, "costs are paid before the card enters play");
}

#[test]
fn an_unaffordable_play_is_rejected_without_losing_resources() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let before = machine.state().clone();

    let rejection =
        rejection(machine.submit(TurnCommand::PlayCard { card, option: None, shift_target: None }));
    assert!(matches!(rejection.kind, RejectionKind::UnpayableCost { .. }));
    assert_eq!(*machine.state(), before, "the failed play preserved all resources");
}

// ----------------------------------------------------------------------
// Task 2.3: actions resolve in the Play zone
// ----------------------------------------------------------------------

#[test]
fn an_action_stays_in_the_play_zone_while_resolving() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);

    machine.submit(TurnCommand::PlayCard { card, option: None, shift_target: None }).expect("play");
    // The optional clause parks the resolution; the action is still in the
    // Play zone and does not count itself in the discard (CR 5.4.1.2).
    let object = machine.state().object_for_instance(card).expect("action object");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").len(),
        0,
        "the action is excluded from discard checks during its own resolution"
    );

    // Declining continues the resolution: the discard count reads zero
    // because the action itself is not in the discard yet.
    machine.submit_optional(OptionalAnswer::Declined).expect("decline");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the action did not count itself");

    // After the process completed, the action moved to the discard
    // (CR 4.3.3.2).
    assert_eq!(machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard"), &[card]);
    assert!(machine.state().object_for_instance(card).is_none(), "the play-zone object ended");
}

// ----------------------------------------------------------------------
// Task 2.4: activated abilities
// ----------------------------------------------------------------------

#[test]
fn an_unpayable_ability_is_rejected_without_partial_application() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.greedy);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object,
        ability: AbilityId::new("drain").expect("ability id"),
    }));
    assert!(matches!(rejection.kind, RejectionKind::UnpayableCost { .. }));
    assert_eq!(*machine.state(), before, "nothing was applied");
    assert_eq!(machine.state().payment_history.len(), before.payment_history.len());
}

#[test]
fn a_payable_ability_pays_then_resolves() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.pinger);

    machine
        .submit(TurnCommand::ActivateAbility {
            object,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    let record = machine.state().payment_history.last().expect("payment");
    assert_eq!(record.purpose, lorcana_core::expression::values::PaymentPurpose::ActivateAbility);
    assert_eq!(record.paid_ink_cards.len(), 1);
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the effect resolved after paying");
}

#[test]
fn an_ability_trigger_waits_for_the_action_barrier() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    // A "deploy" ability whose effect moves a hand card into play; the
    // moved card's own play trigger queues at the ability's post-effect
    // game-state check and resolves through the bag, never interrupting
    // the costed action (CR 4.4.4, CR 4.4.5).
    let deployer = {
        let definition = character(
            "commander-deploying",
            "Commander",
            "Deploying",
            2,
            [2, 4, 1],
            vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("deploy").expect("ability id"),
                cost: CostExpr::Ink(ValueExpr::Fixed(1)),
                usage_policy: UsagePolicy::Unlimited,
                effect: EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            zone: Zone::Hand,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Any,
                            classifications: None,
                            name: None,
                            inks: None,
                            state: None,
                            stack_position: None,
                            stat: None,
                            group: None,
                            filter_group: None,
                            exclude: None,
                        },
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::default(),
                        visibility: SelectionVisibility::default(),
                        distinct_by: Distinctness::default(),
                    }),
                    destination: Zone::Play,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::CardOwner,
                    bind: None,
                },
            }))],
        );
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let recruit = {
        let definition = character(
            "recruit-arriving",
            "Recruit",
            "Arriving",
            1,
            [1, 2, 1],
            vec![gain_lore_trigger("arrived_lore", TriggerExpr::ThisCardPlayed)],
        );
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let (_, commander) = arrange_in_play(&mut machine, p1, &deployer);
    let moved = deal_to_hand(&mut machine, p1, &recruit.id, 1).remove(0);
    // The recruit must be the only hand card so the deterministic
    // selection moves it.
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for other in hand {
        if other != moved {
            machine
                .state_mut()
                .move_card(other, Zone::Deck, p1, Visibility::FaceDown, None)
                .expect("return filler to the deck");
        }
    }

    machine
        .submit(TurnCommand::ActivateAbility {
            object: commander,
            ability: AbilityId::new("deploy").expect("id"),
        })
        .expect("activate");
    // The ability's effect selects the card to move; the only candidate is
    // the recruit.
    machine.submit_cards(&[moved]).expect("select the recruit");

    // The costed action completed — ink paid, recruit in play — and the
    // trigger it created waits in the bag at the action barrier.
    let record = machine.state().payment_history.last().expect("payment");
    assert_eq!(record.purpose, lorcana_core::expression::values::PaymentPurpose::ActivateAbility);
    let object = machine.state().object_for_instance(moved).expect("moved into play");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the trigger has not resolved yet");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the trigger resolved from the bag");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

// ----------------------------------------------------------------------
// Task 2.5: enter-play pipeline
// ----------------------------------------------------------------------

#[test]
fn a_card_that_changes_zones_during_its_own_play_completes_from_the_new_zone() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // A play option paid entirely by discarding one hand card; the
    // announced card is the only card in hand, so the payment discards
    // the announced card itself (CR 4.3.2).
    let trade = {
        let mut definition =
            character("trade-pay-first", "Trade Pay", "First", 1, [1, 3, 1], vec![]);
        definition.inkable = true;
        definition.play_options = vec![PlayOption {
            kind: PlayOptionKind::Normal,
            cost: CostExpr::Discard(Box::new(CardSelection {
                query: CardQuery {
                    zone: Zone::Hand,
                    owner: PlayerRef::You,
                    card_type: KindFilter::Any,
                    classifications: None,
                    name: None,
                    inks: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
        }];
        machine.state_mut().add_definition(definition.clone());
        definition
    };
    let card = deal_to_hand(&mut machine, p1, &trade.id, 1).remove(0);
    // The trade card must be the only hand card, so its own discard cost
    // can only select it.
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand").to_vec();
    for other in hand {
        if other != card {
            machine
                .state_mut()
                .move_card(other, Zone::Deck, p1, Visibility::FaceDown, None)
                .expect("return filler to the deck");
        }
    }

    machine
        .submit(TurnCommand::PlayCard { card, option: Some(1), shift_target: None })
        .expect("play");

    // The play completed from the card's re-derived current zone: the
    // announced card paid its own cost, left the hand, and entered play
    // from the discard.
    let object = machine.state().object_for_instance(card).expect("played object");
    assert!(machine.state().objects.get(&object).expect("object").is_in_play());
    assert_eq!(
        machine.state().zones.cards_in_zone(Zone::Hand, p1).expect("hand"),
        &[],
        "the card paid its own cost"
    );
    let play_event = machine
        .state()
        .event_log
        .iter()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards.contains(&card))
        .expect("play event");
    assert_eq!(
        play_event.origin.map(|location| location.zone),
        Some(Zone::Discard),
        "the play was recorded from the card's new zone"
    );
    let record = machine.state().payment_history.last().expect("payment");
    assert_eq!(record.selected_cards, vec![card], "the payment discarded the announced card");
}

#[test]
fn shift_enters_with_the_stack_state_and_triggers_resolve_after() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: young, option: None, shift_target: None })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().exert_object(stack).expect("exert");
    machine.state_mut().objects.get_mut(&stack).expect("object").damage = 1;

    // Shift the grown hero over the young one.
    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: grown, option: Some(1), shift_target: Some(stack) })
        .expect("shift");

    // The shifted card entered with the covered stack's state: exerted and
    // damaged, with no observable intermediate ready state (CR 8.10).
    let object = machine.state().objects.get(&stack).expect("stack");
    assert_eq!(object.top_instance(), Some(grown));
    assert_eq!(object.stack.depth(), 2, "the stack kept both cards");
    assert!(!object.ready, "the shifted card is exerted like the card it covered");
    assert_eq!(object.damage, 1, "the shifted card kept the stack's damage");

    // On-play triggers resolve after the card entered play (CR 4.3.4.1).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve play trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the play trigger resolved");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"), "the bag drained");
}

#[test]
fn shift_inherits_drying_from_a_drying_target() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: young, option: None, shift_target: None })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = true;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: grown, option: Some(1), shift_target: Some(stack) })
        .expect("shift");
    assert!(
        machine.state().objects.get(&stack).expect("object").drying,
        "the shifted card is drying like the card it covered (CR 8.10.4)"
    );
}

#[test]
fn shift_enters_dry_on_a_dry_target() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let young = deal_to_hand(&mut machine, p1, &f.young_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: young, option: None, shift_target: None })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    // The just-played target is drying; make it dry as if a turn passed.
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = false;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card: grown, option: Some(1), shift_target: Some(stack) })
        .expect("shift");
    assert!(
        !machine.state().objects.get(&stack).expect("object").drying,
        "the shifted character entered dry on a dry target (CR 8.10.4)"
    );
}

// ----------------------------------------------------------------------
// Task 3.1: quest
// ----------------------------------------------------------------------

#[test]
fn quest_exerts_gains_lore_then_resolves_triggers() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, object) = arrange_in_play(&mut machine, p1, &f.singer);

    machine.submit(TurnCommand::Quest { object }).expect("quest");
    // The quest trigger waits in the bag (CR 4.5.2); resolve it.
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    let quest_object = machine.state().objects.get(&object).expect("object");
    assert!(!quest_object.ready, "the questing character exerted");
    // Two lore events: the quest's gain first, then the trigger's gain.
    let lore_events: Vec<usize> = machine
        .state()
        .event_log
        .iter()
        .enumerate()
        .filter(|(_, event)| event.kind == EventKind::LoreGained)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(lore_events.len(), 2, "quest lore and trigger lore both recorded");
    assert!(
        lore_events[0] < lore_events[1],
        "lore is gained before quest triggers resolve (CR 4.5.2)"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 3, "2 quest lore plus 1 trigger lore");
    // The quest action resolved its own bag: nothing pends (CR 4.5.2).
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

#[test]
fn an_illegal_quest_is_rejected_atomically() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, object) = arrange_in_play(&mut machine, p1, &f.singer);
    machine.state_mut().exert_object(object).expect("exert");
    let before = machine.state().clone();

    let quest_rejected = rejection(machine.submit(TurnCommand::Quest { object }));
    assert!(matches!(quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), before, "no exertion, lore, or events changed");

    // A drying character cannot quest either (CR 1.7.5).
    machine.state_mut().ready_object(object).expect("ready");
    machine.state_mut().objects.get_mut(&object).expect("object").drying = true;
    let before = machine.state().clone();
    let drying_quest_rejected = rejection(machine.submit(TurnCommand::Quest { object }));
    assert!(matches!(drying_quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), before);
}

// ----------------------------------------------------------------------
// Tasks 3.2–3.4: challenges
// ----------------------------------------------------------------------

#[test]
fn declaration_triggers_resolve_before_challenge_damage() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.challenger_trigger);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    // The declaration trigger waits in the bag; no damage exists yet
    // (CR 4.6.5).
    assert!(machine.pending_choice().is_some(), "the declaration trigger awaits the bag");
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 0);
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 0);

    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    // The trigger resolved before the damage step.
    assert_eq!(machine.state().lore_of(p2).expect("lore"), 1, "the declaration trigger resolved");
    let challenge_damage = machine.state().objects.get(&defender).expect("object").damage;
    assert_eq!(challenge_damage, 3, "challenge damage followed the declaration triggers");
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert!(machine.state().zones.bag_is_empty(p2).expect("bag"));
}

#[test]
fn challenge_damage_is_simultaneous_and_checked() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    // Simultaneous damage, then the game-state check banished the
    // defender (CR 4.6.6.2, CR 4.6.6.3, CR 1.8.1.4).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(
        machine.state().object_for_instance(defender_top).is_none(),
        "the defender left play through the post-damage check"
    );
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p2)
            .expect("discard")
            .contains(&defender_top),
        "the banished defender is in the discard"
    );
    // Both damage events exist and the banish happened after them.
    let events: Vec<_> = machine.state().event_log.iter().map(|event| event.kind).collect();
    let damage_positions: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, kind)| **kind == EventKind::DamageDealt)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(damage_positions.len(), 2, "both participants took damage");
    let banish_position =
        events.iter().position(|kind| *kind == EventKind::Banished).expect("banish event");
    assert!(
        damage_positions.iter().all(|position| *position < banish_position),
        "damage applied before the post-damage game-state check"
    );
}

#[test]
fn removing_a_participant_before_damage_prevents_it() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (defender_top, defender) = arrange_in_play(&mut machine, p2, &f.self_banisher);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    // The declaration trigger banished the defender; the challenge ended
    // with no damage dealt (CR 4.6.9).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 0);
    assert!(machine.state().object_for_instance(defender_top).is_none());
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p2)
            .expect("discard")
            .contains(&defender_top),
        "the banished defender is in the discard"
    );
    let events: Vec<_> = machine.state().event_log.iter().map(|event| event.kind).collect();
    assert!(!events.contains(&EventKind::DamageDealt), "no damage was dealt");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
}

#[test]
fn readying_a_challenger_does_not_remove_it() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    // The challenger's own declaration trigger readies it mid-challenge.
    let challenger_definition = {
        let mut definition = f.bully.clone();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("brace").expect("ability id")),
            trigger: TriggerExpr::ChallengeDeclared,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Ready { target: ObjectRef::Source },
            usage_policy: UsagePolicy::Unlimited,
        }))];
        definition
    };
    machine.state_mut().add_definition(challenger_definition.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &challenger_definition);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");

    // The challenger stayed in the challenge and took the defender's
    // damage despite being readied (CR 4.6.4.4).
    assert_eq!(machine.state().objects.get(&challenger).expect("object").damage, 2);
    assert!(machine.state().objects.get(&challenger).expect("object").ready);
}

/// The bag entry offered by the pending bag-ability choice.
#[expect(clippy::panic, reason = "test helper; failures stay loud by design")]
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn pending_bag_entry(machine: &TurnMachine) -> EffectInstanceId {
    match machine.pending_choice() {
        Some(lorcana_core::resolution::PendingChoice {
            request: ChoiceRequest::BagAbility { entries },
            ..
        }) => *entries.first().expect("offered entries"),
        other => panic!("expected a bag-ability choice, got {other:?}"),
    }
}

// ----------------------------------------------------------------------
// Task 4.2: rollback
// ----------------------------------------------------------------------

#[test]
fn rejected_actions_leave_state_events_and_triggers_unchanged() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    // A pending trigger in the opponent's bag must survive rejections.
    let trigger = lorcana_core::state::BagEntry::new(
        machine.state_mut().next_effect_id().expect("id"),
        lorcana_core::state::QueuedPayload::Effect(Box::new(EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        })),
        lorcana_core::state::EffectContext::for_controller(p2),
    );
    machine.state_mut().zones.add_to_bag(trigger, p2).expect("queue trigger");
    let before = machine.state().clone();

    // Illegal quest: the character is exerted.
    machine.state_mut().exert_object(challenger).expect("exert");
    let exerted_before = machine.state().clone();
    let quest_rejected = rejection(machine.submit(TurnCommand::Quest { object: challenger }));
    assert!(matches!(quest_rejected.kind, RejectionKind::CharacterNotAvailable { .. }));
    assert_eq!(*machine.state(), exerted_before, "the illegal quest rolled back");
    machine.state_mut().ready_object(challenger).expect("ready again");

    // Illegal challenge: the defender is ready.
    let challenge_rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger, defender }));
    assert!(matches!(challenge_rejected.kind, RejectionKind::IllegalTarget { .. }));

    // Unpayable ability.
    let (_, greedy) = arrange_in_play(&mut machine, p1, &f.greedy);
    let ability_rejected = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: greedy,
        ability: AbilityId::new("drain").expect("ability id"),
    }));
    assert!(matches!(ability_rejected.kind, RejectionKind::UnpayableCost { .. }));

    // A rejected action is never a silent no-op, and nothing above
    // changed state, events, payment resources, or pending triggers.
    let after = machine.state();
    assert_eq!(after.event_log.len(), before.event_log.len(), "no events committed");
    assert_eq!(after.payment_history.len(), before.payment_history.len(), "no payments applied");
    assert_eq!(
        after.zones.bag(p2).expect("bag").len(),
        before.zones.bag(p2).expect("bag").len(),
        "pending triggers unchanged"
    );
    assert_eq!(after.lore, before.lore, "lore unchanged");
}

// ----------------------------------------------------------------------
// Task 4.3: unsupported actions
// ----------------------------------------------------------------------

#[test]
fn moving_a_character_to_a_location_is_rejected_with_a_stable_diagnostic() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, character_object) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, location_object) = arrange_in_play(&mut machine, p1, &f.location);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::MoveCharacterToLocation {
        character: character_object,
        location: location_object,
    }));
    match rejection.kind {
        RejectionKind::Unsupported { action } => {
            assert_eq!(action, lorcana_core::turn::UnsupportedAction::CharacterMovement);
            assert_eq!(
                action.diagnostic(),
                "moving a character to a location is not implemented",
                "the diagnostic is stable"
            );
        }
        other => panic!("expected an unsupported rejection, got {other:?}"),
    }
    assert_eq!(*machine.state(), before, "nothing moved");
}

#[test]
fn playing_a_location_is_rejected_as_unsupported() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let card = deal_to_hand(&mut machine, p1, &f.location.id, 1).remove(0);
    let before = machine.state().clone();

    let rejection =
        rejection(machine.submit(TurnCommand::PlayCard { card, option: None, shift_target: None }));
    match rejection.kind {
        RejectionKind::Unsupported { action } => {
            assert_eq!(action.diagnostic(), "playing a location is not implemented");
        }
        other => panic!("expected an unsupported rejection, got {other:?}"),
    }
    assert_eq!(*machine.state(), before, "the location never entered play");
}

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
            .submit(TurnCommand::PlayCard { card: bully, option: None, shift_target: None })
            .expect("play");
        machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
        // Turn 2: opponent quests nothing; end immediately.
        machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
        (
            machine.state().event_log.iter().map(|event| event.kind).collect::<Vec<_>>(),
            machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec(),
            machine.state().lore.clone(),
        )
    };
    assert_eq!(run(11), run(11), "the same seed reproduces the whole turn cycle");
    assert_ne!(run(11).1, run(12).1, "a different seed changes the deck order");
}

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
        .submit(TurnCommand::PlayCard { card: hex, option: None, shift_target: None })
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
        .submit(TurnCommand::PlayCard { card: hex, option: None, shift_target: None })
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
