//! Behavior coverage for the turn machine: deterministic setup, turn
//! phases, core player actions, action-local checkpoints, rollback, and
//! unsupported-action diagnostics (openspec change `add-turn-actions`).

use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ActivatedAbility, ReplacementAbility, TriggeredAbility,
};
use lorcana_core::expression::cost::{
    CostExpr, Placement, PlayOption, PlayOptionKind, ShiftTargetRequirement,
};
use lorcana_core::expression::effects::{
    AmountSpec, DestinationOwner, EffectExpr, EffectPlayCost, EffectPlayRestrictions, ObjectRef,
    ObjectTarget, RevealSource,
};
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{
    BanishedCardFilter, BanishedCardSource, BindingId, CardQuery, CardSelection,
    ChallengeDeclarationParticipation, ChallengeParticipation, Characteristic, Chooser,
    ComparisonOp, Distinctness, Duration, EventKind, KindFilter, NameFilter, NameMatchMode,
    PaymentPurpose, PlayedCardFilter, PlayerRef, PrintedCostFilter, Quantity, ReferenceExpr,
    SelectionVisibility, ShuffleScope, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
use lorcana_core::state::events::{ChallengeRole, EventCause};
use lorcana_core::state::{
    AmountTiming, ApplicationMode, CardInstanceId, EffectInstanceId, GameEndReason,
    ModifierOperation, ObjectInstanceId, Player, PlayerId, TurnPhase, Visibility,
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
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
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
        TriggerExpr::CharacterQuested {
            card: Some(Box::new(ReferenceExpr::ThisCard)),
            player: None,
        },
    )
}

/// A plain fixture table: every card used by more than one test.
struct Fixtures {
    quester: CardDefinition,
    singer: CardDefinition,
    bully: CardDefinition,
    weakling: CardDefinition,
    pinger: CardDefinition,
    replacer: CardDefinition,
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
            name: None,
            text: None,
            cost: CostExpr::Ink(ValueExpr::Fixed(1)),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))],
    );
    let replacer = character(
        "replacer-watchful",
        "Replacer",
        "Watchful",
        0,
        [1, 3, 1],
        vec![AbilityExpr::Replacement(Box::new(ReplacementAbility {
            id: Some(AbilityId::new("printed_replacement").expect("ability id")),
            name: None,
            text: None,
            applies_to: lorcana_core::expression::values::ConditionExpr::All(Vec::new()),
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(3)),
                bind: None,
            },
            duration: Duration::IndefiniteWhileSourceInPlay,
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
            name: None,
            text: None,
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
                amount: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(
                    CardQuery {
                        keyword: None,
                        zone: Zone::Discard,
                        owner: PlayerRef::You,
                        card_type: KindFilter::Any,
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
                    },
                ))))),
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
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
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
        vec![gain_lore_trigger(
            "challenged_lore",
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Defender,
            },
        )],
    );
    let self_banisher = character(
        "self-banisher-fleeting",
        "Self Banisher",
        "Fleeting",
        1,
        [2, 2, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("flee").expect("ability id")),
            trigger: TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Defender,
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
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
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
        replacer,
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
        f.replacer.clone(),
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

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");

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
    assert_eq!(record.purpose, PaymentPurpose::PlayCard);

    // The payment committed before the card entered play (CR 4.3.2.4).
    let events: Vec<_> = machine.state().event_log.iter().map(|event| event.kind).collect();
    let payment_index =
        events.iter().position(|kind| *kind == EventKind::PaymentApplied).expect("payment event");
    let played_index =
        events.iter().position(|kind| *kind == EventKind::PlayedCard).expect("play event");
    assert!(payment_index < played_index, "costs are paid before the card enters play");
}

#[test]
fn bodyguard_played_without_exerted_entry_enters_ready() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bodyguard.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play Bodyguard ready");

    let object = machine.state().object_for_instance(card).expect("played object");
    let played = machine.state().objects.get(&object).expect("object");
    assert!(played.ready, "declining Bodyguard's optional exerted entry enters ready");
    assert!(played.drying, "the ordinary drying rule still applies");
}

#[test]
fn exerted_entry_without_bodyguard_is_rejected() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let before = machine.state().clone();

    let rejected = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: true,
    }));

    assert!(matches!(
        rejected.kind,
        RejectionKind::ExertedEntryRequiresBodyguard { card: rejected_card }
            if rejected_card == card
    ));
    assert_eq!(*machine.state(), before, "the rejected play committed nothing");
}

#[test]
fn an_unaffordable_play_is_rejected_without_losing_resources() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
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

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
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
    assert_eq!(record.purpose, PaymentPurpose::ActivateAbility);
    assert_eq!(record.paid_ink_cards.len(), 1);
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the effect resolved after paying");
}

#[test]
fn f10_printed_replacement_rewrites_an_effect_after_its_card_is_played() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    // Regression: F-10. Playing the definition instantiates its printed
    // replacement, which then rewrites a later proposed effect.
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.replacer.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    assert_eq!(machine.state().replacements.len(), 1);

    let (_, pinger) = arrange_in_play(&mut machine, p1, &f.pinger);
    machine
        .submit(TurnCommand::ActivateAbility {
            object: pinger,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        3,
        "the printed replacement rewrote 1 lore to 3"
    );
    assert!(machine.state().replacements.is_empty(), "the node-scoped replacement was consumed");
}

#[test]
fn f10_printed_replacement_ends_when_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    // Regression: F-10. A printed replacement is bound to its source's
    // in-play lifetime and cannot affect events after that lifetime ends.
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &f.replacer.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    assert_eq!(machine.state().replacements.len(), 1);
    let source = machine.state().object_for_instance(card).expect("replacement source");
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("remove replacement source");
    assert!(machine.state().replacements.is_empty());

    let (_, pinger) = arrange_in_play(&mut machine, p1, &f.pinger);
    machine
        .submit(TurnCommand::ActivateAbility {
            object: pinger,
            ability: AbilityId::new("ping").expect("ability id"),
        })
        .expect("activate");

    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the original effect is unchanged");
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
                name: None,
                text: None,
                cost: CostExpr::Ink(ValueExpr::Fixed(1)),
                usage_policy: UsagePolicy::Unlimited,
                effect: EffectExpr::MoveCards {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            keyword: None,
                            zone: Zone::Hand,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Any,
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
                        },
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::default(),
                        visibility: SelectionVisibility::default(),
                        distinct_by: Distinctness::default(),
                    }),
                    destination: Zone::Play,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::CardOwner,
                    enter_exerted: false,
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
    assert_eq!(record.purpose, PaymentPurpose::ActivateAbility);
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
                    keyword: None,
                    zone: Zone::Hand,
                    owner: PlayerRef::You,
                    card_type: KindFilter::Any,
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
        .submit(TurnCommand::PlayCard {
            card,
            option: Some(1),
            shift_target: None,
            enter_exerted: false,
        })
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
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().exert_object(stack).expect("exert");
    machine.state_mut().objects.get_mut(&stack).expect("object").damage = 1;

    // Shift the grown hero over the young one.
    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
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
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = true;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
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
        .submit(TurnCommand::PlayCard {
            card: young,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play young hero");
    let stack = machine.state().object_for_instance(young).expect("young hero object");
    // The just-played target is drying; make it dry as if a turn passed.
    machine.state_mut().objects.get_mut(&stack).expect("object").drying = false;

    let grown = deal_to_hand(&mut machine, p1, &f.grown_hero.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: grown,
            option: Some(1),
            shift_target: Some(stack),
            enter_exerted: false,
        })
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
fn defender_side_challenge_triggers_do_not_fire_for_the_challenger() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.challenger_trigger);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.bully);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        0,
        "the defender-only trigger did not fire"
    );
    assert_eq!(machine.state().objects.get(&defender).expect("object").damage, 2);
}

#[test]
fn defender_side_challenge_triggers_can_reference_the_challenging_player() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let mut defender_definition = f.weakling.clone();
    defender_definition.id =
        CardDefinitionId::from_full_name("Challenging Player Watcher").expect("card id");
    defender_definition.name =
        CardName { name: "Challenging Player Watcher".to_string(), also_named: vec![] };
    defender_definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new("challenging_player_discards").expect("ability id")),
        trigger: TriggerExpr::ChallengeDeclared {
            participation: ChallengeDeclarationParticipation::Defender,
        },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::Discard {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
                    owner: PlayerRef::Any,
                    card_type: KindFilter::Any,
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
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::TriggeringPlayer,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))];
    machine.state_mut().add_definition(defender_definition.clone());
    let chosen = deal_to_hand(&mut machine, p1, &f.filler.id, 1).remove(0);
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, defender) = arrange_in_play(&mut machine, p2, &defender_definition);
    machine.state_mut().exert_object(defender).expect("exert defender");

    machine.submit(TurnCommand::Challenge { challenger, defender }).expect("challenge");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    let pending = machine.pending_choice().expect("discard choice");
    assert_eq!(pending.chooser, p1, "the challenging player chooses");
    machine.submit_cards(&[chosen]).expect("discard chosen card");

    assert!(
        machine.state().zones.cards_in_zone(Zone::Discard, p1).expect("discard").contains(&chosen),
        "the challenging player's chosen card was discarded"
    );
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
    let banish_position = events
        .iter()
        .position(|kind| {
            *kind == EventKind::Banished || *kind == EventKind::CharacterBanishedInChallenge
        })
        .expect("banish event");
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
            trigger: TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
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
// General banishment triggers and post-zone card references
// ----------------------------------------------------------------------

/// A triggered ability returning the triggering banished card from the
/// discard to its owner's hand.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn return_triggering_card_trigger(id: &str, trigger: TriggerExpr) -> AbilityExpr {
    AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: Some(AbilityId::new(id).expect("ability id")),
        trigger,
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        resolution_condition: None,
        guard: None,
        effect: EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::TriggeringCard,
            expected_zone: Some(Zone::Discard),
            destination: Zone::Hand,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            reveal: false,
            enter_exerted: false,
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    }))
}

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
        .event_log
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

// ----------------------------------------------------------------------
// Generated rule modifiers
// ----------------------------------------------------------------------

/// An action applying a this-turn quest prevention to one chosen character.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn quest_prevention_action() -> CardDefinition {
    action(
        "quest-denying",
        "Quest Denying",
        1,
        false,
        vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: play_query(PlayerRef::Any),
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(BindingId::new("chosen").expect("binding")),
                characteristic: lorcana_core::expression::effects::ModifierCharacteristic::CanQuest,
                amount: lorcana_core::expression::effects::ValueTiming::Resolved(Box::new(
                    ValueExpr::Fixed(0),
                )),
                operation: lorcana_core::expression::effects::ModifierOperation::Set,
                duration: Duration::ThisTurn,
            },
        ])],
    )
}

#[test]
fn apply_modifier_creates_a_typed_quest_prevention_checked_at_quest_declaration() {
    let (p1, _p2) = player_ids();
    let denial = quest_prevention_action();
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(denial.clone());
    let (target_card, target) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.bully);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let action_card = deal_to_hand(&mut machine, p1, &denial.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play denial");
    machine.submit_cards(&[target_card]).expect("choose target");
    assert_eq!(machine.state().rule_modifiers.len(), 1, "the typed rule modifier was stored");

    let rejected = rejection(machine.submit(TurnCommand::Quest { object: target }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the prevented character cannot quest, got {:?}",
        rejected.kind
    );
    machine.submit(TurnCommand::Quest { object: unaffected }).expect("unaffected character quests");
}

#[test]
fn a_generated_challenge_prevention_is_checked_at_challenge_declaration() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, prevented) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, defender) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    machine
        .state_mut()
        .add_rule_modifier(prevented, Permission::Challenge, None, Duration::ThisTurn, None)
        .expect("add challenge prevention");

    let rejected =
        rejection(machine.submit(TurnCommand::Challenge { challenger: prevented, defender }));
    assert!(
        matches!(rejected.kind, RejectionKind::CharacterNotAvailable { .. }),
        "the prevented character cannot challenge, got {:?}",
        rejected.kind
    );
    machine
        .submit(TurnCommand::Challenge { challenger: unaffected, defender })
        .expect("unaffected character challenges");
}

#[test]
fn a_generated_ready_prevention_skips_only_the_configured_ready_step() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, prevented) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, unaffected) = arrange_in_play(&mut machine, p1, &f.quester);
    machine.state_mut().exert_object(prevented).expect("exert prevented");
    machine.state_mut().exert_object(unaffected).expect("exert unaffected");
    machine
        .state_mut()
        .add_rule_modifier(
            prevented,
            Permission::Ready,
            None,
            Duration::DuringNextTurnOfTargetController,
            None,
        )
        .expect("add ready prevention");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end first turn");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end second turn");

    assert!(
        !machine.state().objects.get(&prevented).expect("prevented").ready,
        "the prevented object stayed exerted through its controller's next ready step"
    );
    assert!(
        machine.state().objects.get(&unaffected).expect("unaffected").ready,
        "an unaffected object readied normally"
    );
}

// ----------------------------------------------------------------------
// Relational challenge prevention
// ----------------------------------------------------------------------

/// A Captain Hook-style static: low-cost characters cannot challenge this
/// character, while other targets remain legal.
fn self_protecting_character(id: &str, challenger_cost_ceiling: u8) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let mut challenger_query = play_query(PlayerRef::Any);
    challenger_query.cost =
        Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: challenger_cost_ceiling });
    character(
        id,
        "Protected Pirate",
        "Test",
        4,
        [3, 5, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::PreventChallenge {
                challenger: Box::new(challenger_query),
                protected: StaticTarget::Source,
            },
        }))],
    )
}

/// A Gantu-style static: low-cost characters cannot challenge the source
/// controller's characters.
fn team_protecting_character(id: &str, challenger_cost_ceiling: u8) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let mut challenger_query = play_query(PlayerRef::Any);
    challenger_query.cost =
        Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: challenger_cost_ceiling });
    character(
        id,
        "Team Protector",
        "Test",
        5,
        [4, 6, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::PreventChallenge {
                challenger: Box::new(challenger_query),
                protected: StaticTarget::Query(Box::new(play_query(PlayerRef::You))),
            },
        }))],
    )
}

#[test]
fn a_low_cost_challenger_cannot_target_the_protected_source_but_can_challenge_elsewhere() {
    let (p1, p2) = player_ids();
    let protector = self_protecting_character("self-protector", 3);
    let high_cost =
        character("high-cost-challenger", "High Cost", "Challenger", 4, [3, 4, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(protector.clone());
    machine.state_mut().add_definition(high_cost.clone());
    let (_, low_cost) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, high_cost_id) = arrange_in_play(&mut machine, p1, &high_cost);
    let (_, protected) = arrange_in_play(&mut machine, p2, &protector);
    let (_, unprotected) = arrange_in_play(&mut machine, p2, &f.weakling);
    machine.state_mut().exert_object(protected).expect("exert protected");
    machine.state_mut().exert_object(unprotected).expect("exert unprotected");

    let rejected = rejection(
        machine.submit(TurnCommand::Challenge { challenger: low_cost, defender: protected }),
    );
    assert!(
        matches!(rejected.kind, RejectionKind::IllegalTarget { .. }),
        "the protected target rejects the low-cost challenger, got {:?}",
        rejected.kind
    );
    machine
        .submit(TurnCommand::Challenge { challenger: low_cost, defender: unprotected })
        .expect("the same challenger can choose an unprotected target");
    machine
        .submit(TurnCommand::Challenge { challenger: high_cost_id, defender: protected })
        .expect("a challenger above the printed-cost ceiling is not prevented");
}

#[test]
fn relational_protection_uses_the_source_controller_scope() {
    let (p1, p2) = player_ids();
    let protector = team_protecting_character("team-protector", 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(protector.clone());
    let (_, challenger) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, protected) = arrange_in_play(&mut machine, p2, &f.weakling);
    let (_, outside_scope) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, source) = arrange_in_play(&mut machine, p2, &protector);

    assert!(
        machine
            .state()
            .relational_challenge_prevention_applies(challenger, protected)
            .expect("evaluate protected pair"),
        "the source controller's character is protected"
    );
    assert!(
        !machine
            .state()
            .relational_challenge_prevention_applies(challenger, outside_scope)
            .expect("evaluate out-of-scope pair"),
        "a character outside the source controller's scope is not protected by the query"
    );
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p2, Visibility::FaceUp)
        .expect("remove the source");
    assert!(
        !machine
            .state()
            .relational_challenge_prevention_applies(challenger, protected)
            .expect("evaluate after source leaves"),
        "the relational limiter ends when its source leaves play"
    );
}

// ----------------------------------------------------------------------
// Runtime-created payment reductions
// ----------------------------------------------------------------------

fn character_reduction_action(id: &str) -> CardDefinition {
    action(
        id,
        "Character Discount",
        1,
        false,
        vec![EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(1)),
            kind: Some(KindFilter::Character),
            duration: Duration::ThisTurn,
        }],
    )
}

#[test]
fn a_runtime_payment_reduction_waits_for_a_matching_play_and_is_consumed_without_rewriting_cost() {
    let (p1, _p2) = player_ids();
    let reduction = character_reduction_action("create-character-reduction");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(reduction.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let reduction_card = deal_to_hand(&mut machine, p1, &reduction.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: reduction_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the reduction action");
    assert_eq!(machine.state().payment_modifiers.len(), 1, "the modifier was created");

    let action_card = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: action_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("a noncharacter play still works");
    assert_eq!(
        machine.state().payment_modifiers.len(),
        1,
        "the nonmatching play did not consume it"
    );
    machine.submit_optional(OptionalAnswer::Declined).expect("decline tale");

    let character_card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: character_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the matching character plays at a reduced amount");
    assert!(
        machine.state().payment_modifiers.is_empty(),
        "the matching play consumed the modifier"
    );
    assert_eq!(f.bully.cost, 2, "the fixture's printed cost is unchanged input data");
    let payment = machine.state().payment_history.last().expect("payment record");
    assert_eq!(
        payment.consumed_modifiers.len(),
        1,
        "payment provenance names the consumed modifier"
    );
}

// ----------------------------------------------------------------------
// Effect-initiated plays
// ----------------------------------------------------------------------

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn free_character_play_action(id: &str) -> CardDefinition {
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    query.cost = Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 3 });
    action(
        id,
        "Free Character Play",
        1,
        false,
        vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query,
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosenplay").expect("binding"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(BindingId::new("chosenplay").expect("binding")),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions: EffectPlayRestrictions::default(),
            },
        ],
    )
}

#[test]
fn an_effect_can_play_a_selected_character_for_free_without_rewriting_its_cost() {
    let (p1, _p2) = player_ids();
    let source = free_character_play_action("free-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    let object = machine.state().object_for_instance(target).expect("character entered play");
    assert!(machine.state().objects.get(&object).expect("object").drying);
    assert_eq!(f.bully.cost, 2, "printed cost remains independent of free payment");
    assert_eq!(
        machine.state().payment_history.len(),
        2,
        "the source play and free nested play each have payment provenance"
    );
    let free_payment = machine.state().payment_history.last().expect("free payment");
    assert_eq!(free_payment.purpose, PaymentPurpose::AlternateCost);
    assert_eq!(free_payment.paid_ink_cards.len(), 0, "free play paid no ink");
    let play_event = machine
        .state()
        .event_log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn normal_character_play_action(id: &str) -> CardDefinition {
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    action(
        id,
        "Normal Character Play",
        1,
        false,
        vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query,
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosenplay").expect("binding"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(BindingId::new("chosenplay").expect("binding")),
                player: PlayerRef::You,
                cost: EffectPlayCost::Normal,
                restrictions: EffectPlayRestrictions::default(),
            },
        ],
    )
}

#[test]
fn an_effect_initiated_play_pays_its_normal_cost_with_play_provenance() {
    let (p1, _p2) = player_ids();
    let source = normal_character_play_action("normal-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    assert_eq!(
        machine.state().payment_history.len(),
        2,
        "the source play and nested play each have payment provenance"
    );
    let nested = machine.state().payment_history.last().expect("nested payment");
    assert_eq!(
        nested.purpose,
        PaymentPurpose::PlayCard,
        "the nested play pays a normal play cost, not an alternate cost"
    );
    assert_eq!(nested.source_instance, Some(target), "provenance names the played card");
    assert_eq!(nested.declared_ink, 2, "the printed cost is declared unchanged");
    assert_eq!(nested.quoted_ink, 2, "no reduction applies");
    assert_eq!(nested.paid_ink_cards.len(), 2, "the nested play exerted real ink");
    let play_event = machine
        .state()
        .event_log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
}

#[test]
fn a_runtime_reduction_is_consumed_by_an_effect_initiated_normal_play() {
    let (p1, _p2) = player_ids();
    let reduction = character_reduction_action("create-character-reduction");
    let source = normal_character_play_action("normal-character-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(reduction.clone());
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let reduction_card = deal_to_hand(&mut machine, p1, &reduction.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: reduction_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the reduction action");
    assert_eq!(machine.state().payment_modifiers.len(), 1, "the modifier was created");

    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    let nested = machine.state().payment_history.last().expect("nested payment");
    assert_eq!(nested.declared_ink, 2, "the printed cost is declared unchanged");
    assert_eq!(nested.quoted_ink, 1, "the runtime reduction applied to the nested play");
    assert_eq!(nested.consumed_modifiers.len(), 1, "the nested play consumed the runtime modifier");
    assert_eq!(nested.paid_ink_cards.len(), 1, "only the reduced amount was exerted");
    assert!(machine.state().payment_modifiers.is_empty(), "the modifier was consumed");
}

#[test]
fn an_effect_initiated_play_queues_play_triggers() {
    let (p1, _p2) = player_ids();
    let watcher =
        play_kind_watcher("watcher-effect-play", KindFilter::Character, PlayerRef::You, 2);
    let source = free_character_play_action("free-character-play-trigger");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(source.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the character");

    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        0,
        "the trigger waits in the bag instead of resolving inline"
    );
    machine
        .submit_bag_ability(pending_bag_entry(&machine))
        .expect("the effect-initiated play queued the play trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        2,
        "the watcher resolved for the effect-initiated play"
    );
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn optional_free_play_action(id: &str) -> CardDefinition {
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    action(
        id,
        "Optional Free Play",
        1,
        false,
        vec![EffectExpr::Optional {
            effect: Box::new(EffectExpr::Sequence(vec![
                EffectExpr::Select {
                    selection: Box::new(CardSelection {
                        query,
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::Controller,
                        visibility: SelectionVisibility::Public,
                        distinct_by: Distinctness::CardInstance,
                    }),
                    bind: BindingId::new("chosenplay").expect("binding"),
                },
                EffectExpr::PlayCards {
                    cards: ReferenceExpr::Binding(BindingId::new("chosenplay").expect("binding")),
                    player: PlayerRef::You,
                    cost: EffectPlayCost::Free,
                    restrictions: EffectPlayRestrictions::default(),
                },
            ])),
            bind_outcome: Some(BindingId::new("outcome").expect("binding")),
        }],
    )
}

#[test]
fn declining_an_optional_effect_play_leaves_no_payment_or_zone_trace() {
    let (p1, _p2) = player_ids();
    let source = optional_free_play_action("optional-free-play");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_optional(OptionalAnswer::Declined).expect("decline the optional play");

    assert_eq!(
        machine.state().payment_history.len(),
        1,
        "only the source play has payment provenance"
    );
    assert!(
        machine.state().object_for_instance(target).is_none(),
        "the declined candidate never entered play"
    );
    let location = machine
        .state()
        .instances
        .get(&target)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the candidate stayed in hand");
}

#[test]
fn an_unpayable_effect_initiated_normal_play_fails_loudly_without_partial_state() {
    let (p1, _p2) = player_ids();
    let source = normal_character_play_action("normal-character-play-unpayable");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    // The source action's cost leaves one ink short of the nested play's cost.
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    let outcome = machine.submit_cards(&[target]);

    assert!(outcome.is_err(), "an unpayable nested play must fail loudly: {outcome:?}");
    assert_eq!(
        machine.state().payment_history.len(),
        1,
        "the failed nested play left no payment record"
    );
    assert!(
        machine.state().object_for_instance(target).is_none(),
        "the unpayable candidate never entered play"
    );
    let location = machine
        .state()
        .instances
        .get(&target)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the candidate stayed in hand");
}

// ----------------------------------------------------------------------
// Typed effect-play restrictions (Genie / Just in Time shapes)
// ----------------------------------------------------------------------

/// A play effect whose selection is unfiltered: the play seam's typed
/// restrictions, not the selection, decide which candidates are legal.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn restricted_free_play_action(
    id: &str,
    name: &str,
    restrictions: EffectPlayRestrictions,
) -> CardDefinition {
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    query.card_type = KindFilter::Any;
    action(
        id,
        name,
        1,
        false,
        vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query,
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosenplay").expect("binding"),
            },
            EffectExpr::PlayCards {
                cards: ReferenceExpr::Binding(BindingId::new("chosenplay").expect("binding")),
                player: PlayerRef::You,
                cost: EffectPlayCost::Free,
                restrictions,
            },
        ],
    )
}

#[test]
fn genie_shaped_restrictions_play_a_legal_action_for_free() {
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "genie-action-play",
        "Genie Action Play",
        EffectPlayRestrictions {
            kind: Some(KindFilter::Action),
            printed_cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 5 }),
            ..EffectPlayRestrictions::default()
        },
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[target]).expect("choose the action");

    let object = machine.state().object_for_instance(target).expect("action entered play");
    assert!(machine.state().objects.contains_key(&object), "the action resolved in play");
    let nested = machine.state().payment_history.last().expect("nested payment");
    assert_eq!(nested.paid_ink_cards.len(), 0, "the restricted play was free");
    let play_event = machine
        .state()
        .event_log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::PlayedCard && event.affected_cards == vec![target])
        .expect("play event");
    assert_eq!(play_event.cause, EventCause::Ability, "the play is effect-initiated");
}

#[test]
fn a_candidate_violating_the_kind_restriction_is_refused_without_partial_state() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "character-only-play",
        "Character Only Play",
        EffectPlayRestrictions {
            kind: Some(KindFilter::Character),
            ..EffectPlayRestrictions::default()
        },
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let candidate = deal_to_hand(&mut machine, p1, &f.tale.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match machine.submit_cards(&[candidate]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation { card, reason })) => {
            assert_eq!(card, candidate, "the refusal names the illegal candidate");
            assert_eq!(reason, "card kind filter");
        }
        other => panic!("expected a play-restriction violation, got {other:?}"),
    }
    let location = machine
        .state()
        .instances
        .get(&candidate)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the refused candidate stayed in hand");
    assert_eq!(
        machine.state().payment_history.len(),
        1,
        "the refused candidate left no payment record"
    );
}

#[test]
fn a_printed_cost_bound_refuses_an_expensive_candidate_even_when_played_free() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "cheap-only-play",
        "Cheap Only Play",
        EffectPlayRestrictions {
            printed_cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 3 }),
            ..EffectPlayRestrictions::default()
        },
    );
    let costly = character("colossus-pricey", "Colossus", "Pricey", 6, [4, 7, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(costly.clone());
    inkwell(&mut machine, p1, &f.filler.id, 3);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let candidate = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match machine.submit_cards(&[candidate]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation {
            reason, ..
        })) => {
            assert_eq!(reason, "printed-cost bound");
        }
        other => panic!("expected a printed-cost violation, got {other:?}"),
    }
    let location = machine
        .state()
        .instances
        .get(&candidate)
        .and_then(|instance| instance.location)
        .expect("the candidate still has a location");
    assert_eq!(location.zone, Zone::Hand, "the refused candidate stayed in hand");
    assert!(
        machine.state().object_for_instance(candidate).is_none(),
        "the cost-6 card never entered play, free or otherwise"
    );
}

#[test]
fn a_classification_restriction_refuses_a_candidate_without_it() {
    use lorcana_core::resolution::ResolutionError;
    use lorcana_core::schema::Classification;
    use lorcana_core::turn::TurnError;
    let (p1, _p2) = player_ids();
    let source = restricted_free_play_action(
        "pirate-only-play",
        "Pirate Only Play",
        EffectPlayRestrictions {
            classifications: Some(vec![Classification::from_unchecked("Pirate".to_owned())]),
            ..EffectPlayRestrictions::default()
        },
    );
    let mut pirate = character("corsair-pirate", "Corsair", "Wave", 3, [2, 4, 1], vec![]);
    pirate.classifications = vec![Classification::from_unchecked("Pirate".to_owned())];
    let (mut accepting, f) = machine();
    accepting.state_mut().add_definition(source.clone());
    accepting.state_mut().add_definition(pirate.clone());
    inkwell(&mut accepting, p1, &f.filler.id, 4);
    let source_card = deal_to_hand(&mut accepting, p1, &source.id, 1).remove(0);
    let legal = deal_to_hand(&mut accepting, p1, &pirate.id, 1).remove(0);
    accepting
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    accepting.submit_cards(&[legal]).expect("the pirate matches the classification restriction");
    assert!(
        accepting.state().object_for_instance(legal).is_some(),
        "the classified candidate entered play"
    );

    let (mut refusing, f) = machine();
    refusing.state_mut().add_definition(source.clone());
    inkwell(&mut refusing, p1, &f.filler.id, 4);
    let source_card = deal_to_hand(&mut refusing, p1, &source.id, 1).remove(0);
    let illegal = deal_to_hand(&mut refusing, p1, &f.bully.id, 1).remove(0);
    refusing
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    match refusing.submit_cards(&[illegal]) {
        Err(TurnError::Resolution(ResolutionError::PlayRestrictionViolation {
            reason, ..
        })) => {
            assert_eq!(reason, "required classification");
        }
        other => panic!("expected a classification violation, got {other:?}"),
    }
    assert!(
        refusing.state().object_for_instance(illegal).is_none(),
        "the unclassified candidate never entered play"
    );
}

// ----------------------------------------------------------------------
// Inkwell movement facedown and exerted (CR 7.5.6)
// ----------------------------------------------------------------------

/// A Gramma-Tala/Let-It-Go-shaped movement: a chosen character in play goes
/// to its owner's inkwell facedown and exerted.
fn exerted_inkwell_move_action(id: &str) -> CardDefinition {
    let query = play_query(PlayerRef::You);
    action(
        id,
        "Inkwell Move",
        1,
        false,
        vec![EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query,
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }),
            destination: Zone::Inkwell,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: true,
            bind: None,
        }],
    )
}

#[test]
fn moving_a_character_into_the_inkwell_enters_it_facedown_and_exerted() {
    let (p1, _p2) = player_ids();
    let source = exerted_inkwell_move_action("exerted-inkwell-move");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.quester);
    let quester_card = machine
        .state()
        .objects
        .get(&object)
        .and_then(lorcana_core::state::Object::top_instance)
        .expect("quester card");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[quester_card]).expect("choose the character");

    let location = machine
        .state()
        .instances
        .get(&quester_card)
        .and_then(|instance| instance.location)
        .expect("the moved card has a location");
    assert_eq!(location.zone, Zone::Inkwell, "the card entered the inkwell");
    assert_eq!(location.owner, p1, "the card entered its owner's inkwell");
    assert_eq!(
        machine.state().instances.get(&quester_card).expect("instance").visibility,
        Visibility::FaceDown,
        "moved ink stays facedown even from its owner"
    );
    assert!(machine.state().exerted_ink.contains(&quester_card), "the moved ink entered exerted");
    let ready = machine.state().ready_ink_cards(p1).expect("ready ink").count();
    assert_eq!(ready, 1, "only the untouched ink is ready; the moved ink cannot pay");
}

#[test]
fn moved_exerted_ink_cannot_pay_until_legally_readied() {
    let (p1, p2) = player_ids();
    let source = exerted_inkwell_move_action("exerted-inkwell-move-pay");
    let costly = action("expensive-tome", "Expensive Tome", 2, false, vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(costly.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let (_, object) = arrange_in_play(&mut machine, p1, &f.quester);
    let quester_card = machine
        .state()
        .objects
        .get(&object)
        .and_then(lorcana_core::state::Object::top_instance)
        .expect("quester card");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    let costly_card = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    machine.submit_cards(&[quester_card]).expect("choose the character");

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card: costly_card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
    match rejection.kind {
        RejectionKind::UnpayableCost { .. } => {}
        other => panic!("expected an unpayable cost, got {other:?}"),
    }

    // The next ready step legally readies the moved ink.
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");
    assert!(
        !machine.state().exerted_ink.contains(&quester_card),
        "the ready step readied the moved ink"
    );
    let costly_card = deal_to_hand(&mut machine, p1, &costly.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: costly_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("the readied ink can pay");
}

// ----------------------------------------------------------------------
// Owner-relative shuffle destinations (CR 1.4.3, CR 7.2)
// ----------------------------------------------------------------------

/// A Magic-Broom-shaped effect: take a card from any discard into "its
/// player's deck", then shuffle that deck by bound-card owners.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn broom_shuffle_action(id: &str) -> CardDefinition {
    action(
        id,
        "Broom Shuffle",
        1,
        false,
        vec![
            EffectExpr::Search {
                from: RevealSource::Zone { zone: Zone::Discard, owner: PlayerRef::Opponent },
                query: Box::new(CardQuery {
                    keyword: None,
                    zone: Zone::Discard,
                    owner: PlayerRef::Opponent,
                    card_type: KindFilter::Any,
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
                }),
                quantity: Quantity::Exactly(1),
                reveal: false,
                destination: Zone::Deck,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                enter_exerted: false,
                bind: Some(BindingId::new("shuffled").expect("binding")),
            },
            EffectExpr::Shuffle {
                zone: Zone::Deck,
                owner: ShuffleScope::BoundCardOwners(BindingId::new("shuffled").expect("binding")),
            },
        ],
    )
}

#[expect(clippy::expect_used, reason = "test helper; failures stay loud by design")]
fn deck_cards(machine: &TurnMachine, player: PlayerId) -> Vec<CardInstanceId> {
    machine.state().zones.cards_in_zone(Zone::Deck, player).expect("deck").to_vec()
}

#[expect(clippy::expect_used, reason = "scenario runner; failures stay loud by design")]
fn run_broom_scenario(
    p1: PlayerId,
    p2: PlayerId,
    source: &CardDefinition,
) -> (Vec<CardInstanceId>, Vec<CardInstanceId>, usize) {
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    // An opponent-owned card sits in the discard.
    let stray = machine.state_mut().create_instance(f.filler.id.clone(), p2).expect("create");
    machine
        .state_mut()
        .place_card(stray, Zone::Discard, p2, Visibility::FaceUp, None)
        .expect("place in discard");
    let p2_deck_before = deck_cards(&machine, p2);

    inkwell(&mut machine, p1, &f.filler.id, 2);
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");
    if machine.pending_choice().is_some() {
        machine.submit_cards(&[stray]).expect("choose the discard card");
    }

    let location = machine
        .state()
        .instances
        .get(&stray)
        .and_then(|instance| instance.location)
        .expect("the moved card has a location");
    assert_eq!(
        (location.zone, location.owner),
        (Zone::Deck, p2),
        "the moved card entered its owner's deck, not the controller's"
    );
    let shuffles: Vec<_> = machine
        .state()
        .event_log
        .iter()
        .filter(|event| event.kind == EventKind::DeckShuffled)
        .collect();
    assert_eq!(shuffles.len(), 1, "exactly one shuffle was recorded");
    assert_eq!(
        shuffles[0].affected_players,
        vec![p2],
        "the shuffle provenance names the deck's owner"
    );

    (deck_cards(&machine, p1), deck_cards(&machine, p2), p2_deck_before.len())
}

#[test]
fn a_moved_card_shuffles_into_its_owners_deck_with_deterministic_provenance() {
    let (p1, p2) = player_ids();
    let source = broom_shuffle_action("broom-shuffle");

    let (p1_deck_a, p2_deck_a, before_len) = run_broom_scenario(p1, p2, &source);
    let (p1_deck_b, p2_deck_b, _) = run_broom_scenario(p1, p2, &source);

    assert_eq!(p2_deck_a, p2_deck_b, "the same commands shuffle to the same deck order");
    assert_eq!(p1_deck_a, p1_deck_b, "the controller's deck order is stable too");
    assert_eq!(p2_deck_a.len(), before_len + 1, "the moved card joined the owner's deck");
}

// ----------------------------------------------------------------------
// Reveal provenance and private looks (CR 1.9)
// ----------------------------------------------------------------------

/// A One-Jump-Ahead-shaped private look: look at the top card of your deck
/// and move it into your inkwell facedown and exerted.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn look_to_inkwell_action(id: &str) -> CardDefinition {
    action(
        id,
        "Look To Inkwell",
        1,
        false,
        vec![
            EffectExpr::LookAt {
                from: RevealSource::TopOfDeck { count: 1, owner: PlayerRef::You },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::Controller,
                bind: BindingId::new("looked").expect("binding"),
            },
            EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::Binding(BindingId::new("looked").expect("binding")),
                expected_zone: Some(Zone::Deck),
                destination: Zone::Inkwell,
                placement: Placement::Top,
                destination_owner: DestinationOwner::EffectController,
                reveal: false,
                enter_exerted: true,
                bind: None,
            },
        ],
    )
}

#[test]
fn a_private_look_does_not_make_the_looked_cards_public() {
    let (p1, _p2) = player_ids();
    let source = look_to_inkwell_action("look-to-inkwell");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let top = deck_cards(&machine, p1).pop().expect("deck top");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    // The look bound the card, moved it to the inkwell exerted, and the
    // card was never made public along the way.
    let location = machine
        .state()
        .instances
        .get(&top)
        .and_then(|instance| instance.location)
        .expect("the looked card has a location");
    assert_eq!((location.zone, location.owner), (Zone::Inkwell, p1));
    assert_eq!(
        machine.state().instances.get(&top).expect("instance").visibility,
        Visibility::FaceDown,
        "a private look and a hidden move never publish the card"
    );
    assert!(
        machine.state().exerted_ink.contains(&top),
        "the looked card entered the inkwell exerted"
    );
    let reveals = machine
        .state()
        .event_log
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed)
        .count();
    assert_eq!(reveals, 0, "a private look records no reveal event");
}

#[test]
fn an_explicit_reveal_marks_the_cards_and_records_provenance() {
    let (p1, _p2) = player_ids();
    let source = action(
        "reveal-top",
        "Reveal Top",
        1,
        false,
        vec![EffectExpr::Reveal {
            from: RevealSource::TopOfDeck { count: 1, owner: PlayerRef::You },
            visibility: SelectionVisibility::Public,
            bind: None,
            per_player_bind: None,
        }],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let top = deck_cards(&machine, p1).pop().expect("deck top");
    let source_card = deal_to_hand(&mut machine, p1, &source.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: source_card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play the effect");

    assert_eq!(
        machine.state().instances.get(&top).expect("instance").visibility,
        Visibility::Revealed,
        "an explicit public reveal publishes the card"
    );
    let reveals: Vec<_> = machine
        .state()
        .event_log
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed)
        .collect();
    assert_eq!(reveals.len(), 1, "exactly one reveal event was recorded");
    assert_eq!(reveals[0].affected_cards, vec![top], "the reveal names the revealed card");
    assert_eq!(reveals[0].cause, EventCause::Ability);
}

// ----------------------------------------------------------------------
// Continuous and self-referential payment reductions
// ----------------------------------------------------------------------

fn broom_discount_source(id: &str) -> CardDefinition {
    use lorcana_core::expression::ability::{
        PaymentReductionTarget, StaticAbility, StaticModifier,
    };
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    query.classifications = Some(vec![Classification::from_unchecked("Broom".to_owned())]);
    character(
        id,
        "Broom Discount",
        "Test",
        4,
        [3, 4, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::PaymentReduction {
                target: PaymentReductionTarget::Cards(Box::new(query)),
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    )
}

fn self_discount_character(id: &str) -> CardDefinition {
    use lorcana_core::expression::ability::{
        PaymentReductionTarget, StaticAbility, StaticModifier,
    };
    use lorcana_core::expression::values::{ConditionExpr, Predicate};
    let mut gaston = play_query(PlayerRef::You);
    gaston.name = Some(NameFilter { name: "Gaston".to_owned(), mode: NameMatchMode::PrintedName });
    character(
        id,
        "Self Discount",
        "Test",
        2,
        [1, 3, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(gaston)))),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::PaymentReduction {
                target: PaymentReductionTarget::ThisCard,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    )
}

#[test]
fn a_continuous_payment_reduction_applies_to_matching_cards_and_ends_with_its_source() {
    let (p1, _p2) = player_ids();
    let source = broom_discount_source("broom-discount-source");
    let mut broom = character("test-broom", "Broom", "Test", 3, [2, 3, 1], vec![]);
    broom.classifications = vec![Classification::from_unchecked("Broom".to_owned())];
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(source.clone());
    machine.state_mut().add_definition(broom.clone());
    let (_, source_object) = arrange_in_play(&mut machine, p1, &source);
    let broom_card = deal_to_hand(&mut machine, p1, &broom.id, 1).remove(0);
    let other_card = deal_to_hand(&mut machine, p1, &f.bully.id, 1).remove(0);

    assert_eq!(machine.state().quoted_cost(p1, broom_card, &broom).expect("broom quote"), 2);
    assert_eq!(
        machine.state().quoted_cost(p1, other_card, &f.bully).expect("other quote"),
        2,
        "non-Broom cards do not receive the reduction"
    );
    machine
        .state_mut()
        .move_object(source_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves");
    assert_eq!(machine.state().quoted_cost(p1, broom_card, &broom).expect("broom quote"), 3);
}

#[test]
fn a_self_referential_payment_reduction_applies_only_to_its_own_card_while_condition_holds() {
    let (p1, _p2) = player_ids();
    let lefou = self_discount_character("lefou-like");
    let gaston = character("gaston-test", "Gaston", "Test", 3, [3, 3, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(lefou.clone());
    machine.state_mut().add_definition(gaston.clone());
    let lefou_card = deal_to_hand(&mut machine, p1, &lefou.id, 1).remove(0);
    let other_card = deal_to_hand(&mut machine, p1, &f.weakling.id, 1).remove(0);

    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("initial quote"), 2);
    let (_, gaston_object) = arrange_in_play(&mut machine, p1, &gaston);
    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("conditional quote"), 1);
    assert_eq!(
        machine.state().quoted_cost(p1, other_card, &f.weakling).expect("other quote"),
        1,
        "another card cannot use the self-referential reduction"
    );
    machine
        .state_mut()
        .move_object(gaston_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("gaston leaves");
    assert_eq!(machine.state().quoted_cost(p1, lefou_card, &lefou).expect("final quote"), 2);
}

// ----------------------------------------------------------------------
// Generated floating triggers
// ----------------------------------------------------------------------

#[test]
fn a_scoped_floating_quest_trigger_queues_each_matching_quest_and_ignores_opponents() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, source) = arrange_in_play(&mut machine, p1, &f.weakling);
    let (_, first) = arrange_in_play(&mut machine, p1, &f.quester);
    let (_, second) = arrange_in_play(&mut machine, p1, &f.bully);
    let (_, opposing) = arrange_in_play(&mut machine, p2, &f.quester);
    let trigger = TriggeredAbility {
        id: None,
        trigger: TriggerExpr::CharacterQuested { card: None, player: Some(PlayerRef::You) },
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(7)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    };
    machine
        .state_mut()
        .create_generated_effect(
            Some(source),
            p1,
            Duration::IndefiniteWhileSourceInPlay,
            Some(trigger),
            None,
        )
        .expect("create floating trigger");

    machine.submit(TurnCommand::Quest { object: first }).expect("first quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("first floating instance");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 9, "quest lore plus one trigger");
    machine.submit(TurnCommand::Quest { object: second }).expect("second quest");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("second floating instance");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        17,
        "each matching quest queues independently"
    );

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit(TurnCommand::Quest { object: opposing }).expect("opposing quest");
    assert!(
        machine.pending_choice().is_none(),
        "an opposing quest does not queue the controller-scoped trigger"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 17, "no floating trigger resolved");
}

#[test]
fn an_end_of_turn_generated_trigger_resolves_after_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, source) = arrange_in_play(&mut machine, p1, &f.weakling);
    let trigger = TriggeredAbility {
        id: None,
        trigger: TriggerExpr::EndOfTurn,
        triggers: Vec::new(),
        origin: None,
        name: None,
        text: None,
        condition: None,
        condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(7)),
            bind: None,
        },
        usage_policy: UsagePolicy::Unlimited,
    };
    let generated = machine
        .state_mut()
        .create_generated_effect(Some(source), p1, Duration::ThisTurn, Some(trigger), None)
        .expect("create delayed trigger");
    machine
        .state_mut()
        .move_object(source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve delayed trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 7);
    let lore_event = machine
        .state()
        .event_log
        .iter()
        .rev()
        .find(|event| event.kind == EventKind::LoreGained)
        .expect("lore event");
    assert_eq!(lore_event.effect, Some(generated), "the event carries generated-effect provenance");
}

// ----------------------------------------------------------------------
// Controller-aware next-turn durations
// ----------------------------------------------------------------------

#[test]
fn a_reckless_grant_during_the_targets_next_turn_is_inactive_now_active_next_turn_then_expires() {
    let (p1, p2) = player_ids();
    let (mut machine, f) = machine();
    let (_, target) = arrange_in_play(&mut machine, p2, &f.quester);
    machine
        .state_mut()
        .grant_keyword(
            target,
            Keyword::Reckless,
            None,
            Duration::DuringNextTurnOfTargetController,
            p1,
            None,
        )
        .expect("grant reckless");

    assert!(
        !machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword now"),
        "the grant is inactive during the creation turn"
    );
    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end creation turn");
    assert_eq!(machine.state().turn.active_player, p2);
    assert!(
        machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword next"),
        "the grant is active during the target controller's next turn"
    );
    let quest = rejection(machine.submit(TurnCommand::Quest { object: target }));
    assert!(
        matches!(quest.kind, RejectionKind::CharacterNotAvailable { .. }),
        "Reckless behavior applies during that turn, got {:?}",
        quest.kind
    );
    let (_, defender) = arrange_in_play(&mut machine, p1, &f.weakling);
    machine.state_mut().exert_object(defender).expect("exert defender");
    let blocked = rejection(machine.submit(TurnCommand::EndTurn { player: p2 }));
    assert!(
        matches!(blocked.kind, RejectionKind::RecklessChallengeRequired { .. }),
        "the granted keyword also creates Reckless challenge pressure, got {:?}",
        blocked.kind
    );
    machine.state_mut().exert_object(target).expect("remove the pressure");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end target turn");
    assert!(
        !machine.state().has_keyword(target, KeywordKind::Reckless).expect("keyword after"),
        "the grant expires after the target controller's next turn"
    );
}

// ----------------------------------------------------------------------
// Additional normal ink permission
// ----------------------------------------------------------------------

fn additional_ink_character(id: &str) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier};
    character(
        id,
        "Extra Ink Engineer",
        "Test",
        3,
        [2, 4, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::AdditionalInk { player: PlayerRef::You, amount: 1 },
        }))],
    )
}

#[test]
fn additional_ink_permission_counts_command_inking_without_resetting_for_replay_or_duplicates() {
    let (p1, _p2) = player_ids();
    let belle = additional_ink_character("additional-ink-source");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(belle.clone());
    let (_, first_source) = arrange_in_play(&mut machine, p1, &belle);
    let inked = deal_to_hand(&mut machine, p1, &f.filler.id, 4);

    machine.submit(TurnCommand::Ink { card: inked[0] }).expect("first normal ink");
    machine.submit(TurnCommand::Ink { card: inked[1] }).expect("additional normal ink");
    let third = rejection(machine.submit(TurnCommand::Ink { card: inked[2] }));
    assert!(
        matches!(third.kind, RejectionKind::AlreadyInkedThisTurn),
        "one copy grants exactly one additional ink, got {:?}",
        third.kind
    );

    machine
        .state_mut()
        .move_object(first_source, Zone::Discard, p1, Visibility::FaceUp)
        .expect("source leaves play");
    arrange_in_play(&mut machine, p1, &belle);
    let replayed = rejection(machine.submit(TurnCommand::Ink { card: inked[2] }));
    assert!(
        matches!(replayed.kind, RejectionKind::AlreadyInkedThisTurn),
        "replaying the source does not reset ink already used this turn, got {:?}",
        replayed.kind
    );

    arrange_in_play(&mut machine, p1, &belle);
    machine
        .submit(TurnCommand::Ink { card: inked[2] })
        .expect("two active copies add a second additional ink");
    let fourth = rejection(machine.submit(TurnCommand::Ink { card: inked[3] }));
    assert!(
        matches!(fourth.kind, RejectionKind::AlreadyInkedThisTurn),
        "duplicate copies do not grant unbounded ink, got {:?}",
        fourth.kind
    );
}

// ----------------------------------------------------------------------
// Applied modifiers versus continuous statics
// ----------------------------------------------------------------------

#[test]
fn an_applied_modifier_keeps_its_resolution_target_set_while_continuous_statics_include_later_entrants(
) {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let (p1, _p2) = player_ids();
    let continuous_source = character(
        "continuous-team-booster",
        "Team Booster",
        "Test",
        3,
        [2, 4, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(play_query(PlayerRef::You))),
                characteristic: lorcana_core::expression::effects::ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    );
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(continuous_source.clone());
    let (_, applied_target) = arrange_in_play(&mut machine, p1, &f.bully);
    machine
        .state_mut()
        .add_modifier(
            applied_target,
            Characteristic::Strength,
            ModifierOperation::Add,
            ValueExpr::Fixed(1),
            AmountTiming::ResolvedOnce,
            None,
            Duration::ThisTurn,
            ApplicationMode::AppliedAtResolution,
            None,
        )
        .expect("applied modifier");
    arrange_in_play(&mut machine, p1, &continuous_source);

    assert_eq!(
        machine
            .state()
            .effective_characteristic(applied_target, Characteristic::Strength)
            .expect("strength"),
        5,
        "the resolution-time target keeps its applied and continuous bonuses"
    );
    let (_, later) = arrange_in_play(&mut machine, p1, &f.weakling);
    assert_eq!(
        machine
            .state()
            .effective_characteristic(later, Characteristic::Strength)
            .expect("later strength"),
        3,
        "the later entrant receives the continuous static but not the resolution-captured modifier"
    );
    assert_eq!(machine.state().modifiers.len(), 1, "no new applied modifier was created");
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

    let rejection = rejection(machine.submit(TurnCommand::PlayCard {
        card,
        option: None,
        shift_target: None,
        enter_exerted: false,
    }));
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
            machine.state().event_log.iter().map(|event| event.kind).collect::<Vec<_>>(),
            machine.state().zones.cards_in_zone(Zone::Deck, p1).expect("deck").to_vec(),
            machine.state().lore.clone(),
        )
    };
    assert_eq!(run(11), run(11), "the same seed reproduces the whole turn cycle");
    assert_ne!(run(11).1, run(12).1, "a different seed changes the deck order");
}

// ----------------------------------------------------------------------
// Integration gate: the primitive families replay across turn boundaries
// ----------------------------------------------------------------------

#[expect(clippy::expect_used, reason = "scenario runner; failures stay loud by design")]
fn run_primitive_integration() -> (Vec<EventKind>, u32, Vec<bool>, usize) {
    let (p1, p2) = player_ids();
    let reduction = character_reduction_action("integration-reduction");
    let nested_play = normal_character_play_action("integration-nested-play");
    let watcher =
        play_kind_watcher("integration-watcher", KindFilter::Character, PlayerRef::You, 2);
    let inkwell_move = exerted_inkwell_move_action("integration-inkwell-move");
    let reveal = action(
        "integration-reveal",
        "Integration Reveal",
        1,
        false,
        vec![EffectExpr::Reveal {
            from: RevealSource::TopOfDeck { count: 1, owner: PlayerRef::You },
            visibility: SelectionVisibility::Public,
            bind: None,
            per_player_bind: None,
        }],
    );
    let (mut machine, f) = machine();
    for definition in [&reduction, &nested_play, &watcher, &inkwell_move, &reveal] {
        machine.state_mut().add_definition(definition.clone());
    }
    inkwell(&mut machine, p1, &f.filler.id, 5);
    arrange_in_play(&mut machine, p1, &watcher);
    let (_, discount) = arrange_in_play(&mut machine, p1, &f.bully);
    let (moved_card, _) = arrange_in_play(&mut machine, p1, &f.quester);
    let play = |machine: &mut TurnMachine, card| {
        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("integration play");
    };

    // A stored next-play reduction is consumed by an effect-initiated
    // normal play, which also queues the watcher's play trigger.
    let reduction_card = deal_to_hand(&mut machine, p1, &reduction.id, 1).remove(0);
    play(&mut machine, reduction_card);
    let nested_card = deal_to_hand(&mut machine, p1, &nested_play.id, 1).remove(0);
    let target = deal_to_hand(&mut machine, p1, &f.weakling.id, 1).remove(0);
    play(&mut machine, nested_card);
    machine.submit_cards(&[target]).expect("choose the character");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the trigger waits in the bag");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("the play trigger resolved");

    // A second, unconsumed reduction must expire at the turn boundary.
    let reduction_card = deal_to_hand(&mut machine, p1, &reduction.id, 1).remove(0);
    play(&mut machine, reduction_card);
    assert_eq!(machine.state().payment_modifiers.len(), 1);

    // An effect moves a character into the inkwell facedown and exerted,
    // and an explicit reveal publishes the deck top.
    let ink_move_card = deal_to_hand(&mut machine, p1, &inkwell_move.id, 1).remove(0);
    play(&mut machine, ink_move_card);
    machine.submit_cards(&[moved_card]).expect("choose the character to ink");
    let reveal_card = deal_to_hand(&mut machine, p1, &reveal.id, 1).remove(0);
    play(&mut machine, reveal_card);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");

    let event_kinds = machine.state().event_log.iter().map(|event| event.kind).collect::<Vec<_>>();
    let lore = machine.state().lore_of(p1).expect("lore");
    let ink_states: Vec<bool> = machine
        .state()
        .zones
        .cards_in_zone(Zone::Inkwell, p1)
        .expect("inkwell")
        .iter()
        .map(|card| machine.state().exerted_ink.contains(card))
        .collect();
    let reveals = machine
        .state()
        .event_log
        .iter()
        .filter(|event| event.kind == EventKind::CardRevealed)
        .count();
    // Invariants, not only replay equality: the discount source's continuous
    // static is still active, the moved ink readied at the boundary, the
    // unconsumed reduction expired, and exactly one reveal is recorded.
    assert_eq!(lore, 2, "the queued play trigger resolved for the effect-initiated play");
    assert!(
        !ink_states.contains(&true),
        "the ready step readied every ink card of the active player"
    );
    assert_eq!(machine.state().payment_modifiers.len(), 0, "ThisTurn reductions expire");
    assert_eq!(reveals, 1, "exactly one explicit reveal was recorded");
    assert!(
        machine.state().objects.contains_key(&discount),
        "the continuous static source stayed in play"
    );
    (event_kinds, lore, ink_states, reveals)
}

#[test]
fn primitive_families_replay_identically_across_turn_boundaries() {
    assert_eq!(
        run_primitive_integration(),
        run_primitive_integration(),
        "the same seed reproduces the whole primitive pipeline"
    );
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

// ----------------------------------------------------------------------
// Play-kind trigger predicates: whenever a player plays a card of a kind
// ----------------------------------------------------------------------

/// An item definition builder mirroring `character` and `action`.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn item(id: &str, name: &str, cost: u8) -> CardDefinition {
    CardDefinition {
        id: id.parse::<CardDefinitionId>().expect("valid id"),
        name: CardName { name: name.to_string(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
        cost,
        inkable: true,
        kind: CardKind::Item,
        classifications: vec![],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
    }
}

/// A character that gains `amount` lore when a card of `kind` is played
/// by the scoped player, mirroring "whenever you play a …" wording.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn play_kind_watcher(id: &str, kind: KindFilter, player: PlayerRef, amount: i32) -> CardDefinition {
    character(
        id,
        "Watcher",
        "Kind",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("play_kind_lore").expect("ability id")),
            trigger: TriggerExpr::CardPlayed { kind, player, filter: None },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(amount)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    )
}

#[test]
fn play_kind_triggers_queue_and_resolve_for_matching_plays() {
    let (p1, _p2) = player_ids();
    let cadet = character("cadet-plain", "Cadet", "Plain", 1, [2, 2, 1], vec![]);
    let trinket = item("trinket-plain", "Plain Trinket", 1);
    let trick = action("trick-quick", "Quick Trick", 1, false, vec![]);
    let melody = action("melody-plain", "Plain Melody", 1, true, vec![]);
    // Songs are actions (CR 5.4), so an action-scoped watcher also matches
    // a sung play; the song filter narrows to songs only.
    let cases: [(KindFilter, &CardDefinition); 5] = [
        (KindFilter::Character, &cadet),
        (KindFilter::Item, &trinket),
        (KindFilter::Action, &trick),
        (KindFilter::Action, &melody),
        (KindFilter::Song, &melody),
    ];
    for (kind, played) in cases {
        let watcher = play_kind_watcher("watcher-vigilant", kind, PlayerRef::You, 1);
        let (mut machine, f) = machine();
        machine.state_mut().add_definition(watcher.clone());
        machine.state_mut().add_definition(played.clone());
        arrange_in_play(&mut machine, p1, &watcher);
        inkwell(&mut machine, p1, &f.filler.id, 2);
        let card = deal_to_hand(&mut machine, p1, &played.id, 1).remove(0);

        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play");

        assert_eq!(
            machine.state().lore_of(p1).expect("lore"),
            0,
            "{kind:?}: the trigger waits in the bag instead of resolving inline"
        );
        machine.submit_bag_ability(pending_bag_entry(&machine)).unwrap_or_else(|error| {
            panic!("{kind:?}: the matching play queued a trigger: {error}")
        });
        assert_eq!(
            machine.state().lore_of(p1).expect("lore"),
            1,
            "{kind:?}: the trigger resolved through the bag"
        );
        assert!(
            machine.state().zones.bag_is_empty(p1).expect("bag"),
            "{kind:?}: exactly one trigger queued"
        );
    }
}

#[test]
fn play_kind_trigger_ignores_nonmatching_plays() {
    let (p1, _p2) = player_ids();
    let watcher = play_kind_watcher("watcher-vigilant", KindFilter::Character, PlayerRef::You, 1);
    let trinket = item("trinket-plain", "Plain Trinket", 1);
    let trick = action("trick-quick", "Quick Trick", 1, false, vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(trinket.clone());
    machine.state_mut().add_definition(trick.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 2);
    let trinket_card = deal_to_hand(&mut machine, p1, &trinket.id, 1).remove(0);
    let trick_card = deal_to_hand(&mut machine, p1, &trick.id, 1).remove(0);

    for card in [trinket_card, trick_card] {
        machine
            .submit(TurnCommand::PlayCard {
                card,
                option: None,
                shift_target: None,
                enter_exerted: false,
            })
            .expect("play");
        assert!(
            machine.pending_choice().is_none(),
            "a nonmatching play never queues the character watcher"
        );
    }

    // Both plays really committed, so the negative result is not vacuous:
    // the item is in play, the action is in the discard, and the event log
    // records both plays.
    assert!(machine.state().object_for_instance(trinket_card).is_some(), "the item entered play");
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&trick_card),
        "the action reached the discard"
    );
    let plays = machine
        .state()
        .event_log
        .iter()
        .filter(|event| event.kind == EventKind::PlayedCard)
        .count();
    assert_eq!(plays, 2, "both nonmatching plays committed play events");
    assert!(machine.state().zones.bag_is_empty(p1).expect("bag"));
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "no trigger resolved");
}

#[test]
fn play_kind_trigger_scopes_matching_to_the_configured_player() {
    let (p1, p2) = player_ids();
    // Two watchers disagree only in actor scope and lore amount, so the
    // gained lore identifies exactly which of them triggered.
    let you_watcher = play_kind_watcher("watcher-strict", KindFilter::Character, PlayerRef::You, 1);
    let any_watcher = play_kind_watcher("watcher-open", KindFilter::Character, PlayerRef::Any, 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(you_watcher.clone());
    machine.state_mut().add_definition(any_watcher.clone());
    arrange_in_play(&mut machine, p1, &you_watcher);
    arrange_in_play(&mut machine, p1, &any_watcher);
    inkwell(&mut machine, p2, &f.filler.id, 1);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn");
    let card = deal_to_hand(&mut machine, p2, &f.quester.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("opponent plays a character");

    // The opponent's play matches only the any-player watcher: 2 lore, not
    // 1 (only the you-watcher) and not 3 (both).
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        2,
        "only the any-player watcher triggered on the opponent's play"
    );
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "exactly one trigger queued for the opponent's play"
    );

    // The controller's own play matches both scopes.
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn");
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let own = deal_to_hand(&mut machine, p1, &f.quester.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card: own,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play own character");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve first");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve second");
    assert_eq!(
        machine.state().lore_of(p1).expect("lore"),
        5,
        "the controller's own play matched both the you-scoped and any-scoped watchers"
    );
}

/// Whether a filtered play trigger queues for one played card. Each case
/// uses a fresh machine so a queued trigger cannot hide a later negative.
#[expect(clippy::expect_used, reason = "test helper; failures stay loud by design")]
fn filtered_play_triggered(
    played: &CardDefinition,
    filter: PlayedCardFilter,
    option: Option<usize>,
) -> bool {
    let (p1, _p2) = player_ids();
    let watcher = character(
        "watcher-filtered",
        "Watcher",
        "Filtered",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("filtered_play").expect("ability id")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Character,
                player: PlayerRef::You,
                filter: Some(filter),
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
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
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(played.clone());
    arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 4);
    let card = deal_to_hand(&mut machine, p1, &played.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard { card, option, shift_target: None, enter_exerted: false })
        .expect("play");
    machine.pending_choice().is_some()
}

#[test]
fn play_trigger_filters_match_printed_name_classification_and_cost() {
    let empty = PlayedCardFilter { classifications: None, name: None, cost: None };
    let anna = character("anna-test", "Anna", "Test", 1, [1, 2, 1], vec![]);
    let elsa = character("elsa-test", "Elsa", "Test", 1, [1, 2, 1], vec![]);
    let name_filter = PlayedCardFilter {
        name: Some(NameFilter { name: "Anna".into(), mode: NameMatchMode::PrintedName }),
        ..empty.clone()
    };
    assert!(
        filtered_play_triggered(&anna, name_filter.clone(), None),
        "Anna matches the name filter"
    );
    assert!(
        !filtered_play_triggered(&elsa, name_filter, None),
        "Elsa does not match the Anna filter"
    );

    let mut hero = character("hero-test", "Hero", "Test", 1, [1, 2, 1], vec![]);
    hero.classifications = vec![Classification::from_unchecked("Hero".into())];
    let classification_filter = PlayedCardFilter {
        classifications: Some(vec![Classification::from_unchecked("Hero".into())]),
        ..empty.clone()
    };
    assert!(
        filtered_play_triggered(&hero, classification_filter.clone(), None),
        "a Hero matches the classification filter"
    );
    assert!(
        !filtered_play_triggered(&elsa, classification_filter, None),
        "a character without Hero does not match"
    );

    let cheap = character("cheap-test", "Cheap", "Test", 2, [1, 2, 1], vec![]);
    let costly = character("costly-test", "Costly", "Test", 3, [1, 2, 1], vec![]);
    let cost_filter = PlayedCardFilter {
        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 }),
        ..empty
    };
    assert!(
        filtered_play_triggered(&cheap, cost_filter.clone(), None),
        "cost 2 matches the ceiling"
    );
    assert!(!filtered_play_triggered(&costly, cost_filter, None), "cost 3 exceeds the ceiling");
}

#[test]
fn play_trigger_cost_filter_ignores_free_payment() {
    let mut costly = character("costly-free", "Costly", "Test", 3, [1, 2, 1], vec![]);
    costly.play_options = vec![PlayOption { kind: PlayOptionKind::Free, cost: CostExpr::None }];
    let filter = PlayedCardFilter {
        classifications: None,
        name: None,
        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 2 }),
    };
    assert!(
        !filtered_play_triggered(&costly, filter, Some(1)),
        "playing a cost-3 character for free does not make its printed cost 2 or less"
    );
}

#[test]
fn triggering_card_reference_targets_the_played_character() {
    let (p1, _p2) = player_ids();
    let watcher = character(
        "watcher-exerting",
        "Watcher",
        "Exerting",
        2,
        [2, 3, 1],
        vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: Some(AbilityId::new("exert_triggering").expect("ability id")),
            trigger: TriggerExpr::CardPlayed {
                kind: KindFilter::Character,
                player: PlayerRef::You,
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
            effect: EffectExpr::Exert { target: ObjectRef::TriggeringCard, bind: None },
            usage_policy: UsagePolicy::Unlimited,
        }))],
    );
    let cadet = character("cadet-target", "Cadet", "Target", 1, [1, 2, 1], vec![]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(watcher.clone());
    machine.state_mut().add_definition(cadet.clone());
    let (_, watcher_object) = arrange_in_play(&mut machine, p1, &watcher);
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &cadet.id, 1).remove(0);

    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve trigger");
    let object = machine.state().object_for_instance(card).expect("played object");
    assert!(
        !machine.state().objects.get(&object).expect("object").ready,
        "the triggering played character was exerted"
    );
    assert!(
        machine.state().objects.get(&watcher_object).expect("watcher").ready,
        "the watcher itself was not exerted"
    );
}

#[test]
fn independent_trigger_clauses_share_one_effect_and_fire_separately() {
    let (p1, _p2) = player_ids();
    let abilities = vec![
        gain_lore_trigger("played_shared", TriggerExpr::ThisCardPlayed),
        quested_trigger("quested_shared"),
    ];
    let dual = character("dual-trigger", "Dual", "Trigger", 1, [2, 2, 1], abilities);

    let (mut quest_machine, _f) = machine();

    // The play clause fires when the card is played.
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(dual.clone());
    inkwell(&mut machine, p1, &f.filler.id, 1);
    let card = deal_to_hand(&mut machine, p1, &dual.id, 1).remove(0);
    machine
        .submit(TurnCommand::PlayCard {
            card,
            option: None,
            shift_target: None,
            enter_exerted: false,
        })
        .expect("play");
    machine.submit_bag_ability(pending_bag_entry(&machine)).expect("resolve play trigger");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "the play clause resolved");
    assert!(
        machine.state().zones.bag_is_empty(p1).expect("bag"),
        "the quest clause did not also fire"
    );

    // The quest clause fires independently for the same ability pairing.
    quest_machine.state_mut().add_definition(dual.clone());
    let (_, object) = arrange_in_play(&mut quest_machine, p1, &dual);
    quest_machine.submit(TurnCommand::Quest { object }).expect("quest");
    quest_machine
        .submit_bag_ability(pending_bag_entry(&quest_machine))
        .expect("resolve quest trigger");
    assert_eq!(
        quest_machine.state().lore_of(p1).expect("lore"),
        2,
        "quest lore plus the shared effect proves the quest clause fired"
    );
}

// ----------------------------------------------------------------------
// Challenge-banishment trigger predicates (CR 1.8.1.4)
// ----------------------------------------------------------------------

/// A character that gains `amount` lore per matching ability when its
/// challenge-banishment participation matches, mirroring Set 1 wordings
/// such as "when this character is challenged and banished".
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn challenge_banish_watcher(
    id: &str,
    version: &str,
    stats: [i32; 3],
    participations: &[(ChallengeParticipation, i32)],
) -> CardDefinition {
    let abilities = participations
        .iter()
        .enumerate()
        .map(|(index, (participation, amount))| {
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: Some(
                    AbilityId::new(&format!("challenge_banish_lore_{index}")).expect("ability id"),
                ),
                trigger: TriggerExpr::CharacterBanishedInChallenge {
                    participation: *participation,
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
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(*amount)),
                    bind: None,
                },
                usage_policy: UsagePolicy::Unlimited,
            }))
        })
        .collect();
    character(id, "Watcher", version, 2, stats, abilities)
}

/// An action banishing one chosen character in play.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn banish_action() -> CardDefinition {
    action(
        "smite-banishing",
        "Smite",
        1,
        false,
        vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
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
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                    BindingId::new("chosen").expect("binding"),
                ))),
                bind: None,
            },
        ])],
    )
}

/// An action dealing exactly `amount` damage to one chosen character.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
fn damage_action(amount: i32) -> CardDefinition {
    action(
        "bolt-pain",
        "Bolt",
        1,
        false,
        vec![EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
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
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: BindingId::new("chosen").expect("binding"),
            },
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                    BindingId::new("chosen").expect("binding"),
                ))),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
                source: None,
                bind: None,
            },
        ])],
    )
}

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
        .event_log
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
        .event_log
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
        .event_log
        .iter()
        .find(|event| event.kind == EventKind::Banished)
        .expect("a plain banish event");
    assert!(banish.challenge.is_none(), "an effect banishment carries no challenge provenance");
    assert!(
        machine
            .state()
            .event_log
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
            .event_log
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
            .event_log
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
            .event_log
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
            .event_log
            .iter()
            .filter(|event| event.kind == EventKind::CharacterBanishedInChallenge)
            .count()
            == 2,
        "both banishments were challenge banishments, so the negative result is not vacuous"
    );
    assert!(machine.pending_choice().is_none(), "no trigger queued for the watcher itself");
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 1, "no further trigger resolved");
}

// ----------------------------------------------------------------------
// Task 2.1: source-aware static targeting
// ----------------------------------------------------------------------

/// A character with a static self-buff: "this character gets +N strength".
fn self_static_character(id: &str, name: &str, stats: [i32; 3], bonus: i32) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    character(
        id,
        name,
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(bonus)),
            },
        }))],
    )
}

/// A character with a static ally-buff: "your other characters get +N
/// strength", encoded as a play-zone query excluding the source.
fn ally_static_character(id: &str, name: &str, stats: [i32; 3], bonus: i32) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    character(
        id,
        name,
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(CardQuery {
                    keyword: None,
                    zone: Zone::Play,
                    owner: PlayerRef::You,
                    card_type: KindFilter::Character,
                    classifications: None,
                    name: None,
                    inks: None,
                    cost: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: Some(Box::new(ReferenceExpr::Source)),
                })),
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(bonus)),
            },
        }))],
    )
}

#[test]
fn each_copy_of_a_self_static_modifies_only_itself() {
    let (p1, _p2) = player_ids();
    let pumped = self_static_character("pumped", "Pumped", [3, 4, 1], 2);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(pumped.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &pumped);
    let (_, second) = arrange_in_play(&mut machine, p1, &pumped);
    let (_, bystander) = arrange_in_play(&mut machine, p1, &f.weakling);

    // Each copy's own static applies to itself exactly once: printed 3 + 2.
    // A name-or-definition-shaped target would also match the other copy
    // and double the bonus (openspec source-aware static targets).
    for copy in [first, second] {
        assert_eq!(
            machine
                .state()
                .effective_characteristic(copy, Characteristic::Strength)
                .expect("strength"),
            5,
            "each copy modifies only itself"
        );
    }
    assert_eq!(
        machine
            .state()
            .effective_characteristic(bystander, Characteristic::Strength)
            .expect("strength"),
        2,
        "a different character is unaffected"
    );
}

#[test]
fn ally_query_statics_boost_other_copies_exactly_once() {
    let (p1, p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, second) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, opponent_copy) = arrange_in_play(&mut machine, p2, &f.weakling);

    // Each copy is the other's "other character": printed 2 + 1 from the
    // other copy's static, and never boosted by its own.
    for copy in [first, second] {
        assert_eq!(
            machine
                .state()
                .effective_characteristic(copy, Characteristic::Strength)
                .expect("strength"),
            3,
            "one boost from the other copy, none from itself"
        );
    }
    assert_eq!(
        machine
            .state()
            .effective_characteristic(opponent_copy, Characteristic::Strength)
            .expect("strength"),
        2,
        "an opponent's character is outside the owner scope"
    );
}

#[test]
fn a_lone_ally_static_does_not_boost_itself() {
    let (p1, _p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, only) = arrange_in_play(&mut machine, p1, &warlord);

    assert_eq!(
        machine.state().effective_characteristic(only, Characteristic::Strength).expect("strength"),
        2,
        "the exclude clause keeps the source out of its own query"
    );
}

#[test]
fn a_static_ceases_when_its_source_leaves_play() {
    let (p1, _p2) = player_ids();
    let warlord = ally_static_character("warlord", "Warlord", [2, 3, 1], 1);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(warlord.clone());
    let (_, warlord_object) = arrange_in_play(&mut machine, p1, &warlord);
    let (_, ally) = arrange_in_play(&mut machine, p1, &f.weakling);

    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        3,
        "the ally is boosted while the source is in play"
    );

    machine
        .state_mut()
        .move_object(warlord_object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish the source");
    assert_eq!(
        machine.state().effective_characteristic(ally, Characteristic::Strength).expect("strength"),
        2,
        "the boost ceases when the source leaves play"
    );
}

// ----------------------------------------------------------------------
// Task 2.2: continuous static evaluation — count-derived amounts and
// conditional application recalculate at query time, never by refresh
// ----------------------------------------------------------------------

use lorcana_core::expression::values::{ComparisonOp as Cmp, CountSource, Predicate, StatFilter};
use lorcana_core::schema::Classification;

fn play_query(owner: PlayerRef) -> CardQuery {
    CardQuery {
        keyword: None,
        zone: Zone::Play,
        owner,
        card_type: KindFilter::Character,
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
    }
}

/// A Jafar-style static: "this character gets +1 strength for each card
/// in your hand".
fn hand_count_static(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    let mut hand = play_query(PlayerRef::You);
    hand.zone = Zone::Hand;
    hand.card_type = KindFilter::Any;
    character(
        id,
        "Hand Counter",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(hand))))),
            },
        }))],
    )
}

/// A Hades-style static: "+1 lore for each other Villain character you
/// have in play". The definition carries the Villain classification so
/// copies count one another.
fn villain_count_static(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    let mut villains = play_query(PlayerRef::You);
    villains.classifications = Some(vec![Classification::from_unchecked("Villain".to_owned())]);
    villains.exclude = Some(Box::new(ReferenceExpr::Source));
    let mut definition = character(
        id,
        "Villain Counter",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Lore,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(
                    villains,
                ))))),
            },
        }))],
    );
    definition.classifications = vec![Classification::from_unchecked("Villain".to_owned())];
    definition
}

/// A Starkey-style conditional static: "+1 lore while you have a Captain
/// character in play".
fn captain_conditional_static(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    let mut captains = play_query(PlayerRef::You);
    captains.classifications = Some(vec![Classification::from_unchecked("Captain".to_owned())]);
    character(
        id,
        "Captain Fan",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: Some(lorcana_core::expression::values::ConditionExpr::Predicate(
                Predicate::CardExists(Box::new(captains)),
            )),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Lore,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    )
}

/// A plain character carrying one classification, for count/condition
/// fodder.
fn classified_character(id: &str, name: &str, stats: [i32; 3], class: &str) -> CardDefinition {
    let mut definition = character(id, name, "Test", 2, stats, vec![]);
    definition.classifications = vec![Classification::from_unchecked(class.to_owned())];
    definition
}

#[test]
fn count_derived_amount_recalculates_immediately_with_hand_size() {
    let (p1, _p2) = player_ids();
    let jafar_like = hand_count_static("hand-counter", [0, 5, 2]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(jafar_like.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &jafar_like);
    let strength = |machine: &TurnMachine| {
        machine.state().effective_characteristic(object, Characteristic::Strength).expect("str")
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

    assert_eq!(strength(&machine), 0, "an empty hand contributes nothing");
    let dealt = deal_to_hand(&mut machine, p1, &f.filler.id, 3);
    assert_eq!(strength(&machine), 3, "the count applies immediately, without any refresh");
    machine
        .state_mut()
        .move_card(dealt[0], Zone::Discard, p1, Visibility::FaceUp, None)
        .expect("discard one");
    assert_eq!(strength(&machine), 2, "losing a card recalculates just as immediately");
}

#[test]
fn count_derived_amount_counts_matching_copies_and_drops_on_banish() {
    let (p1, p2) = player_ids();
    let hades_like = villain_count_static("villain-counter", [6, 7, 1]);
    let plain_villain =
        classified_character("plain-villain", "Plain Villain", [2, 2, 1], "Villain");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(hades_like.clone());
    machine.state_mut().add_definition(plain_villain.clone());
    let (_, first) = arrange_in_play(&mut machine, p1, &hades_like);
    let lore = |machine: &TurnMachine, object| {
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore")
    };

    assert_eq!(lore(&machine, first), 1, "no other Villain in play yet");

    // A second copy of the same card is itself a Villain: the copies
    // count each other exactly once through the typed exclude, never
    // themselves.
    let (_, second) = arrange_in_play(&mut machine, p1, &hades_like);
    assert_eq!(lore(&machine, first), 2, "the second copy is another Villain");
    assert_eq!(lore(&machine, second), 2, "and it counts the first in turn");

    // An opponent's matching character is outside the owner scope.
    let (_, opposing) = arrange_in_play(&mut machine, p2, &plain_villain);
    assert_eq!(lore(&machine, first), 2, "an opponent's Villain does not count");

    // A controlled one counts, and the count drops the moment it leaves.
    let (_, friendly) = arrange_in_play(&mut machine, p1, &plain_villain);
    assert_eq!(lore(&machine, first), 3, "a friendly Villain joins the count");
    machine
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish fodder");
    assert_eq!(lore(&machine, first), 2, "the count recalculates without any refresh event");
    machine
        .state_mut()
        .move_object(opposing, Zone::Discard, p2, Visibility::FaceUp)
        .expect("clean up");
    let _ = &f;
}

#[test]
fn conditional_static_applies_only_while_its_condition_holds() {
    let (p1, p2) = player_ids();
    let starkey_like = captain_conditional_static("captain-fan", [5, 4, 1]);
    let captain = classified_character("plain-captain", "Plain Captain", [2, 2, 1], "Captain");
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(starkey_like.clone());
    machine.state_mut().add_definition(captain.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &starkey_like);
    let lore = |machine: &TurnMachine| {
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore")
    };

    assert_eq!(lore(&machine), 1, "no Captain, no bonus");

    // An opponent's Captain does not satisfy a `You` condition.
    arrange_in_play(&mut machine, p2, &captain);
    assert_eq!(lore(&machine), 1, "an opponent's Captain is outside the owner scope");

    // Your own Captain turns the bonus on immediately, and losing the
    // Captain turns it off again — no refresh event involved.
    let (_, friendly) = arrange_in_play(&mut machine, p1, &captain);
    assert_eq!(lore(&machine), 2, "the condition applies the moment it holds");
    machine
        .state_mut()
        .move_object(friendly, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish captain");
    assert_eq!(lore(&machine), 1, "the bonus ceases the moment the condition fails");
}

#[test]
fn a_conditional_static_still_ceases_with_its_source() {
    let (p1, _p2) = player_ids();
    let starkey_like = captain_conditional_static("captain-fan", [5, 4, 1]);
    let captain = classified_character("plain-captain", "Plain Captain", [2, 2, 1], "Captain");
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(starkey_like.clone());
    machine.state_mut().add_definition(captain.clone());
    arrange_in_play(&mut machine, p1, &captain);
    let (_, object) = arrange_in_play(&mut machine, p1, &starkey_like);
    assert_eq!(
        machine.state().effective_characteristic(object, Characteristic::Lore).expect("lore"),
        2,
        "setup: the condition holds"
    );
    machine
        .state_mut()
        .move_object(object, Zone::Discard, p1, Visibility::FaceUp)
        .expect("banish source");
    // The source is gone; the query errors on the unknown object rather
    // than reading a stale value, and the captain is unaffected either way.
    assert!(!machine.state().objects.contains_key(&object));
    let _ = &f;
}

/// A static whose amount counts through a stat filter on a DIFFERENT
/// characteristic than the one it modifies: legitimate indirection that
/// continuous evaluation must support without triggering cycle guards.
fn willpower_counting_strength_static(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    let mut tough = play_query(PlayerRef::You);
    tough.stat = Some(StatFilter {
        characteristic: Characteristic::Willpower,
        op: Cmp::GreaterOrEqual,
        value: Box::new(ValueExpr::Fixed(3)),
    });
    tough.exclude = Some(Box::new(ReferenceExpr::Source));
    character(
        id,
        "Toughness Counter",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(tough))))),
            },
        }))],
    )
}

/// A self-referential static amount: "+1 strength per point of this
/// character's own strength" — a cyclic dependency no card may encode.
fn cyclic_strength_static(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::ModifierCharacteristic;
    character(
        id,
        "Ouroboros",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Strength,
                    of: Box::new(ReferenceExpr::Source),
                }),
            },
        }))],
    )
}

#[test]
fn stat_filtered_counts_evaluate_when_the_dependency_is_acyclic() {
    let (p1, _p2) = player_ids();
    let counter = willpower_counting_strength_static("toughness-counter", [1, 2, 1]);
    let (mut machine, f) = machine();
    machine.state_mut().add_definition(counter.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &counter);
    // weakling is [2, 1, 1]: willpower 1 does not satisfy the filter.
    arrange_in_play(&mut machine, p1, &f.weakling);
    // bully is [3, 4, 1]: willpower 4 does.
    arrange_in_play(&mut machine, p1, &f.bully);
    let strength = machine
        .state()
        .effective_characteristic(object, Characteristic::Strength)
        .expect("strength");
    assert_eq!(strength, 2, "printed 1 plus one tough other character");
}

#[test]
fn a_cyclic_static_amount_fails_loudly_instead_of_recursing() {
    let (p1, _p2) = player_ids();
    let cyclic = cyclic_strength_static("ouroboros", [2, 3, 1]);
    let (mut machine, _f) = machine();
    machine.state_mut().add_definition(cyclic.clone());
    let (_, object) = arrange_in_play(&mut machine, p1, &cyclic);
    let result = machine.state().effective_characteristic(object, Characteristic::Strength);
    assert!(
        result.is_err(),
        "a cyclic static must fail loudly rather than recurse forever: {result:?}"
    );
}

// ----------------------------------------------------------------------
// Task 2.3: static keyword grants and legality
// ----------------------------------------------------------------------

/// An Aurora-style static: "your other characters gain <keyword>".
fn ally_keyword_static(id: &str, stats: [i32; 3], keyword: Keyword) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let mut allies = play_query(PlayerRef::You);
    allies.exclude = Some(Box::new(ReferenceExpr::Source));
    character(
        id,
        "Ward Granter",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Query(Box::new(allies)),
                keyword,
            },
        }))],
    )
}

/// A Robin Hood-style conditional self-grant: "during your turn, this
/// character gains <keyword>".
fn active_turn_self_keyword_static(id: &str, stats: [i32; 3], keyword: Keyword) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    character(
        id,
        "Turn Archer",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: Some(lorcana_core::expression::values::ConditionExpr::Predicate(
                Predicate::ControllerIsActive,
            )),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword { target: StaticTarget::Source, keyword },
        }))],
    )
}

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

use lorcana_core::expression::ability::Permission;
use lorcana_core::expression::values::StateFilter;

/// A Mother Gothel-style static: "while this character is exerted,
/// opposing characters can't quest".
fn opposing_quest_preventer(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    character(
        id,
        "Quest Preventer",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: Some(lorcana_core::expression::values::ConditionExpr::Predicate(
                Predicate::SourceState(StateFilter::Exerted),
            )),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Prevent {
                target: StaticTarget::Query(Box::new(play_query(PlayerRef::Opponent))),
                permission: Permission::Quest,
            },
        }))],
    )
}

/// An Ariel-style static: "this character can't {E} to sing songs".
fn voiceless_character(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    character(
        id,
        "Voiceless",
        "Test",
        4,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Prevent {
                target: StaticTarget::Source,
                permission: Permission::SingSongs,
            },
        }))],
    )
}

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

/// A Captain Hook-style static: "while this character is exerted, opposing
/// characters with Evasive gain Reckless".
fn ruthless_hook_like(id: &str, stats: [i32; 3]) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    let mut query = play_query(PlayerRef::Opponent);
    query.keyword = Some(KeywordKind::Evasive);
    character(
        id,
        "Ruthless Pirate",
        "Test",
        2,
        stats,
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: Some(lorcana_core::expression::values::ConditionExpr::Predicate(
                Predicate::SourceState(StateFilter::Exerted),
            )),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Query(Box::new(query)),
                keyword: Keyword::Reckless,
            },
        }))],
    )
}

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
