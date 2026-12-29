//! Semantic-validation arms driven through the public `semantic` API with
//! small in-Rust definitions: kind-specific operation rejections, binding
//! scope establishment, trigger and banished-filter scoping, and static
//! modifier target rules. Every case asserts the observable diagnostic
//! code (and message where the wording carries the rule), per the
//! schema-validation conventions in `docs/testing.md`.

#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use std::path::Path;

use lorcana_cards::diagnostics::{Diagnostic, DiagnosticCode};
use lorcana_cards::semantic::{
    validate_authoring_shape, validate_kind_semantics, validate_references,
};
use lorcana_core::expression::ability::{
    AbilityOrigin, ConditionTiming, PaymentReductionTarget, Permission, StaticAbility,
    StaticModifier, StaticTarget, TriggeredAbility,
};
use lorcana_core::expression::cost::CostExpr;
use lorcana_core::expression::effects::{AmountSpec, ValueTiming};
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{
    BanishedCardFilter, BanishedCardSource, BindingId, CardQuery, CardSelection,
    ChallengeDeclarationParticipation, Characteristic, Chooser, ComparisonOp, ConditionExpr,
    Distinctness, Duration, EffectStepId, KindFilter, NameFilter, NameMatchMode, OutcomeMetric,
    PaymentAmountBound, PaymentKind, PlayerRef, Predicate, Quantity, SelectionVisibility,
    StackPosition, StatFilter, TriggerExpr, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::expression::{
    AbilityExpr, CountSource, EffectExpr, GroupRef, ModifierCharacteristic, ModifierOperation,
    ObjectRef, ObjectTarget, ReferenceExpr, RevealSource,
};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardKind, CardName, Classification, Ink, InkSet,
};

fn codes(diagnostics: &[Diagnostic]) -> Vec<DiagnosticCode> {
    diagnostics.iter().map(|diagnostic| diagnostic.code).collect()
}

fn definition_of_kind(kind: CardKind) -> CardDefinition {
    let name = match &kind {
        CardKind::Character { version, .. } => format!("Audit Proof {version}"),
        _ => "Audit Proof".to_owned(),
    };
    CardDefinition {
        id: CardDefinitionId::from_full_name(&name).expect("valid id"),
        name: CardName { name, also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amethyst]).expect("inks"),
        cost: 3,
        inkable: true,
        kind,
        classifications: vec![Classification::from_unchecked("Dreamborn".to_owned())],
        text: String::new(),
        keywords: vec![],
        abilities: vec![],
        effects: vec![],
        play_options: vec![],
        deck_copy_limit: None,
    }
}

fn character() -> CardDefinition {
    definition_of_kind(CardKind::Character {
        version: "Healer".to_owned(),
        strength: 2,
        willpower: 3,
        lore: 1,
    })
}

fn action() -> CardDefinition {
    definition_of_kind(CardKind::Action { song: false })
}

fn location() -> CardDefinition {
    definition_of_kind(CardKind::Location {
        version: "Fortress".to_owned(),
        move_cost: 1,
        willpower: 5,
        lore: 1,
    })
}

fn item() -> CardDefinition {
    definition_of_kind(CardKind::Item)
}

fn binding(name: &str) -> BindingId {
    BindingId::new(name).expect("valid binding")
}

fn query(zone: Zone, kind: KindFilter) -> CardQuery {
    CardQuery {
        keyword: None,
        zone,
        owner: PlayerRef::You,
        card_type: kind,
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

fn selection(query: CardQuery) -> CardSelection {
    CardSelection {
        query,
        quantity: Quantity::Exactly(1),
        chooser: Chooser::default(),
        visibility: SelectionVisibility::default(),
        distinct_by: Distinctness::default(),
    }
}

fn choose_character() -> ObjectTarget {
    ObjectTarget::Select(Box::new(selection(query(Zone::Play, KindFilter::Character))))
}

fn triggered(trigger: TriggerExpr, effect: EffectExpr) -> TriggeredAbility {
    TriggeredAbility {
        id: None,
        name: None,
        text: None,
        trigger,
        triggers: Vec::new(),
        origin: None,
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect,
        usage_policy: UsagePolicy::default(),
    }
}

fn static_ability(modifier: StaticModifier) -> StaticAbility {
    StaticAbility {
        id: None,
        name: None,
        text: None,
        condition: None,
        duration: Duration::ThisTurn,
        modifier,
    }
}

fn gain_lore() -> EffectExpr {
    EffectExpr::GainLore {
        player: PlayerRef::You,
        amount: Box::new(ValueExpr::Fixed(1)),
        bind: None,
    }
}

fn draw_counting(count: ValueExpr) -> EffectExpr {
    EffectExpr::Draw { player: PlayerRef::You, count: Box::new(count), bind: None }
}

fn bind_named(name: &str, value: ValueExpr) -> EffectExpr {
    EffectExpr::Bind { name: binding(name), value: Box::new(value) }
}

#[test]
fn an_engine_synthesized_origin_is_rejected_on_card_authored_abilities() {
    let mut definition = character();
    let mut ability = triggered(TriggerExpr::ThisCardPlayed, gain_lore());
    ability.origin = Some(AbilityOrigin::Keyword(KeywordKind::Support));
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(ability))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ReservedAbilityOrigin]);
    assert!(diagnostics[0].message.contains("reserved"), "{}", diagnostics[0].message);
}

#[test]
fn an_optional_outcome_binding_resolves_for_later_clauses() {
    let optional = |bind_outcome: Option<BindingId>| EffectExpr::Optional {
        effect: Box::new(gain_lore()),
        bind_outcome,
    };

    let mut definition = character();
    definition.effects = vec![
        optional(Some(binding("outcome"))),
        draw_counting(ValueExpr::BoundValue(binding("outcome"))),
    ];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());

    // Without the bind_outcome the later read is never established.
    definition.effects =
        vec![optional(None), draw_counting(ValueExpr::BoundValue(binding("outcome")))];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );
}

#[test]
fn a_payment_binding_resolves_for_later_clauses() {
    let pay_then = |bind_payment: Option<BindingId>| EffectExpr::PayThen {
        cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(1))),
        effect: Box::new(EffectExpr::Sequence(vec![])),
        bind_payment,
    };

    let mut definition = character();
    definition.effects = vec![
        pay_then(Some(binding("payment"))),
        draw_counting(ValueExpr::BoundValue(binding("payment"))),
    ];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());

    definition.effects =
        vec![pay_then(None), draw_counting(ValueExpr::BoundValue(binding("payment")))];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );
}

#[test]
fn reveal_bindings_resolve_for_later_clauses() {
    let reveal = |bind: Option<BindingId>, per_player_bind: Option<BindingId>| EffectExpr::Reveal {
        from: RevealSource::Zone { zone: Zone::Hand, owner: PlayerRef::You },
        visibility: SelectionVisibility::Public,
        bind,
        per_player_bind,
    };

    let mut definition = character();
    definition.effects = vec![
        reveal(Some(binding("revealed")), Some(binding("per_player"))),
        draw_counting(ValueExpr::BoundValue(binding("revealed"))),
        draw_counting(ValueExpr::BoundValue(binding("per_player"))),
    ];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());

    definition.effects = vec![
        reveal(None, None),
        draw_counting(ValueExpr::BoundValue(binding("revealed"))),
        draw_counting(ValueExpr::BoundValue(binding("per_player"))),
    ];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding, DiagnosticCode::UnresolvedBinding]
    );
}

#[test]
fn printed_names_that_derive_to_nothing_have_no_duplicate_concerns() {
    // A printed name without a single alphanumeric character derives to no
    // ability ID, so two such names cannot collide on a derived ID.
    let mut definition = character();
    let named = |name: &str| {
        let mut ability = triggered(TriggerExpr::ThisCardPlayed, gain_lore());
        ability.name = Some(name.to_owned());
        AbilityExpr::Triggered(Box::new(ability))
    };
    definition.abilities = vec![named("..."), named("?!")];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn a_damage_source_reference_is_read_against_the_scope() {
    let damaging = |source: ReferenceExpr| EffectExpr::DealDamage {
        target: choose_character(),
        amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
        source: Some(Box::new(source)),
        bind: None,
    };

    let mut definition = character();
    definition.effects = vec![damaging(ReferenceExpr::Binding(binding("missing")))];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );

    // The card itself is a legal damage source on a character.
    definition.effects = vec![damaging(ReferenceExpr::Source)];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn legacy_guard_and_resolution_conditions_are_both_rejected() {
    let legacy = |guard: Option<ConditionExpr>, resolution: Option<ConditionExpr>| {
        let mut ability = triggered(TriggerExpr::ThisCardPlayed, gain_lore());
        ability.name = Some("LEGACY".to_owned());
        ability.guard = guard;
        ability.resolution_condition = resolution;
        AbilityExpr::Triggered(Box::new(ability))
    };
    let active = || Some(ConditionExpr::Predicate(Predicate::ControllerIsActive));

    let mut definition = character();
    definition.abilities = vec![legacy(active(), None), legacy(None, active())];
    let diagnostics = validate_authoring_shape(Path::new("cards/x.ron"), &definition);
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::LegacyAbilityCondition, DiagnosticCode::LegacyAbilityCondition]
    );
    assert!(diagnostics[0].message.contains("guard"), "{}", diagnostics[0].message);
}

#[test]
fn a_repeated_trigger_occurrence_is_reported() {
    let mut definition = character();
    let mut ability = triggered(TriggerExpr::ThisCardPlayed, gain_lore());
    ability.name = Some("DOUBLE".to_owned());
    ability.triggers =
        vec![TriggerExpr::ThisCardPlayed, TriggerExpr::EndOfTurn, TriggerExpr::ThisCardPlayed];
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(ability))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(
        codes(&diagnostics),
        vec![DiagnosticCode::DuplicateAbilityTrigger, DiagnosticCode::DuplicateAbilityTrigger]
    );

    // Distinct additional occurrences are legitimate.
    let mut definition = character();
    let mut ability = triggered(TriggerExpr::ThisCardPlayed, gain_lore());
    ability.name = Some("TWO OCCASIONS".to_owned());
    ability.triggers = vec![TriggerExpr::EndOfTurn, TriggerExpr::StartOfTurn];
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(ability))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn group_bindings_are_reference_checked() {
    let count_group =
        |group: GroupRef| ValueExpr::Count(Box::new(CountSource::Group(Box::new(group))));

    let mut definition = character();
    definition.effects =
        vec![bind_named("size", count_group(GroupRef::Binding(binding("missing"))))];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );

    definition.effects = vec![
        bind_named("group", ValueExpr::Fixed(1)),
        bind_named("size", count_group(GroupRef::Binding(binding("group")))),
    ];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());

    // An implicit per-player group carries no binding to resolve.
    definition.effects = vec![bind_named("size", count_group(GroupRef::AllPlayers))];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn query_stat_and_classification_filters_are_checked() {
    let select_with = |filter: CardQuery| {
        let mut definition = character();
        definition.effects = vec![EffectExpr::Select {
            selection: Box::new(selection(filter)),
            bind: binding("chosen"),
        }];
        validate_references(Path::new("cards/x.ron"), &definition)
    };

    let mut stat_query = query(Zone::Play, KindFilter::Character);
    stat_query.stat = Some(StatFilter {
        characteristic: Characteristic::Strength,
        op: ComparisonOp::Less,
        value: Box::new(ValueExpr::BoundValue(binding("missing"))),
    });
    assert_eq!(codes(&select_with(stat_query.clone())), vec![DiagnosticCode::UnresolvedBinding]);

    *stat_query.stat.as_mut().unwrap().value = ValueExpr::Fixed(2);
    assert_eq!(select_with(stat_query), Vec::new());

    let mut classified = query(Zone::Play, KindFilter::Character);
    classified.classifications = Some(vec![Classification::from_unchecked("Mystery".to_owned())]);
    assert_eq!(
        codes(&select_with(classified.clone())),
        vec![DiagnosticCode::InvalidClassification]
    );

    classified.classifications = Some(vec![Classification::from_unchecked("Dreamborn".to_owned())]);
    assert_eq!(select_with(classified), Vec::new());
}

#[test]
fn quest_triggers_reject_the_iterated_player_scope() {
    let quested = |player: Option<PlayerRef>| {
        triggered(TriggerExpr::CharacterQuested { card: None, player }, gain_lore())
    };

    let mut definition = character();
    definition.abilities =
        vec![AbilityExpr::Triggered(Box::new(quested(Some(PlayerRef::Iterated))))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    assert!(
        diagnostics[0].message.contains("quest triggers cannot scope to the iterated player"),
        "{}",
        diagnostics[0].message
    );

    definition.abilities = vec![AbilityExpr::Triggered(Box::new(quested(Some(PlayerRef::You))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn inked_card_triggers_reject_the_iterated_player_scope() {
    let inked = |inkwell: Option<PlayerRef>, card: Option<PlayerRef>| {
        triggered(TriggerExpr::CardInked { inkwell, card }, gain_lore())
    };

    // Neither the inkwell scope nor the inked-card scope can resolve the
    // iterated player at queue time, so each is rejected where it appears.
    for (ability, expected) in [
        (
            inked(Some(PlayerRef::Iterated), None),
            "inkwell triggers cannot scope to the iterated player",
        ),
        (
            inked(None, Some(PlayerRef::Iterated)),
            "inked-card triggers cannot scope to the iterated player",
        ),
    ] {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(ability))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
        assert!(diagnostics[0].message.contains(expected), "{}", diagnostics[0].message);
    }

    // Resolvable scopes validate clean.
    let mut definition = character();
    definition.abilities =
        vec![AbilityExpr::Triggered(Box::new(inked(Some(PlayerRef::You), Some(PlayerRef::You))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn payment_triggers_reject_the_iterated_player_scope() {
    let payment = |player: Option<PlayerRef>| {
        triggered(
            TriggerExpr::PaymentApplied {
                player,
                kind: PaymentKind::Ink,
                amount: PaymentAmountBound::AtMost(2),
            },
            gain_lore(),
        )
    };

    let mut definition = character();
    definition.abilities =
        vec![AbilityExpr::Triggered(Box::new(payment(Some(PlayerRef::Iterated))))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    assert!(
        diagnostics[0].message.contains("payment triggers cannot scope to the iterated player"),
        "{}",
        diagnostics[0].message
    );

    definition.abilities = vec![AbilityExpr::Triggered(Box::new(payment(Some(PlayerRef::You))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn challenge_declaration_triggers_require_a_character_source() {
    let declared = || {
        triggered(
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            },
            gain_lore(),
        )
    };

    let mut non_character = action();
    non_character.abilities = vec![AbilityExpr::Triggered(Box::new(declared()))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &non_character);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(
        diagnostics[0].message.contains("challenge-declaration roles"),
        "{}",
        diagnostics[0].message
    );

    let mut character_definition = character();
    character_definition.abilities = vec![AbilityExpr::Triggered(Box::new(declared()))];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );
}

#[test]
fn source_banished_triggers_require_a_character_source() {
    let banished = |source: BanishedCardSource| {
        triggered(
            TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter { source, ..Default::default() },
            },
            gain_lore(),
        )
    };

    let mut non_character = action();
    non_character.abilities =
        vec![AbilityExpr::Triggered(Box::new(banished(BanishedCardSource::Source)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &non_character);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(
        diagnostics[0].message.contains("source-banished triggers"),
        "{}",
        diagnostics[0].message
    );

    // A source-unrelated filter says nothing about the carrying kind.
    non_character.abilities =
        vec![AbilityExpr::Triggered(Box::new(banished(BanishedCardSource::Any)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &non_character), Vec::new());

    let mut character_definition = character();
    character_definition.abilities =
        vec![AbilityExpr::Triggered(Box::new(banished(BanishedCardSource::Source)))];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );
}

#[test]
fn reference_derived_names_are_invalid_in_banished_filters() {
    let banished_named = |mode: NameMatchMode| {
        triggered(
            TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    name: Some(NameFilter { name: String::new(), mode }),
                    ..Default::default()
                },
            },
            gain_lore(),
        )
    };

    let mut definition = character();
    definition.abilities = vec![AbilityExpr::Triggered(Box::new(banished_named(
        NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Source)),
    )))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    assert!(
        diagnostics[0].message.contains("reference-derived names"),
        "{}",
        diagnostics[0].message
    );

    definition.abilities =
        vec![AbilityExpr::Triggered(Box::new(banished_named(NameMatchMode::PrintedName)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn payment_reduction_targets_stay_in_non_play_zones_without_group_filters() {
    let reduction = |target: CardQuery| {
        static_ability(StaticModifier::PaymentReduction {
            target: PaymentReductionTarget::Cards(Box::new(target)),
            amount: Box::new(ValueExpr::Fixed(1)),
        })
    };

    let out_of_zone = query(Zone::Play, KindFilter::Any);
    let stacked = {
        let mut stacked = query(Zone::Hand, KindFilter::Any);
        stacked.stack_position = Some(StackPosition::Top);
        stacked
    };
    let grouped = {
        let mut grouped = query(Zone::Hand, KindFilter::Any);
        grouped.filter_group = Some(binding("group"));
        grouped
    };
    let iterated = {
        let mut iterated = query(Zone::Hand, KindFilter::Any);
        iterated.owner = PlayerRef::Iterated;
        iterated
    };

    for (target, expected_message) in [
        (out_of_zone, "non-play zone"),
        (stacked, "non-play zone"),
        (grouped, "non-play zone"),
        (iterated, "iterated player"),
    ] {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(reduction(target)))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
        assert!(diagnostics[0].message.contains(expected_message), "{}", diagnostics[0].message);
    }

    // A hand query with no stack position and no group filter is legal.
    let mut definition = character();
    definition.abilities =
        vec![AbilityExpr::Static(Box::new(reduction(query(Zone::Hand, KindFilter::Any))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn relational_challenge_prevention_requires_character_challengers() {
    let prevention = |challenger_kind: KindFilter| {
        static_ability(StaticModifier::PreventChallenge {
            challenger: Box::new(query(Zone::Play, challenger_kind)),
            protected: StaticTarget::Source,
        })
    };

    let mut definition = character();
    definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(KindFilter::Item)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(diagnostics[0].message.contains("character challengers"), "{}", diagnostics[0].message);

    for challenger_kind in [KindFilter::Character, KindFilter::Any] {
        definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(challenger_kind)))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
    }
}

#[test]
fn relational_challenge_prevention_allows_location_defenders() {
    let prevention = |protected: StaticTarget| {
        static_ability(StaticModifier::PreventChallenge {
            challenger: Box::new(query(Zone::Play, KindFilter::Character)),
            protected,
        })
    };

    // Locations can be challenged, so "your other locations can't be
    // challenged" is a legal relational prevention static (Set 4's
    // The Wall – Border Fortress).
    let other_locations = StaticTarget::Query(Box::new(query(Zone::Play, KindFilter::Location)));
    let mut definition = location();
    definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(other_locations)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

    // A static on a location may also protect itself via Source.
    definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(StaticTarget::Source)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

    // Items and actions are not challengeable defenders.
    for kind in [KindFilter::Item, KindFilter::Action] {
        definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(
            StaticTarget::Query(Box::new(query(Zone::Play, kind))),
        )))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
        assert!(
            diagnostics[0].message.contains("character or location defenders"),
            "{}",
            diagnostics[0].message
        );
    }
}

#[test]
fn permission_and_keyword_statics_require_character_targets() {
    let keyword_grant = |target: StaticTarget| {
        static_ability(StaticModifier::GrantKeyword { target, keyword: Keyword::Ward })
    };
    let prevention = |target: StaticTarget| {
        static_ability(StaticModifier::Prevent { target, permission: Permission::Quest })
    };

    let mut definition = character();
    definition.abilities = vec![AbilityExpr::Static(Box::new(keyword_grant(StaticTarget::Query(
        Box::new(query(Zone::Play, KindFilter::Item)),
    ))))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(
        diagnostics[0].message.contains("require character targets"),
        "{}",
        diagnostics[0].message
    );

    definition.abilities = vec![AbilityExpr::Static(Box::new(prevention(StaticTarget::Query(
        Box::new(query(Zone::Play, KindFilter::Item)),
    ))))];
    assert_eq!(
        codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::CharacterOnlyOperation]
    );

    // Character queries and the source itself are legitimate targets.
    definition.abilities = vec![AbilityExpr::Static(Box::new(keyword_grant(StaticTarget::Query(
        Box::new(query(Zone::Play, KindFilter::Character)),
    ))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
    definition.abilities = vec![AbilityExpr::Static(Box::new(keyword_grant(StaticTarget::Source)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn only_characters_can_receive_a_granted_keyword_effect() {
    let grant = |target: ObjectRef| EffectExpr::GrantKeyword {
        target,
        keyword: Keyword::Ward,
        duration: Duration::ThisTurn,
    };

    let mut non_character = action();
    non_character.effects = vec![grant(ObjectRef::ThisCard)];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &non_character);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(diagnostics[0].message.contains("granted keyword"), "{}", diagnostics[0].message);

    let mut character_definition = character();
    character_definition.effects = vec![grant(ObjectRef::ThisCard)];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );

    // A grant targeting a selection says nothing about the carrying kind.
    non_character.effects = vec![grant(ObjectRef::Select(Box::new(selection(query(
        Zone::Play,
        KindFilter::Character,
    )))))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &non_character), Vec::new());
}

#[test]
fn resist_is_a_character_only_keyword() {
    // An intrinsic Resist on a non-character kind fails with the
    // character-only diagnostic (CR 8.8.1 defines Resist for characters).
    let mut item_definition = item();
    item_definition.keywords = vec![Keyword::Resist(1)];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &item_definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(diagnostics[0].message.contains("character"), "{}", diagnostics[0].message);

    // An effect grant of Resist to a target that can select a
    // non-character is rejected the same way.
    let resist_grant = |kind: KindFilter| EffectExpr::GrantKeyword {
        target: ObjectRef::Select(Box::new(selection(query(Zone::Play, kind)))),
        keyword: Keyword::Resist(1),
        duration: Duration::UntilStartOfNextTurn(PlayerRef::You),
    };
    for grantable in [KindFilter::Any, KindFilter::Item] {
        let mut character_definition = character();
        character_definition.effects = vec![resist_grant(grantable)];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &character_definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
        assert!(
            diagnostics[0].message.contains("Resist can only be granted to characters"),
            "{}",
            diagnostics[0].message
        );
    }

    // A character-targeted grant is the supported shape.
    let mut character_definition = character();
    character_definition.effects = vec![resist_grant(KindFilter::Character)];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );
}

#[test]
fn a_granted_resist_instance_must_be_positive() {
    let static_grant = |amount: i32| {
        static_ability(StaticModifier::GrantKeyword {
            target: StaticTarget::Source,
            keyword: Keyword::Resist(amount),
        })
    };
    let mut definition = character();
    definition.abilities = vec![AbilityExpr::Static(Box::new(static_grant(0)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidKeywordParameter]);

    let effect_grant = |amount: i32| EffectExpr::GrantKeyword {
        target: ObjectRef::ThisCard,
        keyword: Keyword::Resist(amount),
        duration: Duration::ThisTurn,
    };
    definition.abilities = Vec::new();
    definition.effects = vec![effect_grant(-1)];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidKeywordParameter]);
    assert!(diagnostics[0].message.contains("-1"), "{}", diagnostics[0].message);
}

#[test]
fn actions_cannot_banish_themselves_as_permanents() {
    let banish = |target: ObjectTarget| EffectExpr::Banish { target, bind: None };

    let mut non_character = action();
    non_character.effects = vec![banish(ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &non_character);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(
        diagnostics[0].message.contains("cannot banish themselves"),
        "{}",
        diagnostics[0].message
    );

    // Items have a permanent ready state, so a self-banish is theirs to make.
    let mut item_definition = item();
    item_definition.effects = vec![banish(ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &item_definition), Vec::new());

    // Referencing another card or an inline selection is not a self-banish.
    non_character.effects =
        vec![banish(ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringCard)))];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &non_character), Vec::new());
    non_character.effects = vec![banish(choose_character())];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &non_character), Vec::new());
}

#[test]
fn this_card_cannot_be_a_damage_source_without_a_damage_pool() {
    let damaging = |source: Option<Box<ReferenceExpr>>| EffectExpr::DealDamage {
        target: choose_character(),
        amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
        source,
        bind: None,
    };

    let mut item_definition = item();
    item_definition.effects = vec![damaging(Some(Box::new(ReferenceExpr::Source)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &item_definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(
        diagnostics[0].message.contains("cannot be a damage source"),
        "{}",
        diagnostics[0].message
    );

    // Sourceless damage and a character's own source are both legal.
    item_definition.effects = vec![damaging(None)];
    assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &item_definition), Vec::new());
    let mut character_definition = character();
    character_definition.effects = vec![damaging(Some(Box::new(ReferenceExpr::Source)))];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );
}

#[test]
fn only_characters_carry_a_damage_pool() {
    let put_damage = |target: ObjectTarget| EffectExpr::PutDamage {
        target,
        amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
        bind: None,
    };

    let mut item_definition = item();
    item_definition.effects =
        vec![put_damage(ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)))];
    let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &item_definition);
    assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    assert!(diagnostics[0].message.contains("damage pool"), "{}", diagnostics[0].message);

    let mut character_definition = character();
    character_definition.effects =
        vec![put_damage(ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)))];
    assert_eq!(
        validate_kind_semantics(Path::new("cards/x.ron"), &character_definition),
        Vec::new()
    );
}

#[test]
fn static_modifier_amounts_are_read_continuously() {
    // A static's amount re-evaluates continuously but still reads no effect
    // bindings: a static has no effect scope to resolve them from.
    let modifier = |amount: ValueExpr| {
        static_ability(StaticModifier::Characteristic {
            target: StaticTarget::Source,
            characteristic: ModifierCharacteristic::Strength,
            operation: ModifierOperation::Add,
            amount: Box::new(amount),
        })
    };

    let mut definition = character();
    definition.abilities =
        vec![AbilityExpr::Static(Box::new(modifier(ValueExpr::BoundValue(binding("missing")))))];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );

    definition.abilities = vec![AbilityExpr::Static(Box::new(modifier(ValueExpr::Fixed(1))))];
    assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
}

#[test]
fn effect_steps_may_only_be_read_after_they_resolve() {
    let mut definition = character();
    definition.effects = vec![EffectExpr::Draw {
        player: PlayerRef::You,
        count: Box::new(ValueExpr::ActualOutcome {
            effect: EffectStepId::new(2),
            metric: OutcomeMetric::AmountRemoved,
        }),
        bind: None,
    }];
    assert_eq!(
        codes(&validate_references(Path::new("cards/x.ron"), &definition)),
        vec![DiagnosticCode::UnresolvedBinding]
    );
}

#[test]
fn resolved_and_current_modifier_amounts_are_both_read() {
    for timing in [
        ValueTiming::Resolved(Box::new(ValueExpr::BoundValue(binding("missing")))),
        ValueTiming::Current(Box::new(ValueExpr::BoundValue(binding("missing")))),
    ] {
        let mut definition = character();
        definition.effects = vec![EffectExpr::ApplyModifier {
            target: ObjectRef::ThisCard,
            characteristic: ModifierCharacteristic::Strength,
            amount: timing,
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,
            unless: None,
        }];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::UnresolvedBinding]
        );
    }
}
