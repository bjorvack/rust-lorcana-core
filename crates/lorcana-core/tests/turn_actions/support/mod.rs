//! Shared fixtures, card builders, and scenario drivers for the turn-action tests.

use lorcana_core::expression::ability::Permission;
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
use lorcana_core::expression::values::StateFilter;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, ChallengeDeclarationParticipation, ChallengeParticipation,
    Characteristic, Chooser, ComparisonOp, Distinctness, Duration, EventKind, KindFilter,
    NameFilter, NameMatchMode, PlayedCardFilter, PlayerRef, PrintedCostFilter, Quantity,
    ReferenceExpr, SelectionVisibility, ShuffleScope, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::expression::values::{
    ComparisonOp as Cmp, ConditionExpr, CountSource, Predicate, StatFilter,
};
use lorcana_core::resolution::ChoiceRequest;
use lorcana_core::schema::Classification;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, CardName, Ink, InkSet};
use lorcana_core::state::{
    CardInstanceId, EffectInstanceId, ObjectInstanceId, Player, PlayerId, Visibility,
};
use lorcana_core::turn::{ActionRejection, TurnCommand, TurnMachine, TurnOutcome};

pub(crate) fn player_ids() -> (PlayerId, PlayerId) {
    (PlayerId::new(1), PlayerId::new(2))
}

/// A triggered ability that gains its controller one lore when it resolves.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn gain_lore_trigger(id: &str, trigger: TriggerExpr) -> AbilityExpr {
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

/// The Sleepy – Nodding Off shape: a character whose printed static marks
/// it to enter play exerted.
pub(crate) fn enters_play_exerted_marker(name: &str) -> AbilityExpr {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier};
    AbilityExpr::Static(Box::new(StaticAbility {
        id: None,
        name: Some(name.to_owned()),
        text: None,
        condition: None,
        duration: Duration::IndefiniteWhileSourceInPlay,
        modifier: StaticModifier::EntersPlayExerted,
    }))
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn character(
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
        deck_copy_limit: None,
    }
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn action(
    id: &str,
    name: &str,
    cost: u8,
    song: bool,
    effects: Vec<EffectExpr>,
) -> CardDefinition {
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
        deck_copy_limit: None,
    }
}

/// A triggered ability that gains lore when the card itself quested.
pub(crate) fn quested_trigger(id: &str) -> AbilityExpr {
    gain_lore_trigger(
        id,
        TriggerExpr::CharacterQuested {
            card: Some(Box::new(ReferenceExpr::ThisCard)),
            player: None,
        },
    )
}

/// A plain fixture table: every card used by more than one test.
pub(crate) struct Fixtures {
    pub(crate) quester: CardDefinition,
    pub(crate) singer: CardDefinition,
    pub(crate) bully: CardDefinition,
    pub(crate) weakling: CardDefinition,
    pub(crate) pinger: CardDefinition,
    pub(crate) replacer: CardDefinition,
    pub(crate) greedy: CardDefinition,
    pub(crate) young_hero: CardDefinition,
    pub(crate) grown_hero: CardDefinition,
    pub(crate) tale: CardDefinition,
    pub(crate) endwatcher: CardDefinition,
    pub(crate) challenger_trigger: CardDefinition,
    pub(crate) self_banisher: CardDefinition,
    pub(crate) filler: CardDefinition,
    pub(crate) location: CardDefinition,
    pub(crate) evasive: CardDefinition,
    pub(crate) bodyguard: CardDefinition,
    pub(crate) reckless_pinger: CardDefinition,
    pub(crate) rusher: CardDefinition,
    pub(crate) challenger_bonus: CardDefinition,
    pub(crate) resist_bulwark: CardDefinition,
    pub(crate) supporter: CardDefinition,
    pub(crate) ward: CardDefinition,
    pub(crate) hex: CardDefinition,
}

#[expect(
    clippy::expect_used,
    clippy::too_many_lines,
    reason = "test fixture table; one definition per behavior family keeps every test's card data in one place"
)]
pub(crate) fn fixtures() -> Fixtures {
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
            applies_to: ConditionExpr::All(Vec::new()),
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
    // Willpower 4 keeps a single reduced hit from banishing, so the
    // placed damage is observable.
    let resist_bulwark =
        with_keyword("bulwark-resistant", "Bulwark", "Resistant", [2, 4, 1], Keyword::Resist(2));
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

                unless: None,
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
        resist_bulwark,
        supporter,
        ward,
        hex,
    }
}

/// A ready-to-play machine: both players keep their opening hands, turn 1
/// is open for the active player, and every fixture definition is loaded.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn machine() -> (TurnMachine, Fixtures) {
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
        f.resist_bulwark.clone(),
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
pub(crate) fn rejection(
    result: Result<TurnOutcome, lorcana_core::turn::TurnError>,
) -> ActionRejection {
    match result {
        Err(lorcana_core::turn::TurnError::Rejected(rejection)) => rejection,
        other => panic!("expected a rejection, got {other:?}"),
    }
}

/// The outcome the machine currently waits on.
pub(crate) fn pending_outcome(machine: &TurnMachine) -> TurnOutcome {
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
pub(crate) fn deal_to_hand(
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

/// Moves every hand card back onto the deck, so hand-scoped conditions read
/// as "no cards in hand" and hand selections have a single candidate.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn clear_hand(machine: &mut TurnMachine, player: PlayerId) {
    let hand: Vec<CardInstanceId> =
        machine.state().zones.cards_in_zone(Zone::Hand, player).expect("hand").to_vec();
    for card in hand {
        machine
            .state_mut()
            .apply_command(&lorcana_core::state::events::Command::MoveCard {
                instance_id: card,
                destination: Zone::Deck,
                destination_owner: player,
                visibility: Visibility::FaceDown,
                controller: None,
            })
            .expect("move the hand card to the deck");
    }
}

/// Places `count` ready ink cards into `player`'s inkwell.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn inkwell(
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
pub(crate) fn arrange_in_play(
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

/// The bag entry offered by the pending bag-ability choice.
#[expect(clippy::panic, reason = "test helper; failures stay loud by design")]
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn pending_bag_entry(machine: &TurnMachine) -> EffectInstanceId {
    match machine.pending_choice() {
        Some(lorcana_core::resolution::PendingChoice {
            request: ChoiceRequest::BagAbility { entries },
            ..
        }) => *entries.first().expect("offered entries"),
        other => panic!("expected a bag-ability choice, got {other:?}"),
    }
}

/// A triggered ability returning the triggering banished card from the
/// discard to its owner's hand.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn return_triggering_card_trigger(id: &str, trigger: TriggerExpr) -> AbilityExpr {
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

/// An action applying a this-turn quest prevention to one chosen character.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn quest_prevention_action() -> CardDefinition {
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

                unless: None,
            },
        ])],
    )
}

/// A Captain Hook-style static: low-cost characters cannot challenge this
/// character, while other targets remain legal.
pub(crate) fn self_protecting_character(id: &str, challenger_cost_ceiling: u8) -> CardDefinition {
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
pub(crate) fn team_protecting_character(id: &str, challenger_cost_ceiling: u8) -> CardDefinition {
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

pub(crate) fn character_reduction_action(id: &str) -> CardDefinition {
    action(
        id,
        "Character Discount",
        1,
        false,
        vec![EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(1)),
            kind: Some(KindFilter::Character),
            duration: Duration::ThisTurn,
            condition: None,
        }],
    )
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn free_character_play_action(id: &str) -> CardDefinition {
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
                enter_exerted: false,
            },
        ],
    )
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn normal_character_play_action(id: &str) -> CardDefinition {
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
                enter_exerted: false,
            },
        ],
    )
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn alternate_cost_character_play_action(id: &str) -> CardDefinition {
    let mut query = play_query(PlayerRef::You);
    query.zone = Zone::Hand;
    action(
        id,
        "Alternate Cost Character Play",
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
                cost: EffectPlayCost::AlternateCost(Box::new(CostExpr::Ink(ValueExpr::Fixed(0)))),
                restrictions: EffectPlayRestrictions::default(),
                enter_exerted: false,
            },
        ],
    )
}

#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn optional_free_play_action(id: &str) -> CardDefinition {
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
                    enter_exerted: false,
                },
            ])),
            bind_outcome: Some(BindingId::new("outcome").expect("binding")),
        }],
    )
}

/// A play effect whose selection is unfiltered: the play seam's typed
/// restrictions, not the selection, decide which candidates are legal.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn restricted_free_play_action(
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
                enter_exerted: false,
            },
        ],
    )
}

/// A Gramma-Tala/Let-It-Go-shaped movement: a chosen character in play goes
/// to its owner's inkwell facedown and exerted.
pub(crate) fn exerted_inkwell_move_action(id: &str) -> CardDefinition {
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

/// A Magic-Broom-shaped effect: take a card from any discard into "its
/// player's deck", then shuffle that deck by bound-card owners.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn broom_shuffle_action(id: &str) -> CardDefinition {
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
pub(crate) fn deck_cards(machine: &TurnMachine, player: PlayerId) -> Vec<CardInstanceId> {
    machine.state().zones.cards_in_zone(Zone::Deck, player).expect("deck").to_vec()
}

#[expect(clippy::expect_used, reason = "scenario runner; failures stay loud by design")]
pub(crate) fn run_broom_scenario(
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
        .events
        .log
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

/// A One-Jump-Ahead-shaped private look: look at the top card of your deck
/// and move it into your inkwell facedown and exerted.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn look_to_inkwell_action(id: &str) -> CardDefinition {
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

pub(crate) fn broom_discount_source(id: &str) -> CardDefinition {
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

pub(crate) fn self_discount_character(id: &str) -> CardDefinition {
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

pub(crate) fn additional_ink_character(id: &str) -> CardDefinition {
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

/// The Hidden Inkcaster shape: "All cards in your hand count as having ◉."
pub(crate) fn hand_inkable_character(id: &str) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier};
    character(
        id,
        "Hidden Helper",
        "Test",
        2,
        [1, 3, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::HandInkable { player: PlayerRef::You },
        }))],
    )
}

/// The same "All cards in your hand count as having ◉" wording carried by
/// the generic [`lorcana_core::expression::ability::StaticModifier::
/// Characteristic`] static over the `YourHand` query, exercising the
/// inkable rule characteristic instead of the dedicated whole-hand grant.
pub(crate) fn hand_inkable_characteristic_character(id: &str) -> CardDefinition {
    use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
    use lorcana_core::expression::effects::{ModifierCharacteristic, ModifierOperation};
    character(
        id,
        "Hidden Helper",
        "Test",
        2,
        [1, 3, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(CardQuery::new(
                    Zone::Hand,
                    PlayerRef::You,
                    KindFilter::Any,
                ))),
                characteristic: ModifierCharacteristic::Inkable,
                operation: ModifierOperation::Set,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))],
    )
}

/// The Piglet shape: "While you have no cards in your hand, this character
/// can challenge ready characters" — a continuous grant of the
/// challenge-ready permission to the source, gated by `condition`.
pub(crate) fn challenge_ready_static_grantor(
    id: &str,
    condition: Option<ConditionExpr>,
) -> CardDefinition {
    use lorcana_core::expression::ability::{
        PermissionGrant, StaticAbility, StaticModifier, StaticTarget,
    };
    character(
        id,
        "Sturdy Swordsman",
        "Test",
        3,
        [2, 4, 1],
        vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantPermission {
                target: StaticTarget::Source,
                grant: PermissionGrant::ChallengeReadyCharacters,
            },
        }))],
    )
}

/// "A character named Sidekick is in play": a board-state gate for the
/// static-grantor fixture; tests flip it by arranging or removing the
/// Sidekick.
pub(crate) fn sidekick_in_play() -> ConditionExpr {
    ConditionExpr::Predicate(Predicate::CardExists(Box::new(CardQuery {
        keyword: None,
        zone: Zone::Play,
        owner: PlayerRef::You,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: None,
        name: Some(NameFilter { name: "Sidekick".to_owned(), mode: NameMatchMode::PrintedName }),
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
    })))
}

/// The Sidekick the gate condition looks for.
pub(crate) fn sidekick_character(id: &str) -> CardDefinition {
    character(id, "Sidekick", "Test", 1, [1, 2, 1], vec![])
}

#[expect(clippy::expect_used, reason = "scenario runner; failures stay loud by design")]
pub(crate) fn run_primitive_integration() -> (Vec<EventKind>, u32, Vec<bool>, usize) {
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
    assert_eq!(machine.state().payments.modifiers.len(), 1);

    // An effect moves a character into the inkwell facedown and exerted,
    // and an explicit reveal publishes the deck top.
    let ink_move_card = deal_to_hand(&mut machine, p1, &inkwell_move.id, 1).remove(0);
    play(&mut machine, ink_move_card);
    machine.submit_cards(&[moved_card]).expect("choose the character to ink");
    let reveal_card = deal_to_hand(&mut machine, p1, &reveal.id, 1).remove(0);
    play(&mut machine, reveal_card);

    machine.submit(TurnCommand::EndTurn { player: p1 }).expect("end turn 1");
    machine.submit(TurnCommand::EndTurn { player: p2 }).expect("end turn 2");

    let event_kinds = machine.state().events.log.iter().map(|event| event.kind).collect::<Vec<_>>();
    let lore = machine.state().lore_of(p1).expect("lore");
    let ink_states: Vec<bool> = machine
        .state()
        .zones
        .cards_in_zone(Zone::Inkwell, p1)
        .expect("inkwell")
        .iter()
        .map(|card| machine.state().resources.exerted_ink.contains(card))
        .collect();
    let reveals = machine
        .state()
        .events
        .log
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
    assert_eq!(machine.state().payments.modifiers.len(), 0, "ThisTurn reductions expire");
    assert_eq!(reveals, 1, "exactly one explicit reveal was recorded");
    assert!(
        machine.state().objects.contains_key(&discount),
        "the continuous static source stayed in play"
    );
    (event_kinds, lore, ink_states, reveals)
}

/// An item definition builder mirroring `character` and `action`.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn item(id: &str, name: &str, cost: u8) -> CardDefinition {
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
        deck_copy_limit: None,
    }
}

/// A character that gains `amount` lore when a card of `kind` is played
/// by the scoped player, mirroring "whenever you play a …" wording.
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn play_kind_watcher(
    id: &str,
    kind: KindFilter,
    player: PlayerRef,
    amount: i32,
) -> CardDefinition {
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

/// Whether a filtered play trigger queues for one played card. Each case
/// uses a fresh machine so a queued trigger cannot hide a later negative.
#[expect(clippy::expect_used, reason = "test helper; failures stay loud by design")]
pub(crate) fn filtered_play_triggered(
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

/// A character that gains `amount` lore per matching ability when its
/// challenge-banishment participation matches, mirroring Set 1 wordings
/// such as "when this character is challenged and banished".
#[expect(clippy::expect_used, reason = "test builder; failures stay loud by design")]
pub(crate) fn challenge_banish_watcher(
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
pub(crate) fn banish_action() -> CardDefinition {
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
pub(crate) fn damage_action(amount: i32) -> CardDefinition {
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

/// A character with a static self-buff: "this character gets +N strength".
pub(crate) fn self_static_character(
    id: &str,
    name: &str,
    stats: [i32; 3],
    bonus: i32,
) -> CardDefinition {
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
pub(crate) fn ally_static_character(
    id: &str,
    name: &str,
    stats: [i32; 3],
    bonus: i32,
) -> CardDefinition {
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
                    exclude: Some(Box::new(ReferenceExpr::Source)),
                    at_location: None,
                    dynamic_cost: None,
                })),
                characteristic: ModifierCharacteristic::Strength,
                operation: lorcana_core::expression::effects::ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(bonus)),
            },
        }))],
    )
}

pub(crate) fn play_query(owner: PlayerRef) -> CardQuery {
    CardQuery {
        keyword: None,
        zone: Zone::Play,
        owner,
        card_type: KindFilter::Character,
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
    }
}

/// A Jafar-style static: "this character gets +1 strength for each card
/// in your hand".
pub(crate) fn hand_count_static(id: &str, stats: [i32; 3]) -> CardDefinition {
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
pub(crate) fn villain_count_static(id: &str, stats: [i32; 3]) -> CardDefinition {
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
pub(crate) fn captain_conditional_static(id: &str, stats: [i32; 3]) -> CardDefinition {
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
            condition: Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(captains)))),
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
pub(crate) fn classified_character(
    id: &str,
    name: &str,
    stats: [i32; 3],
    class: &str,
) -> CardDefinition {
    let mut definition = character(id, name, "Test", 2, stats, vec![]);
    definition.classifications = vec![Classification::from_unchecked(class.to_owned())];
    definition
}

/// A static whose amount counts through a stat filter on a DIFFERENT
/// characteristic than the one it modifies: legitimate indirection that
/// continuous evaluation must support without triggering cycle guards.
pub(crate) fn willpower_counting_strength_static(id: &str, stats: [i32; 3]) -> CardDefinition {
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
pub(crate) fn cyclic_strength_static(id: &str, stats: [i32; 3]) -> CardDefinition {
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

/// An Aurora-style static: "your other characters gain <keyword>".
pub(crate) fn ally_keyword_static(id: &str, stats: [i32; 3], keyword: Keyword) -> CardDefinition {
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
pub(crate) fn active_turn_self_keyword_static(
    id: &str,
    stats: [i32; 3],
    keyword: Keyword,
) -> CardDefinition {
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
            condition: Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword { target: StaticTarget::Source, keyword },
        }))],
    )
}

/// A Mother Gothel-style static: "while this character is exerted,
/// opposing characters can't quest".
pub(crate) fn opposing_quest_preventer(id: &str, stats: [i32; 3]) -> CardDefinition {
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
            condition: Some(ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted))),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Prevent {
                target: StaticTarget::Query(Box::new(play_query(PlayerRef::Opponent))),
                permission: Permission::Quest,
            },
        }))],
    )
}

/// An Ariel-style static: "this character can't {E} to sing songs".
pub(crate) fn voiceless_character(id: &str, stats: [i32; 3]) -> CardDefinition {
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

/// A Captain Hook-style static: "while this character is exerted, opposing
/// characters with Evasive gain Reckless".
pub(crate) fn ruthless_hook_like(id: &str, stats: [i32; 3]) -> CardDefinition {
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
            condition: Some(ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted))),
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Query(Box::new(query)),
                keyword: Keyword::Reckless,
            },
        }))],
    )
}
