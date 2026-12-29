//! Semantic validation of kind-specific operations.
//!
//! The rules engine never silently no-ops an operation a card kind cannot
//! perform. Where the target of an operation is statically known — the
//! card's own `Source`/`ThisCard` references — validation rejects
//! character-only operations on actions and items before the runtime ever
//! sees them. Targets behind bindings are resolved by the binding-reference
//! pass; their kinds are only known at runtime.

use std::collections::BTreeSet;
use std::path::Path;

use lorcana_core::expression::ability::{
    PaymentReductionTarget, Permission, StaticModifier, StaticTarget,
};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, ChallengeDeclarationParticipation, ChallengeParticipation,
    Duration, EventQuery, HereSubject, KindFilter, NameMatchMode, PlayerRef, SelectionExpr, Zone,
};
use lorcana_core::expression::{
    AbilityExpr, AbilityId, CountSource, EffectExpr, GroupRef, ModifierCharacteristic, ObjectRef,
    ObjectTarget, PlayOptionKind, ReferenceExpr, RevealSource, TriggerExpr, TriggeredAbility,
    ValueExpr,
};
use lorcana_core::schema::{CardDefinition, CardKind};

use crate::diagnostics::{Diagnostic, DiagnosticCode};

/// Validates kind-specific semantics of one card definition.
#[must_use]
pub fn validate_kind_semantics(path: &Path, definition: &CardDefinition) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let context = KindContext::of(definition);
    validate_keywords(path, context, definition, &mut diagnostics);
    validate_play_options(path, definition, &mut diagnostics);

    // Costs are validated with the same shape walk as effects
    // (docs/card-schema.md): a Shift keyword's cost starts from an empty
    // scope because a cost cannot read effect bindings.
    for keyword in &definition.keywords {
        if let Keyword::Shift { cost, .. } = keyword {
            read_cost(path, cost, &Scope::default(), &mut diagnostics);
        }
    }

    for ability in &definition.abilities {
        match ability {
            AbilityExpr::Triggered(triggered) => {
                for trigger in triggered.trigger_occurrences() {
                    validate_trigger(path, context, trigger, &mut diagnostics);
                }
                validate_ability_triggers(path, triggered, &mut diagnostics);
                if triggered.origin.is_some() {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::ReservedAbilityOrigin,
                        path,
                        "`origin` is reserved for engine-synthesized abilities",
                    ));
                }
                walk_effect(path, context, &triggered.effect, &mut diagnostics);
            }
            AbilityExpr::Activated(activated) => {
                // The activated cost is validated before the effect, from
                // an empty scope: a cost cannot read effect bindings.
                read_cost(path, &activated.cost, &Scope::default(), &mut diagnostics);
                walk_effect(path, context, &activated.effect, &mut diagnostics);
            }
            AbilityExpr::Static(static_ability) => {
                check_static_modifier(path, context, &static_ability.modifier, &mut diagnostics);
                check_entry_marker_shape(path, static_ability, &mut diagnostics);
            }
            AbilityExpr::Replacement(replacement) => {
                walk_effect(path, context, &replacement.effect, &mut diagnostics);
            }
            AbilityExpr::Unencoded { name, .. } => {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::UnencodedAbility,
                    path,
                    format!("ability {name:?} is not encoded yet"),
                ));
            }
        }
    }
    for effect in &definition.effects {
        walk_effect(path, context, effect, &mut diagnostics);
    }
    diagnostics
}

/// Bindings and effect steps that earlier clauses have established and
/// later clauses may read.
#[derive(Clone, Default)]
struct Scope {
    bindings: BTreeSet<String>,
    /// Effect steps `0..steps_available` are established in the enclosing
    /// sequence.
    steps_available: u32,
}

impl Scope {
    fn resolve(&self, binding: &BindingId) -> Option<&String> {
        self.bindings.get(binding.as_str())
    }

    fn insert(&mut self, binding: &BindingId) {
        self.bindings.insert(binding.as_str().to_owned());
    }
}

/// Walks one clause: reads are checked against the current scope, child
/// branches run on scope copies so their writes stay local, and bindings
/// this clause establishes become visible only to later clauses.
fn walk_clause(
    path: &Path,
    effect: &EffectExpr,
    scope: &mut Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    read_effect(path, effect, scope, diagnostics);
    match effect {
        EffectExpr::Sequence(clauses) => {
            let saved_steps = scope.steps_available;
            for (index, clause) in clauses.iter().enumerate() {
                scope.steps_available = u32::try_from(index).unwrap_or(u32::MAX);
                walk_clause(path, clause, scope, diagnostics);
            }
            scope.steps_available = saved_steps;
        }
        EffectExpr::Optional { effect, bind_outcome } => {
            let mut inner = scope.clone();
            walk_clause(path, effect, &mut inner, diagnostics);
            if let Some(binding) = bind_outcome {
                scope.insert(binding);
            }
        }
        EffectExpr::If { then_effect, else_effect, .. } => {
            let mut then_scope = scope.clone();
            walk_clause(path, then_effect, &mut then_scope, diagnostics);
            if let Some(else_effect) = else_effect {
                let mut else_scope = scope.clone();
                walk_clause(path, else_effect, &mut else_scope, diagnostics);
            }
        }
        EffectExpr::ChooseOne { modes, .. } | EffectExpr::ChooseModes { modes, .. } => {
            for mode in modes {
                let mut mode_scope = scope.clone();
                walk_clause(path, mode, &mut mode_scope, diagnostics);
            }
        }
        EffectExpr::PhasedForEachPlayer { phases, .. } => {
            for phase in phases {
                let mut phase_scope = scope.clone();
                walk_clause(path, phase, &mut phase_scope, diagnostics);
            }
        }
        EffectExpr::PayThen { cost, effect, bind_payment } => {
            // The cost is paid before the dependent clause resolves, so its
            // declared payment bindings are established by the time the
            // clause runs (CR 6.1.5.1) — the same rationale as the
            // activated-ability arm below.
            let mut inner = scope.clone();
            collect_cost_bindings(cost, &mut inner);
            walk_clause(path, effect, &mut inner, diagnostics);
            if let Some(binding) = bind_payment {
                scope.insert(binding);
            }
        }
        EffectExpr::ForEachPlayer { effect, per_player_bind, .. } => {
            let mut inner = scope.clone();
            walk_clause(path, effect, &mut inner, diagnostics);
            if let Some(binding) = per_player_bind {
                scope.insert(binding);
            }
        }
        EffectExpr::CreateTrigger { effect, .. } | EffectExpr::CreateReplacement { effect, .. } => {
            let mut inner = scope.clone();
            walk_clause(path, effect, &mut inner, diagnostics);
        }
        EffectExpr::Bind { name, .. }
        | EffectExpr::Select { bind: name, .. }
        | EffectExpr::SelectPlayers { bind: Some(name), .. }
        | EffectExpr::MoveReferencedCards { bind: Some(name), .. }
        | EffectExpr::MoveCards { bind: Some(name), .. }
        | EffectExpr::MoveToLocation { bind: Some(name), .. }
        | EffectExpr::Draw { bind: Some(name), .. }
        | EffectExpr::DrawCardOwners { bind: Some(name), .. }
        | EffectExpr::GainLore { bind: Some(name), .. }
        | EffectExpr::LoseLore { bind: Some(name), .. }
        | EffectExpr::Exert { bind: Some(name), .. }
        | EffectExpr::DealDamage { bind: Some(name), .. }
        | EffectExpr::PutDamage { bind: Some(name), .. }
        | EffectExpr::RemoveDamage { bind: Some(name), .. }
        | EffectExpr::MoveDamage { bind: Some(name), .. }
        | EffectExpr::Discard { bind: Some(name), .. }
        | EffectExpr::Banish { bind: Some(name), .. }
        | EffectExpr::LookAt { bind: name, .. }
        | EffectExpr::Search { bind: Some(name), .. } => {
            scope.insert(name);
        }
        EffectExpr::Reveal { bind, per_player_bind, .. } => {
            if let Some(binding) = bind {
                scope.insert(binding);
            }
            if let Some(binding) = per_player_bind {
                scope.insert(binding);
            }
        }
        _ => {}
    }
}

/// Collects the payment bindings a cost declares: a `DiscardBound` or
/// `BanishBound` leaf names the payment its resources are recorded under,
/// and the paying ability's effect may read those names.
fn collect_cost_bindings(cost: &lorcana_core::expression::cost::CostExpr, scope: &mut Scope) {
    use lorcana_core::expression::cost::CostExpr;
    match cost {
        CostExpr::All(costs) | CostExpr::OneOf(costs) => {
            for inner in costs {
                collect_cost_bindings(inner, scope);
            }
        }
        CostExpr::DiscardBound { bind, .. } | CostExpr::BanishBound { bind, .. } => {
            scope.insert(bind);
        }
        _ => {}
    }
}

/// Validates every effect and ability of one definition for unresolved
/// references: binding and effect-step references against the scoped
/// clauses, and ability grants against the abilities the definition
/// carries. Action effects resolve as one ordered sequence of clauses;
/// each ability starts from an empty scope because trigger guards read no
/// bindings — except an activated ability's cost, whose declared payment
/// bindings are established before the effect resolves.
#[must_use]
pub fn validate_references(path: &Path, definition: &CardDefinition) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut defined_abilities: BTreeSet<String> = BTreeSet::new();
    for ability in &definition.abilities {
        let (explicit, name) = match ability {
            AbilityExpr::Triggered(triggered) => (triggered.id.as_ref(), triggered.name.as_deref()),
            AbilityExpr::Activated(activated) => (Some(&activated.id), activated.name.as_deref()),
            AbilityExpr::Static(static_ability) => {
                (static_ability.id.as_ref(), static_ability.name.as_deref())
            }
            AbilityExpr::Replacement(replacement) => {
                (replacement.id.as_ref(), replacement.name.as_deref())
            }
            // A placeholder is named but carries no addressable encoding.
            AbilityExpr::Unencoded { .. } => (None, None),
        };
        // An ability is addressable by its explicit ID and by the ID
        // derived from its printed name.
        if let Some(id) = explicit {
            defined_abilities.insert(id.as_str().to_owned());
        }
        if let Some(derived) = name.and_then(|value| AbilityId::from_name(value).ok()) {
            defined_abilities.insert(derived.as_str().to_owned());
        }
    }
    // Two abilities printing the same name cannot both be addressed by the
    // derived ID.
    let mut printed_names: BTreeSet<String> = BTreeSet::new();
    for ability in &definition.abilities {
        let name = match ability {
            AbilityExpr::Triggered(triggered) => triggered.name.as_deref(),
            AbilityExpr::Activated(activated) => activated.name.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.name.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.name.as_deref(),
            AbilityExpr::Unencoded { name, .. } => Some(name.as_str()),
        };
        if let Some(name) = name {
            // A printed name that derives to nothing has no duplicate
            // concerns; the name-only check above already ran.
            if let Ok(derived) = AbilityId::from_name(name) {
                if !printed_names.insert(derived.as_str().to_owned()) {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::DuplicateAbilityName,
                        path,
                        format!("the ability name {name:?} is printed twice"),
                    ));
                }
            }
        }
    }
    for ability in &definition.abilities {
        match ability {
            AbilityExpr::Triggered(triggered) => {
                walk_clause_in_sequence(path, &triggered.effect, &mut diagnostics);
                check_grants(path, &triggered.effect, &defined_abilities, &mut diagnostics);
                // A condition is checked outside the effect sequence and
                // reads no effect bindings, so it starts from an empty
                // scope.
                if let Some(condition) = &triggered.condition {
                    read_condition(path, condition, &Scope::default(), &mut diagnostics);
                }
                if let Some(condition) = &triggered.guard {
                    read_condition(path, condition, &Scope::default(), &mut diagnostics);
                }
                if let Some(condition) = &triggered.resolution_condition {
                    read_condition(path, condition, &Scope::default(), &mut diagnostics);
                }
            }
            AbilityExpr::Activated(activated) => {
                // The cost is paid before the effect resolves, so its
                // declared payment bindings are established by the time any
                // effect clause runs.
                let mut scope = Scope::default();
                collect_cost_bindings(&activated.cost, &mut scope);
                walk_clause(path, &activated.effect, &mut scope, &mut diagnostics);
                check_grants(path, &activated.effect, &defined_abilities, &mut diagnostics);
            }
            AbilityExpr::Static(static_ability) => {
                // A static's condition, target query, and amount
                // re-evaluate continuously; they read no effect bindings.
                if let Some(condition) = &static_ability.condition {
                    read_condition(path, condition, &Scope::default(), &mut diagnostics);
                }
                read_static_modifier(path, &static_ability.modifier, &mut diagnostics);
                check_static_ability_grant(
                    path,
                    definition,
                    &static_ability.modifier,
                    &mut diagnostics,
                );
                let scope = Scope::default();
                read_duration(path, &static_ability.duration, &scope, &mut diagnostics);
            }
            AbilityExpr::Replacement(replacement) => {
                read_replacement_condition(
                    path,
                    &replacement.applies_to,
                    &Scope::default(),
                    &mut diagnostics,
                );
                walk_clause_in_sequence(path, &replacement.effect, &mut diagnostics);
                check_grants(path, &replacement.effect, &defined_abilities, &mut diagnostics);
                let scope = Scope::default();
                read_duration(path, &replacement.duration, &scope, &mut diagnostics);
            }
            // Placeholders carry no addressable encoding.
            AbilityExpr::Unencoded { .. } => {}
        }
    }
    // Action effects resolve as one ordered sequence of clauses, so each
    // root clause may read the bindings and steps of earlier roots.
    let mut scope = Scope::default();
    for (index, effect) in definition.effects.iter().enumerate() {
        scope.steps_available = u32::try_from(index).unwrap_or(u32::MAX);
        walk_clause(path, effect, &mut scope, &mut diagnostics);
        check_grants(path, effect, &defined_abilities, &mut diagnostics);
    }
    diagnostics
}

/// A static grant names a grant payload the same definition carries: an
/// activated ability addressed by its explicit id, resolved from this card
/// at activation time.
fn check_static_ability_grant(
    path: &Path,
    definition: &CardDefinition,
    modifier: &StaticModifier,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let StaticModifier::GrantAbility { ability, .. } = modifier else { return };
    let payload_is_activated = definition.abilities.iter().any(|candidate| {
        let AbilityExpr::Activated(activated) = candidate else { return false };
        lorcana_core::expression::ability::effective_ability_id(
            Some(&activated.id),
            activated.name.as_deref(),
        )
        .as_ref()
            == Some(ability)
    });
    if !payload_is_activated {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::UnresolvedAbilityReference,
            path,
            format!(
                "static grant references ability {:?}, which the definition does not carry as an activated ability",
                ability.as_str()
            ),
        ));
    }
}

/// Whether every ability grant in the clause tree names an ability the
/// definition carries.
fn check_grants(
    path: &Path,
    effect: &EffectExpr,
    defined: &BTreeSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match effect {
        EffectExpr::GrantAbility { ability, .. } => {
            if !defined.contains(ability.as_str()) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::UnresolvedAbilityReference,
                    path,
                    format!(
                        "grant references ability {:?}, which the definition does not carry",
                        ability.as_str()
                    ),
                ));
            }
        }
        EffectExpr::Sequence(clauses) | EffectExpr::ChooseOne { modes: clauses, .. } => {
            for clause in clauses {
                check_grants(path, clause, defined, diagnostics);
            }
        }
        EffectExpr::ChooseModes { modes, .. }
        | EffectExpr::PhasedForEachPlayer { phases: modes, .. } => {
            for clause in modes {
                check_grants(path, clause, defined, diagnostics);
            }
        }
        EffectExpr::Optional { effect, .. }
        | EffectExpr::PayThen { effect, .. }
        | EffectExpr::ForEachPlayer { effect, .. }
        | EffectExpr::CreateTrigger { effect, .. }
        | EffectExpr::CreateReplacement { effect, .. } => {
            check_grants(path, effect, defined, diagnostics);
        }
        EffectExpr::If { then_effect, else_effect, .. } => {
            check_grants(path, then_effect, defined, diagnostics);
            if let Some(else_effect) = else_effect {
                check_grants(path, else_effect, defined, diagnostics);
            }
        }
        _ => {}
    }
}

/// Walks a single-clause root (an ability effect) with an empty starting
/// scope.
fn walk_clause_in_sequence(path: &Path, effect: &EffectExpr, diagnostics: &mut Vec<Diagnostic>) {
    let mut scope = Scope::default();
    walk_clause(path, effect, &mut scope, diagnostics);
}

/// Checks the direct reads of one effect clause against the scope. Child
/// clauses are checked by [`walk_clause`] as it recurses.
fn read_effect(path: &Path, effect: &EffectExpr, scope: &Scope, diagnostics: &mut Vec<Diagnostic>) {
    match effect {
        EffectExpr::ApplyModifier { target, amount, duration, .. } => {
            read_object_ref(path, target, scope, diagnostics);
            read_value(
                path,
                match amount {
                    lorcana_core::expression::effects::ValueTiming::Resolved(value)
                    | lorcana_core::expression::effects::ValueTiming::Current(value) => value,
                },
                scope,
                diagnostics,
            );
            read_duration(path, duration, scope, diagnostics);
        }
        EffectExpr::GrantAbility { target, duration, .. }
        | EffectExpr::GrantKeyword { target, duration, .. }
        | EffectExpr::GrantPermission { target, duration, .. } => {
            read_object_ref(path, target, scope, diagnostics);
            read_duration(path, duration, scope, diagnostics);
        }
        EffectExpr::DrawCardOwners { of, count, .. } => {
            read_reference(path, of, scope, diagnostics);
            read_value(path, count, scope, diagnostics);
        }
        EffectExpr::PlayCards { restrictions, .. } => {
            if let Some(binding) = &restrictions.at_most_cost_of {
                check_resolved(path, binding, scope, diagnostics);
            }
        }
        EffectExpr::CreateTrigger { carry_bindings, .. } => {
            // The carried bindings are snapshotted at creation, so every
            // name must already be established by an earlier clause.
            for binding in carry_bindings {
                check_resolved(path, binding, scope, diagnostics);
            }
        }
        // Only a conditional reduction carries anything to validate: the
        // condition re-evaluates at quotation time, outside the effect
        // sequence and without a resolution context, so it reads no effect
        // bindings and is validated from an empty scope, like ability
        // conditions. An unconditional reduction has nothing to validate.
        EffectExpr::CreatePaymentReduction { condition: Some(condition), .. } => {
            read_condition(path, condition, &Scope::default(), diagnostics);
        }
        EffectExpr::Exert { target, .. } | EffectExpr::Ready { target, .. } => {
            read_object_ref(path, target, scope, diagnostics);
        }
        EffectExpr::Banish { target, .. }
        | EffectExpr::PutDamage { target, .. }
        | EffectExpr::RemoveDamage { target, .. } => {
            read_object_target(path, target, scope, diagnostics);
        }
        EffectExpr::DealDamage { target, source, .. } => {
            read_object_target(path, target, scope, diagnostics);
            if let Some(source) = source {
                read_reference(path, source, scope, diagnostics);
            }
        }
        EffectExpr::MoveDamage { from, to, .. } => {
            read_object_target(path, from, scope, diagnostics);
            read_object_target(path, to, scope, diagnostics);
        }
        EffectExpr::GainLore { amount, .. } | EffectExpr::LoseLore { amount, .. } => {
            read_value(path, amount, scope, diagnostics);
        }
        EffectExpr::Draw { count, .. } => {
            read_value(path, count, scope, diagnostics);
        }
        EffectExpr::Bind { value, .. } => {
            read_value(path, value, scope, diagnostics);
        }
        EffectExpr::Select { selection, .. }
        | EffectExpr::MoveCards { selection, .. }
        | EffectExpr::Discard { selection, .. } => {
            read_selection(path, selection, scope, diagnostics);
        }
        EffectExpr::RecordChosen { cards } => {
            // The chosen-cards binding must already be established by the
            // selection that precedes the recording clause.
            check_resolved(path, cards, scope, diagnostics);
        }
        EffectExpr::MoveReferencedCards { reference, .. } => {
            read_reference(path, reference, scope, diagnostics);
        }
        EffectExpr::MoveToLocation { characters, destination, .. } => {
            read_object_ref(path, characters, scope, diagnostics);
            read_object_ref(path, destination, scope, diagnostics);
        }
        EffectExpr::Search { query, .. } => {
            read_query(path, query, scope, diagnostics);
        }
        EffectExpr::Reveal { from, .. } | EffectExpr::LookAt { from, .. } => {
            read_reveal_source(path, from, scope, diagnostics);
        }
        EffectExpr::If { condition, .. } => {
            read_condition(path, condition, scope, diagnostics);
        }
        EffectExpr::PayThen { cost, .. } => {
            read_cost(path, cost, scope, diagnostics);
        }
        EffectExpr::SelectPlayers { selection, .. } => {
            read_player_selection(path, selection, scope, diagnostics);
        }
        _ => {}
    }
}

/// Validates the authoring shape a current-version card file must use:
/// every card-authored ability carries its printed name, triggered
/// abilities use the single timed `condition` instead of the legacy pair,
/// a song lists no Sing play option (its song kind provides it), and only
/// an action stores rules text outside its abilities. Runs on the authored
/// definition before load-time expansion derives the Sing option.
#[must_use]
pub fn validate_authoring_shape(path: &Path, definition: &CardDefinition) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (index, ability) in definition.abilities.iter().enumerate() {
        let (kind, named) = match ability {
            AbilityExpr::Triggered(triggered) => {
                if triggered.guard.is_some() || triggered.resolution_condition.is_some() {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::LegacyAbilityCondition,
                        path,
                        format!(
                            "ability {index} uses the legacy `guard`/`resolution_condition` \
                             pair; use `condition` with a `condition_timing` \
                             (`lorcana-cli migrate` rewrites version-1 files)"
                        ),
                    ));
                }
                ("triggered", triggered.name.is_some())
            }
            AbilityExpr::Activated(activated) => ("activated", activated.name.is_some()),
            AbilityExpr::Static(static_ability) => ("static", static_ability.name.is_some()),
            AbilityExpr::Replacement(replacement) => ("replacement", replacement.name.is_some()),
            AbilityExpr::Unencoded { .. } => ("unencoded", true),
        };
        if !named {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::MissingAbilityName,
                path,
                format!("{kind} ability {index} has no `name`"),
            ));
        }
    }
    if matches!(definition.kind, CardKind::Action { song: true })
        && definition.play_options.iter().any(|option| option.kind == PlayOptionKind::Sing)
    {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::RedundantPlayOption,
            path,
            "songs are singable by their song kind; remove the explicit Sing play option",
        ));
    }
    let has_shift_keyword =
        definition.keywords.iter().any(|keyword| matches!(keyword, Keyword::Shift { .. }));
    let has_explicit_shift_option = definition
        .play_options
        .iter()
        .any(|option| matches!(option.kind, PlayOptionKind::Shift { .. }));
    if has_shift_keyword && has_explicit_shift_option {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::RedundantPlayOption,
            path,
            "a Shift character shifts by its keyword; remove the explicit Shift play option",
        ));
    }
    if !has_shift_keyword && has_explicit_shift_option {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::ShiftOptionWithoutKeyword,
            path,
            "a Shift play option requires the Shift keyword on the same definition",
        ));
    }
    if !matches!(definition.kind, CardKind::Action { .. }) && !definition.text.is_empty() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::MisplacedCardText,
            path,
            "only an action stores rules text on the definition; ability text belongs \
             on its ability and reminder text is generated",
        ));
    }
    diagnostics
}

/// The additional `triggers` list must not repeat the primary trigger or
/// itself: a repeated occurrence would queue twice for the same event with
/// no printed wording behind it.
fn validate_ability_triggers(
    path: &Path,
    triggered: &TriggeredAbility,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: Vec<&TriggerExpr> = vec![&triggered.trigger];
    for trigger in &triggered.triggers {
        if seen.contains(&trigger) {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::DuplicateAbilityTrigger,
                path,
                "the same trigger is listed more than once on this ability",
            ));
        }
        seen.push(trigger);
    }
}

fn read_object_ref(
    path: &Path,
    target: &ObjectRef,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match target {
        ObjectRef::Binding(binding) | ObjectRef::PerPlayer(binding) => {
            check_resolved(path, binding, scope, diagnostics);
        }
        ObjectRef::Select(selection) => {
            // An inline selection is its own binding: it is used by exactly
            // this effect and cannot be referenced by name later.
            read_selection(path, selection, scope, diagnostics);
        }
        ObjectRef::Source
        | ObjectRef::ThisCard
        | ObjectRef::TriggeringChallengeBanisher
        | ObjectRef::TriggeringCard => {}
    }
}

fn read_object_target(
    path: &Path,
    target: &ObjectTarget,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match target {
        ObjectTarget::Referenced(reference) => {
            read_object_ref(path, reference, scope, diagnostics);
        }
        ObjectTarget::Select(selection) => {
            read_selection(path, selection, scope, diagnostics);
        }
    }
}

fn read_reference(
    path: &Path,
    reference: &ReferenceExpr,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match reference {
        ReferenceExpr::Binding(binding)
        | ReferenceExpr::RemainderOf(binding)
        | ReferenceExpr::PaidWith(binding)
        | ReferenceExpr::CardsUnder(binding) => {
            check_resolved(path, binding, scope, diagnostics);
        }
        ReferenceExpr::LastKnown(inner) => {
            read_reference(path, inner, scope, diagnostics);
        }
        ReferenceExpr::Source
        | ReferenceExpr::Controller
        | ReferenceExpr::TriggeringCard
        | ReferenceExpr::TriggeringPlayer
        | ReferenceExpr::ThisCard
        | ReferenceExpr::AffectedBy(_) => {}
    }
}

fn read_value(path: &Path, value: &ValueExpr, scope: &Scope, diagnostics: &mut Vec<Diagnostic>) {
    match value {
        ValueExpr::Count(source) => match &**source {
            CountSource::Query(query) => read_query(path, query, scope, diagnostics),
            CountSource::Group(group) => read_group(path, group, scope, diagnostics),
        },
        ValueExpr::Sum { group, .. } | ValueExpr::CountDistinct { group, .. } => {
            read_group(path, group, scope, diagnostics);
        }
        ValueExpr::Stat { of, .. } | ValueExpr::DamageOn { of } => {
            read_reference(path, of, scope, diagnostics);
        }
        ValueExpr::PlayerLore(player) => match player {
            // Only single-player scopes can resolve: `You` is the
            // evaluating controller and `Iterated` is threaded through
            // per-player iteration; anything else has no single answer.
            PlayerRef::You | PlayerRef::Iterated => {}
            _ => diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidValuePlayerScope,
                path,
                "player-lore values must name a single player: You or the iterated player",
            )),
        },
        ValueExpr::BoundValue(binding) => {
            check_resolved(path, binding, scope, diagnostics);
        }
        ValueExpr::Add(left, right)
        | ValueExpr::Subtract(left, right)
        | ValueExpr::Max(left, right)
        | ValueExpr::Min(left, right) => {
            read_value(path, left, scope, diagnostics);
            read_value(path, right, scope, diagnostics);
        }
        ValueExpr::Conditional { condition, then_value, else_value } => {
            read_condition(path, condition, scope, diagnostics);
            read_value(path, then_value, scope, diagnostics);
            read_value(path, else_value, scope, diagnostics);
        }
        ValueExpr::MaxStatInQuery { query, .. } | ValueExpr::MaxPlayerCount { query } => {
            read_query(path, query, scope, diagnostics);
        }
        ValueExpr::PrintedCost(reference) => {
            read_reference(path, reference, scope, diagnostics);
        }
        // The proposed amount reads the replacement pipeline's scope, not
        // any binding or reference; the triggering-event amount reads the
        // event log through the scope; the rest carry no references.
        ValueExpr::EventCount(query) | ValueExpr::EventExists(query) => {
            if let EventQuery::CountEvents { except: Some(reference), .. } = query {
                read_reference(path, reference, scope, diagnostics);
            }
        }
        ValueExpr::Fixed(_) | ValueExpr::ProposedEventAmount | ValueExpr::TriggeringEventAmount => {
        }
        ValueExpr::ActualOutcome { effect, .. } => {
            if effect.get() >= scope.steps_available {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::UnresolvedBinding,
                    path,
                    format!("effect step {} has not resolved yet in this sequence", effect.get()),
                ));
            }
        }
    }
}

fn read_group(path: &Path, group: &GroupRef, scope: &Scope, diagnostics: &mut Vec<Diagnostic>) {
    if let GroupRef::Binding(binding) = group {
        check_resolved(path, binding, scope, diagnostics);
    }
}

/// Reads a duration: a `While` duration re-evaluates its condition, so it
/// may reference bindings; other durations carry no references.
fn read_duration(
    path: &Path,
    duration: &Duration,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Duration::While(condition) = duration {
        read_condition(path, condition, scope, diagnostics);
    }
}

/// Reads a continuous static modifier: its target query and amount are
/// re-evaluated continuously and may reference bindings.
fn read_static_modifier(path: &Path, modifier: &StaticModifier, diagnostics: &mut Vec<Diagnostic>) {
    let scope = Scope::default();
    match modifier {
        StaticModifier::Characteristic { target, amount, .. }
        | StaticModifier::SingingCost { target, amount } => {
            read_static_target(path, target, &scope, diagnostics);
            read_value(path, amount, &scope, diagnostics);
        }
        StaticModifier::PaymentReduction { target, amount, .. } => {
            match target {
                PaymentReductionTarget::Cards(query) => {
                    read_query(path, query, &scope, diagnostics);
                }
                PaymentReductionTarget::ThisCard => {}
            }
            read_value(path, amount, &scope, diagnostics);
        }
        StaticModifier::GrantKeyword { target, .. }
        | StaticModifier::GrantAbility { target, .. }
        | StaticModifier::GrantPermission { target, .. }
        | StaticModifier::Prevent { target, .. } => {
            read_static_target(path, target, &scope, diagnostics);
        }
        StaticModifier::GrantKeywords { target, keywords } => {
            read_static_target(path, target, &scope, diagnostics);
            if keywords.is_empty() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::EmptyKeywordGrant,
                    path,
                    "a multi-keyword grant lists no keywords",
                ));
            }
            check_granted_keyword_values(path, keywords, diagnostics);
        }
        // No references: the allowance and the hand-inkable scope are
        // per-player constants, and an entry marker is read from the
        // printed ability by the play paths.
        StaticModifier::AdditionalInk { .. }
        | StaticModifier::HandInkable { .. }
        | StaticModifier::EntersPlayExerted => {}
        // A play prevention scopes players, not cards: the iterated player
        // and binding owners have no meaning on a continuous static.
        StaticModifier::PreventPlay { players, .. } => {
            if matches!(players, PlayerRef::Iterated | PlayerRef::OwnerOf(_)) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "play prevention statics cannot scope to the iterated player or a bound \
                     card's owner",
                ));
            }
        }
        // Both sides of the relational restriction are queries and may
        // reference bindings.
        StaticModifier::PreventChallenge { challenger, protected } => {
            read_query(path, challenger, &scope, diagnostics);
            read_static_target(path, protected, &scope, diagnostics);
        }
    }
}

fn read_static_target(
    path: &Path,
    target: &StaticTarget,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match target {
        StaticTarget::Query(query) => read_query(path, query, scope, diagnostics),
        StaticTarget::AnyOf(queries) => {
            if queries.is_empty() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::EmptyAnyOfTarget,
                    path,
                    "an any-of static target lists no alternative queries",
                ));
            }
            for query in queries {
                read_query(path, query, scope, diagnostics);
            }
        }
        StaticTarget::Source => {}
    }
}

fn read_query(path: &Path, query: &CardQuery, scope: &Scope, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(group) = &query.filter_group {
        check_resolved(path, group, scope, diagnostics);
    }
    if let Some(filter) = &query.group {
        check_resolved(path, &filter.group, scope, diagnostics);
    }
    if let Some(stat) = &query.stat {
        read_value(path, &stat.value, scope, diagnostics);
    }
    if let Some(filter) = &query.dynamic_cost {
        // The dynamic bound reads a referenced object's characteristic at
        // evaluation time, so its reference is checked like the other
        // query references: a dangling binding would fail the selection at
        // resolution.
        read_reference(path, &filter.of, scope, diagnostics);
    }
    // An any-name filter and the exclusion read references: a dangling
    // binding there would silently match nothing at evaluation time.
    if let Some(name) = &query.name {
        if let NameMatchMode::AnyNameOf(reference) = &name.mode {
            read_reference(path, reference, scope, diagnostics);
        }
    }
    if let Some(exclude) = &query.exclude {
        read_reference(path, exclude, scope, diagnostics);
    }
    if let Some(classifications) = &query.classifications {
        for classification in classifications {
            if !classification.is_known() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidClassification,
                    path,
                    format!(
                        "query classification {:?} is not in the allowed-value registry",
                        classification.as_str()
                    ),
                ));
            }
        }
    }
}

fn read_selection(
    path: &Path,
    selection: &CardSelection,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    read_query(path, &selection.query, scope, diagnostics);
}

/// Validates a player-selection effect: only the player selection form
/// with a ranking criterion is resolvable, and the criterion's counted
/// query must scope its owner to `Any` so the matches group by each
/// card's owner (a single-player scope would rank that player against
/// itself and silently select it unconditionally).
fn read_player_selection(
    path: &Path,
    selection: &SelectionExpr,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let SelectionExpr::Player { criterion, .. } = selection else {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidPlayerSelection,
            path,
            "a player-selection effect requires the player selection form",
        ));
        return;
    };
    let Some(criterion) = criterion else {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidPlayerSelection,
            path,
            "a player selection without a ranking criterion has no candidate set",
        ));
        return;
    };
    if criterion.query.owner != PlayerRef::Any {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidPlayerSelection,
            path,
            "a player-ranking counted query must scope its owner to Any so the matches group by each card's owner",
        ));
    }
    read_query(path, &criterion.query, scope, diagnostics);
}

fn read_reveal_source(
    path: &Path,
    source: &RevealSource,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let RevealSource::Group(binding) = source {
        check_resolved(path, binding, scope, diagnostics);
    }
}

/// Reads a condition outside a replacement's `applies_to`: proposed-event
/// predicates have no proposed event in scope there, so they are rejected
/// instead of silently never matching.
fn read_condition(
    path: &Path,
    condition: &lorcana_core::expression::values::ConditionExpr,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    read_condition_inner(path, condition, scope, false, diagnostics);
}

/// Reads a replacement's `applies_to`: the one context evaluated with the
/// proposed event's facts in scope.
fn read_replacement_condition(
    path: &Path,
    condition: &lorcana_core::expression::values::ConditionExpr,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    read_condition_inner(path, condition, scope, true, diagnostics);
}

fn read_condition_inner(
    path: &Path,
    condition: &lorcana_core::expression::values::ConditionExpr,
    scope: &Scope,
    allow_proposed_event: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use lorcana_core::expression::values::ConditionExpr;
    match condition {
        ConditionExpr::All(conditions) | ConditionExpr::Any(conditions) => {
            for inner in conditions {
                read_condition_inner(path, inner, scope, allow_proposed_event, diagnostics);
            }
        }
        ConditionExpr::Not(inner) => {
            read_condition_inner(path, inner, scope, allow_proposed_event, diagnostics);
        }
        ConditionExpr::Predicate(predicate) => match predicate {
            lorcana_core::expression::values::Predicate::CardExists(query)
            | lorcana_core::expression::values::Predicate::TriggeredCard { query } => {
                read_query(path, query, scope, diagnostics);
            }
            lorcana_core::expression::values::Predicate::ValueComparison {
                left, right, ..
            } => {
                read_value(path, left, scope, diagnostics);
                read_value(path, right, scope, diagnostics);
            }
            lorcana_core::expression::values::Predicate::ProposedEvent { victim, .. } => {
                if !allow_proposed_event {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::ProposedEventOutsideReplacement,
                        path,
                        "proposed-event conditions are valid only in a replacement's applies_to",
                    ));
                }
                if let Some(victim) = victim {
                    read_query(path, victim, scope, diagnostics);
                }
            }
            lorcana_core::expression::values::Predicate::ProposedEventChallenge {
                other, ..
            } => {
                if !allow_proposed_event {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::ProposedEventOutsideReplacement,
                        path,
                        "proposed-event conditions are valid only in a replacement's applies_to",
                    ));
                }
                read_query(path, other, scope, diagnostics);
            }
            lorcana_core::expression::values::Predicate::InChallengeWith { other, .. } => {
                read_query(path, other, scope, diagnostics);
            }
            lorcana_core::expression::values::Predicate::CardNameEquals { of, name } => {
                read_reference(path, of, scope, diagnostics);
                check_resolved(path, name, scope, diagnostics);
            }
            lorcana_core::expression::values::Predicate::EventMatches(_)
            | lorcana_core::expression::values::Predicate::ControllerIsActive
            | lorcana_core::expression::values::Predicate::PlayedVia(_)
            | lorcana_core::expression::values::Predicate::InChallenge(_)
            | lorcana_core::expression::values::Predicate::SourceState(_)
            | lorcana_core::expression::values::Predicate::SourceAtLocation(_) => {}
        },
    }
}

fn read_cost(
    path: &Path,
    cost: &lorcana_core::expression::cost::CostExpr,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use lorcana_core::expression::cost::{CostExpr, CostShapeError};
    // Structural shape checks run before the walk so malformed costs fail
    // with stable diagnostics before any runtime use.
    if let Err(shape) = cost.validate_shape() {
        let code = match shape {
            CostShapeError::EmptySet => DiagnosticCode::EmptyCostSet,
            CostShapeError::NegativeAmount => DiagnosticCode::NegativeCostAmount,
            CostShapeError::InvalidSelectionZone => DiagnosticCode::CostSelectionZone,
            CostShapeError::DuplicateObligation => DiagnosticCode::DuplicateCostObligation,
            CostShapeError::NonExactCounterQuantity => DiagnosticCode::NonExactCounterQuantity,
        };
        diagnostics.push(Diagnostic::at_file(code, path, shape.message()));
    }
    match cost {
        CostExpr::All(costs) | CostExpr::OneOf(costs) => {
            for inner in costs {
                read_cost(path, inner, scope, diagnostics);
            }
        }
        CostExpr::Ink(value) => read_value(path, value, scope, diagnostics),
        CostExpr::Exert(selection)
        | CostExpr::Discard(selection)
        | CostExpr::DiscardBound { selection, .. }
        | CostExpr::Banish(selection)
        | CostExpr::BanishBound { selection, .. } => {
            read_selection(path, selection, scope, diagnostics);
        }
        CostExpr::MoveCards { cards, .. } => {
            read_selection(path, cards, scope, diagnostics);
        }
        CostExpr::LoseLore { amount, .. } => {
            read_value(path, amount, scope, diagnostics);
        }
        CostExpr::None
        | CostExpr::ExertSource
        | CostExpr::BanishSource
        | CostExpr::RemoveCounters(_) => {}
    }
}

fn check_resolved(
    path: &Path,
    binding: &BindingId,
    scope: &Scope,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if scope.resolve(binding).is_none() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::UnresolvedBinding,
            path,
            format!(
                "binding {:?} is never established by an earlier effect step",
                binding.as_str()
            ),
        ));
    }
}

/// What the resolving card can do, derived from its kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum KindContext {
    /// Characters: statistics, damage, ready state, quest and challenge.
    Character,
    /// Actions resolve and leave play: no ready state, no statistics, no
    /// damage pool.
    Action,
    /// Items are persistent and exert for abilities, but carry no
    /// statistics and no damage pool.
    Item,
    /// Locations carry willpower and lore but no strength; they do not
    /// exert, ready, quest, or challenge. Structural validation rejects
    /// locations outright for now, so this context only keeps semantic
    /// diagnostics precise when both passes collect on the same file.
    Location,
}

impl KindContext {
    fn of(definition: &CardDefinition) -> Self {
        match definition.kind {
            CardKind::Character { .. } => Self::Character,
            CardKind::Action { .. } => Self::Action,
            CardKind::Item => Self::Item,
            CardKind::Location { .. } => Self::Location,
        }
    }

    fn is_character(self) -> bool {
        matches!(self, Self::Character)
    }

    /// Whether the kind can receive the characteristic modifier.
    fn supports(self, characteristic: ModifierCharacteristic) -> bool {
        match characteristic {
            ModifierCharacteristic::Strength
            | ModifierCharacteristic::CanQuest
            | ModifierCharacteristic::CanChallenge
            | ModifierCharacteristic::CanTakeChallengeDamage
            | ModifierCharacteristic::CanReady => self.is_character(),
            ModifierCharacteristic::Willpower | ModifierCharacteristic::Lore => {
                matches!(self, Self::Character | Self::Location)
            }
            // Inkability scopes a player's hand, and the card carrying the
            // effect resolves in play: no card kind receives an
            // effect-created inkable modifier on itself (CR 4.2.2).
            ModifierCharacteristic::Inkable => false,
        }
    }

    /// Whether the kind has a ready/exert state.
    fn has_ready_state(self) -> bool {
        matches!(self, Self::Character | Self::Item)
    }

    /// Whether the kind carries a damage pool.
    fn has_damage_pool(self) -> bool {
        self.is_character()
    }
}

fn validate_keywords(
    path: &Path,
    context: KindContext,
    definition: &CardDefinition,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Sing Together is a keyword of songs ([CR 8.12.1](https://lorcana.gg/rules/comprehensive-rules/#r-8-12-1)),
    // so it belongs on song actions rather than characters. Every other
    // printed keyword on a card requires that card to be a character.
    let song_together_on_song = matches!(definition.kind, CardKind::Action { song: true });
    if !context.is_character() {
        for keyword in &definition.keywords {
            if song_together_on_song && matches!(keyword, Keyword::SingTogether(_)) {
                continue;
            }
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                format!("keyword {keyword:?} requires a character, not this card kind"),
            ));
        }
    }
}

fn validate_play_options(
    path: &Path,
    definition: &CardDefinition,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for option in &definition.play_options {
        // A play option's cost is validated like any other declared cost,
        // from an empty scope (costs cannot read effect bindings).
        read_cost(path, &option.cost, &Scope::default(), diagnostics);
        match &option.kind {
            PlayOptionKind::Shift { .. }
                if !matches!(definition.kind, CardKind::Character { .. }) =>
            {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::CharacterOnlyOperation,
                    path,
                    "Shift is a character play option",
                ));
            }
            PlayOptionKind::Sing => match definition.kind {
                CardKind::Action { song: true } => {}
                _ => diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::SongOnlyPlayOption,
                    path,
                    "singing is a play option of songs only",
                )),
            },
            PlayOptionKind::Normal | PlayOptionKind::Free | PlayOptionKind::Shift { .. } => {}
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one scope-check block per trigger family keeps the validation table scannable"
)]
fn validate_trigger(
    path: &Path,
    context: KindContext,
    trigger: &TriggerExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let TriggerExpr::CharacterQuested { card: Some(reference), .. } = trigger {
        if matches!(**reference, ReferenceExpr::Source | ReferenceExpr::ThisCard)
            && !context.is_character()
        {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "quest triggers require the card itself to be a character",
            ));
        }
    }
    // Triggers match events outside per-player iteration, so the iterated
    // player can never resolve in a trigger scope; binding-derived owners
    // equally never resolve at queue time.
    if let TriggerExpr::CardPlayed { player, filter, .. } = trigger {
        validate_trigger_player_scope(path, Some(player), "play", diagnostics);
        validate_played_card_filter(path, filter.as_ref(), diagnostics);
    }
    if let TriggerExpr::CardDiscarded { filter, player } = trigger {
        validate_trigger_player_scope(path, player.as_ref(), "discard", diagnostics);
        if let Some(filter) = filter {
            if filter
                .name
                .as_ref()
                .is_some_and(|name| matches!(name.mode, NameMatchMode::AnyNameOf(_)))
            {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "reference-derived names are not valid in discarded-card trigger filters",
                ));
            }
        }
    }
    if let TriggerExpr::CharacterQuested { player: Some(player), .. } = trigger {
        validate_trigger_player_scope(path, Some(player), "quest", diagnostics);
    }
    if let TriggerExpr::CardChosen { chosen: Some(player) } = trigger {
        validate_trigger_player_scope(path, Some(player), "chosen-card", diagnostics);
    }
    if let TriggerExpr::CharacterSangSong { card } = trigger {
        // A sing trigger can only ever be about the ability's own bearer
        // singing; another reference could never match, so it is reported
        // instead of silently configuring a dead trigger.
        validate_self_only_card_filter(path, card.as_deref(), "sing", diagnostics);
    }
    if let TriggerExpr::CardDrawn { player, .. } = trigger {
        validate_trigger_player_scope(path, player.as_ref(), "draw", diagnostics);
    }
    if let TriggerExpr::CardInked { inkwell, card } = trigger {
        // Both scopes resolve against the ink event's own provenance — the
        // destination inkwell's owner and the inked card's owner — so only
        // the unresolvable binding-derived and iterated references are
        // rejected.
        validate_trigger_player_scope(path, inkwell.as_ref(), "inkwell", diagnostics);
        validate_trigger_player_scope(path, card.as_ref(), "inked-card", diagnostics);
    }
    if let TriggerExpr::PaymentApplied { player, .. } = trigger {
        // The payer resolves against the payment event's controller.
        validate_trigger_player_scope(path, player.as_ref(), "payment", diagnostics);
    }
    if let TriggerExpr::ObjectReadied { card, player } = trigger {
        // A ready trigger can only ever be about the ability's own object:
        // another reference could never match, so it is reported instead of
        // silently configuring a dead trigger.
        validate_self_only_card_filter(path, card.as_deref(), "ready", diagnostics);
        validate_trigger_player_scope(path, player.as_ref(), "ready", diagnostics);
    }
    validate_damage_trigger_scope(path, trigger, diagnostics);
    validate_card_scoped_trigger(path, trigger, diagnostics);
    if matches!(trigger, TriggerExpr::ChallengeDeclared { .. }) && !context.is_character() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "challenge-declaration roles require the card itself to be a character",
        ));
    }
    if let TriggerExpr::ChallengeDamageDealt { victim } = trigger {
        // Only a character can deal challenge damage, so the watcher must
        // be a character; the victim scope resolves against a controller.
        if !context.is_character() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "a challenge-damage trigger requires the card itself to be a character",
            ));
        }
        validate_trigger_player_scope(
            path,
            victim.as_ref(),
            "challenge-damage victim",
            diagnostics,
        );
    }
    if let TriggerExpr::EventAtLocation { subject, trigger: inner } = trigger {
        validate_event_at_location(path, context, *subject, inner, diagnostics);
    }
    // Participations naming the source card as a challenge participant
    // only ever fire for characters: only characters join challenges.
    if let TriggerExpr::CharacterBanishedInChallenge { participation, filter } = trigger {
        let source_is_participant = matches!(
            participation,
            ChallengeParticipation::Banisher
                | ChallengeParticipation::Victim
                | ChallengeParticipation::ChallengerVictim
                | ChallengeParticipation::DefenderVictim
        );
        if source_is_participant && !context.is_character() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "challenge-banish participations require the card itself to be a character",
            ));
        }
        validate_banished_filter(path, context, filter.as_ref(), diagnostics);
    }
    if let TriggerExpr::CharacterBanished { filter } = trigger {
        validate_banished_filter(path, context, Some(filter), diagnostics);
    }
}

/// A trigger whose card filter can only ever name the ability's own source
/// card: another reference could never match, so it is reported instead of
/// silently configuring a dead trigger.
fn validate_self_only_card_filter(
    path: &Path,
    card: Option<&ReferenceExpr>,
    what: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if card.is_some_and(|reference| {
        !matches!(reference, ReferenceExpr::Source | ReferenceExpr::ThisCard)
    }) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            format!("{what} triggers can only filter to the ability's own source card"),
        ));
    }
}

/// A "while here" trigger belongs to a location ability and wraps only
/// the event kinds the wording can be about. Each subject pairs only
/// with the participations it can match: the banisher subject reads the
/// event's challenge provenance, and the event-source subject is the
/// event's own source character. A pairing that could never match is
/// reported instead of silently configuring a dead trigger.
fn validate_event_at_location(
    path: &Path,
    context: KindContext,
    subject: HereSubject,
    inner: &TriggerExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !matches!(context, KindContext::Location) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::LocationOnlyOperation,
            path,
            "a while-here trigger requires the card itself to be a location",
        ));
    }
    let valid = match inner {
        // The event-source subject is the event's source character: the
        // questing character or a banished character. The banisher
        // subject reads challenge provenance, which these events never
        // carry.
        TriggerExpr::CharacterQuested { .. } | TriggerExpr::CharacterBanished { .. } => {
            matches!(subject, HereSubject::EventSource)
        }
        // The subject is the challenging character, so a Defender role
        // can never match; the controlled scopes add a controller
        // condition on top of the subject and stay meaningful.
        TriggerExpr::ChallengeDeclared { participation } => {
            matches!(subject, HereSubject::EventSource)
                && !matches!(participation, ChallengeDeclarationParticipation::Defender)
        }
        TriggerExpr::CharacterBanishedInChallenge { participation, .. } => match subject {
            // The banisher subject reads the challenge provenance and
            // pairs with the banisher participation.
            HereSubject::Banisher => {
                matches!(participation, ChallengeParticipation::Banisher)
            }
            // The event-source subject is the banished character, so the
            // victim-side participations pair with it.
            HereSubject::EventSource => matches!(
                participation,
                ChallengeParticipation::Victim
                    | ChallengeParticipation::ChallengerVictim
                    | ChallengeParticipation::DefenderVictim
            ),
        },
        _ => false,
    };
    if !valid {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "a while-here trigger wraps a quest, challenge-declaration, or \
             banishment event whose subject and participation can match",
        ));
    }
}

/// Damage triggers scope like ready triggers: only the ability's own
/// source card can be named, and iterated players can never resolve in a
/// trigger scope.
fn validate_damage_trigger_scope(
    path: &Path,
    trigger: &TriggerExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (card, player, what) = match trigger {
        TriggerExpr::CharacterDamaged { card, victim } => (card, victim, "damage-taken"),
        _ => return,
    };
    if card.as_ref().is_some_and(|reference| {
        !matches!(**reference, ReferenceExpr::Source | ReferenceExpr::ThisCard)
    }) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            format!("{what} triggers can only filter to the ability's own source card"),
        ));
    }
    if matches!(player, Some(PlayerRef::Iterated)) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            format!("{what} triggers cannot scope to the iterated player"),
        ));
    }
}

/// Leaves-play and card-moved triggers scope by card and player. A
/// leaves-play card filter can only ever match the ability's own object,
/// and trigger scopes never see resolution bindings or per-player
/// iteration, so binding-derived and iterated player references are
/// rejected wherever a trigger names a player.
fn validate_card_scoped_trigger(
    path: &Path,
    trigger: &TriggerExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match trigger {
        TriggerExpr::CardLeftPlay { card, player } => {
            if card.as_ref().is_some_and(|reference| {
                !matches!(**reference, ReferenceExpr::Source | ReferenceExpr::ThisCard)
            }) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "leaves-play triggers can only filter to the ability's own source card",
                ));
            }
            validate_trigger_player_scope(path, player.as_ref(), "leaves-play", diagnostics);
        }
        TriggerExpr::CardMoved { filter: Some(filter), .. } => {
            validate_trigger_player_scope(path, filter.owner.as_ref(), "card-moved", diagnostics);
        }
        TriggerExpr::DamageRemoved { card, player } => {
            if let Some(query) = card {
                read_query(path, query, &Scope::default(), diagnostics);
                if query.zone != Zone::Play {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::InvalidTriggerScope,
                        path,
                        "damage-removal card filters must query the play zone",
                    ));
                }
            }
            validate_trigger_player_scope(path, player.as_ref(), "damage-removal", diagnostics);
        }
        _ => {}
    }
}

/// Trigger player scopes resolve at queue time without resolution
/// bindings and outside per-player iteration, so neither a binding-derived
/// owner reference nor the iterated player can resolve.
fn validate_trigger_player_scope(
    path: &Path,
    player: Option<&PlayerRef>,
    what: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if matches!(player, Some(PlayerRef::Iterated)) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            format!("{what} triggers cannot scope to the iterated player"),
        ));
    }
    if matches!(player, Some(PlayerRef::OwnerOf(_))) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            format!("{what} triggers cannot scope to a bound card's owner"),
        ));
    }
}

/// A played-card trigger's name filter reads printed definitions, so a
/// reference-derived name can never match and is reported instead of
/// silently configuring a dead trigger. The stat filter's value expression
/// evaluates at trigger time with no effect bindings in scope, so a
/// binding reference there is equally dead.
fn validate_played_card_filter(
    path: &Path,
    filter: Option<&lorcana_core::expression::values::PlayedCardFilter>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if filter.as_ref().is_some_and(|filter| {
        filter.name.as_ref().is_some_and(|name| matches!(name.mode, NameMatchMode::AnyNameOf(_)))
    }) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "reference-derived names are not valid in played-card trigger filters",
        ));
    }
    if let Some(stat) = filter.and_then(|filter| filter.stat.as_ref()) {
        read_value(path, &stat.value, &Scope::default(), diagnostics);
    }
}

fn validate_banished_filter(
    path: &Path,
    context: KindContext,
    filter: Option<&lorcana_core::expression::values::BanishedCardFilter>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use lorcana_core::expression::values::{BanishedCardSource, NameMatchMode};
    let Some(filter) = filter else { return };
    if matches!(filter.source, BanishedCardSource::Source) && !context.is_character() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "source-banished triggers require the card itself to be a character",
        ));
    }
    if matches!(filter.owner, Some(PlayerRef::Iterated)) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "banishment triggers cannot scope to the iterated player",
        ));
    }
    if filter.name.as_ref().is_some_and(|name| matches!(name.mode, NameMatchMode::AnyNameOf(_))) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "reference-derived names are not valid in banishment trigger filters",
        ));
    }
}

/// An enters-play-exerted marker is an entry state the play paths read
/// from the printed ability: only the unconditional, while-source-in-play
/// form is honored, so a conditional or time-limited marker would silently
/// apply as unconditional and is rejected instead.
fn check_entry_marker_shape(
    path: &Path,
    ability: &lorcana_core::expression::ability::StaticAbility,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !matches!(ability.modifier, StaticModifier::EntersPlayExerted) {
        return;
    }
    if ability.condition.is_some() || ability.duration != Duration::IndefiniteWhileSourceInPlay {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidEntryMarker,
            path,
            "an enters-play-exerted marker must be an unconditional, while-source-in-play static",
        ));
    }
}

/// Static modifiers apply continuously to a target query; permission
/// modifiers only make sense for characters, and stat modifiers only for
/// kinds that carry statistics.
#[expect(
    clippy::too_many_lines,
    reason = "one match arm per static modifier keeps the kind checks scannable"
)]
fn check_static_modifier(
    path: &Path,
    context: KindContext,
    modifier: &StaticModifier,
    diagnostics: &mut Vec<Diagnostic>,
) {
    use lorcana_core::expression::ability::{StaticModifier, StaticTarget};
    let (target, character_only) = match modifier {
        StaticModifier::Characteristic { target, characteristic, .. } => {
            // The inkable rule modifier scopes a player's hand; any other
            // target would grant inkability the ink action can never
            // consult, so the scope fails validation (CR 4.2.2).
            if matches!(characteristic, ModifierCharacteristic::Inkable) {
                check_hand_inkable_target(path, target, diagnostics);
            }
            (
                target,
                matches!(
                    characteristic,
                    ModifierCharacteristic::CanQuest
                        | ModifierCharacteristic::CanChallenge
                        | ModifierCharacteristic::CanReady
                ),
            )
        }
        // Choose (aurora-lore-guardian PRESERVER) targets items; preventing
        // item choice is not character-only. RemoveDamage and
        // ChallengeDamage target characters and are character-only.
        StaticModifier::Prevent { permission, target } => {
            let character_only = !matches!(permission, Permission::Choose);
            (target, character_only)
        }
        StaticModifier::GrantAbility { target, .. }
        | StaticModifier::GrantPermission { target, .. }
        | StaticModifier::SingingCost { target, .. } => (target, true),
        StaticModifier::GrantKeyword { target, keyword } => {
            // The character-shaped target check below covers the rest.
            check_granted_resist_value(path, keyword, diagnostics);
            (target, true)
        }
        StaticModifier::GrantKeywords { target, keywords } => {
            check_granted_keyword_values(path, keywords, diagnostics);
            (target, true)
        }
        StaticModifier::PaymentReduction { target, .. } => {
            use lorcana_core::expression::ability::PaymentReductionTarget;
            if let PaymentReductionTarget::Cards(query) = target {
                if matches!(query.owner, PlayerRef::Iterated) {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::InvalidTriggerScope,
                        path,
                        "payment reductions cannot scope to the iterated player",
                    ));
                }
                if query.zone == Zone::Play
                    || query.stack_position.is_some()
                    || query.filter_group.is_some()
                {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::InvalidTriggerScope,
                        path,
                        "payment reduction targets must be cards in a non-play zone",
                    ));
                }
            }
            return;
        }
        StaticModifier::AdditionalInk { player, .. } => {
            if matches!(player, PlayerRef::Iterated) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "additional-ink statics cannot scope to the iterated player",
                ));
            }
            return;
        }
        // A hand-inkable grant scopes players, not cards: no target and no
        // character-only concern, and the runtime resolves only the
        // controller-relative references, so binding-derived owners fail
        // loudly at validation instead.
        StaticModifier::HandInkable { player, .. } => {
            if matches!(player, PlayerRef::Iterated | PlayerRef::OwnerOf(_)) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "hand-inkable statics cannot scope to the iterated player or a bound \
                     card's owner",
                ));
            }
            return;
        }
        // A play prevention scopes players, not cards, so it has no target
        // and no character-only concern: an item may lock actions just as
        // well as a character.
        StaticModifier::PreventPlay { players, .. } => {
            if matches!(players, PlayerRef::Iterated | PlayerRef::OwnerOf(_)) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "play prevention statics cannot scope to the iterated player or a bound \
                     card's owner",
                ));
            }
            return;
        }
        // An exerted entry is a character state, like every keyword grant;
        // the marker has no target of its own — it always applies to the
        // entering card itself.
        StaticModifier::EntersPlayExerted => {
            if !context.is_character() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::CharacterOnlyOperation,
                    path,
                    "an enters-play-exerted marker is a character entry state",
                ));
            }
            return;
        }
        // Both sides of the relational restriction are queries and may
        // reference bindings. Defenders may be locations as well as
        // characters (locations have willpower and can be challenged), so
        // check the protected kind separately from character-only grants.
        StaticModifier::PreventChallenge { protected, challenger } => {
            if !matches!(challenger.card_type, KindFilter::Character | KindFilter::Any) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::CharacterOnlyOperation,
                    path,
                    "relational challenge prevention requires character challengers",
                ));
            }
            let defender_is_challengeable = match protected {
                StaticTarget::Query(target) => matches!(
                    target.card_type,
                    KindFilter::Character | KindFilter::Location | KindFilter::Any
                ),
                StaticTarget::AnyOf(targets) => {
                    !targets.is_empty()
                        && targets.iter().all(|target| {
                            matches!(
                                target.card_type,
                                KindFilter::Character | KindFilter::Location | KindFilter::Any
                            )
                        })
                }
                StaticTarget::Source => {
                    matches!(context, KindContext::Character | KindContext::Location)
                }
            };
            if !defender_is_challengeable {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::CharacterOnlyOperation,
                    path,
                    "relational challenge prevention requires character or location defenders",
                ));
            }
            return;
        }
    };
    // A query target can name a non-character kind directly; a source
    // target is character-shaped exactly when the carrying card is one —
    // an item granting itself a keyword would be a silent no-op.
    let target_is_non_character = match target {
        StaticTarget::Query(query) => {
            !matches!(query.card_type, KindFilter::Character | KindFilter::Any)
        }
        StaticTarget::AnyOf(queries) => queries
            .iter()
            .any(|query| !matches!(query.card_type, KindFilter::Character | KindFilter::Any)),
        StaticTarget::Source => !context.is_character(),
    };
    if character_only && target_is_non_character {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "permission modifiers and keyword grants require character targets",
        ));
    }
}

/// The selection of a grant target whose kind validation can see, when the
/// target names its cards statically; binding and source references resolve
/// their kinds only at runtime.
fn static_selection_of(target: &ObjectRef) -> Option<&CardSelection> {
    match target {
        ObjectRef::Select(selection) => Some(selection),
        _ => None,
    }
}

/// A granted keyword instance must be well-formed where a value exists: a
/// non-positive granted Resist would silently reduce nothing (CR 8.8.1).
/// Shared by the static-modifier and effect-grant walks.
fn check_granted_resist_value(path: &Path, keyword: &Keyword, diagnostics: &mut Vec<Diagnostic>) {
    if let Keyword::Resist(amount) = keyword {
        if *amount <= 0 {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidKeywordParameter,
                path,
                format!("a granted Resist parameter {amount} must be positive"),
            ));
        }
    }
}

/// Every keyword of a multi-keyword grant carries the same well-formedness
/// rules as a single-keyword grant.
fn check_granted_keyword_values(
    path: &Path,
    keywords: &[Keyword],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for keyword in keywords {
        check_granted_resist_value(path, keyword, diagnostics);
    }
}

/// Resist reduces damage dealt to a character (CR 8.8.1), so a grant of it
/// only carries rules meaning on a character target: a statically known
/// non-character target is rejected, and a non-positive value would
/// silently reduce nothing.
fn check_resist_grant(
    path: &Path,
    keyword: &Keyword,
    target: &ObjectRef,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !matches!(keyword, Keyword::Resist(_)) {
        return;
    }
    check_granted_resist_value(path, keyword, diagnostics);
    let non_character_target = static_selection_of(target)
        .is_some_and(|selection| selection.query.card_type != KindFilter::Character);
    if non_character_target {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "Resist can only be granted to characters",
        ));
    }
}

/// Walks every clause of a multi-clause arm.
fn walk_effect_clauses(
    path: &Path,
    context: KindContext,
    clauses: &[EffectExpr],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for clause in clauses {
        walk_effect(path, context, clause, diagnostics);
    }
}

fn walk_effect(
    path: &Path,
    context: KindContext,
    effect: &EffectExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match effect {
        EffectExpr::Sequence(clauses) | EffectExpr::ChooseOne { modes: clauses, .. } => {
            walk_effect_clauses(path, context, clauses, diagnostics);
        }
        EffectExpr::ChooseModes { modes, .. } => {
            walk_effect_clauses(path, context, modes, diagnostics);
        }
        EffectExpr::Optional { effect, .. }
        | EffectExpr::PayThen { effect, .. }
        | EffectExpr::ForEachPlayer { effect, .. }
        | EffectExpr::CreateTrigger { effect, .. }
        | EffectExpr::CreateReplacement { effect, .. } => {
            walk_effect(path, context, effect, diagnostics);
        }
        EffectExpr::If { then_effect, else_effect, .. } => {
            walk_effect(path, context, then_effect, diagnostics);
            if let Some(else_effect) = else_effect {
                walk_effect(path, context, else_effect, diagnostics);
            }
        }
        EffectExpr::PhasedForEachPlayer { phases, .. } => {
            walk_effect_clauses(path, context, phases, diagnostics);
        }
        EffectExpr::ApplyModifier { target, characteristic, .. } => {
            // An effect-created inkable modifier has no object to attach
            // to: hand cards are not in-play objects, so the hand-scoped
            // continuous static is the only supported form. This
            // diagnostic replaces the kind check, which would otherwise
            // report a misleading character-only failure for every kind.
            if matches!(characteristic, ModifierCharacteristic::Inkable) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidTriggerScope,
                    path,
                    "an inkable modifier is a hand-scoped continuous static, not an effect \
                     modifier",
                ));
            } else if references_this_definition(target) {
                check_characteristic(path, context, *characteristic, diagnostics);
            }
        }
        EffectExpr::GrantKeyword { target, keyword, .. } => {
            if references_this_definition(target) && !context.is_character() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::CharacterOnlyOperation,
                    path,
                    "only characters can receive a granted keyword",
                ));
            }
            check_resist_grant(path, keyword, target, diagnostics);
        }
        EffectExpr::Exert { target, .. } | EffectExpr::Ready { target, .. }
            if references_this_definition(target) && !context.has_ready_state() =>
        {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "actions have no ready or exert state while they resolve",
            ));
        }
        EffectExpr::Banish { target, .. }
            if target_references_this_definition(target) && !context.has_ready_state() =>
        {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "actions cannot banish themselves as permanents",
            ));
        }
        EffectExpr::DealDamage { target, source, .. } => {
            check_damage_target(path, context, target, diagnostics);
            if let Some(source) = source {
                if matches!(**source, ReferenceExpr::Source | ReferenceExpr::ThisCard)
                    && !context.has_damage_pool()
                {
                    diagnostics.push(Diagnostic::at_file(
                        DiagnosticCode::CharacterOnlyOperation,
                        path,
                        "this card kind cannot be a damage source",
                    ));
                }
            }
        }
        EffectExpr::PutDamage { target, .. } | EffectExpr::RemoveDamage { target, .. } => {
            check_damage_target(path, context, target, diagnostics);
        }
        EffectExpr::MoveDamage { from, to, .. } => {
            check_damage_target(path, context, from, diagnostics);
            check_damage_target(path, context, to, diagnostics);
        }
        EffectExpr::MoveToLocation { characters, destination, .. } => {
            check_move_to_location(path, context, characters, destination, diagnostics);
        }
        EffectExpr::Unencoded { text } => {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::UnencodedAbility,
                path,
                format!("action effect is not encoded yet: {text:?}"),
            ));
        }
        _ => {}
    }
}

fn check_damage_target(
    path: &Path,
    context: KindContext,
    target: &ObjectTarget,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let ObjectTarget::Referenced(reference) = target {
        if references_this_definition(reference) && !context.has_damage_pool() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::CharacterOnlyOperation,
                path,
                "only characters carry a damage pool",
            ));
        }
    }
}

/// Move-to-location kind checks (CR 4.7.1): only characters move, and only
/// a location receives the move. Statically known self-references are
/// checked here so a broken definition is rejected before the runtime sees
/// it; binding targets are resolved by the runtime.
fn check_move_to_location(
    path: &Path,
    context: KindContext,
    characters: &ObjectRef,
    destination: &ObjectRef,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if references_this_definition(characters) && !context.is_character() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "only characters can move to a location",
        ));
    }
    if references_this_definition(destination) && !matches!(context, KindContext::Location) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::LocationOnlyOperation,
            path,
            "only a location can be a move-to-location destination",
        ));
    }
}

fn check_characteristic(
    path: &Path,
    context: KindContext,
    characteristic: ModifierCharacteristic,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !context.supports(characteristic) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            format!("this card kind cannot receive a {characteristic:?} modifier"),
        ));
    }
}

/// The inkable rule modifier scopes a player's hand (CR 4.2.2): the target
/// must be a single hand-zone query whose owner resolves against the static
/// source — the iterated player and bound-card owners never resolve on a
/// continuous static.
fn check_hand_inkable_target(
    path: &Path,
    target: &StaticTarget,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let StaticTarget::Query(query) = target else {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "an inkable rule modifier requires a hand-zone query target",
        ));
        return;
    };
    if query.zone != Zone::Hand {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "an inkable rule modifier is scoped to the hand only",
        ));
    }
    if matches!(query.owner, PlayerRef::Iterated | PlayerRef::OwnerOf(_)) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidTriggerScope,
            path,
            "inkable rule modifiers cannot scope to the iterated player or a bound card's owner",
        ));
    }
}

/// Whether the reference resolves to the card carrying the definition.
fn references_this_definition(reference: &ObjectRef) -> bool {
    matches!(reference, ObjectRef::Source | ObjectRef::ThisCard)
}

/// Whether an operation target resolves to the card carrying the definition.
fn target_references_this_definition(target: &ObjectTarget) -> bool {
    matches!(target, ObjectTarget::Referenced(reference) if references_this_definition(reference))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_core::expression::ability::{
        ActivatedAbility, ConditionTiming, ReplacementAbility, StaticAbility, TriggeredAbility,
    };
    use lorcana_core::expression::cost::{CostExpr, PlayOption, ShiftTargetRequirement};
    use lorcana_core::expression::effects::{AmountSpec, ModifierOperation, ValueTiming};
    use lorcana_core::expression::values::{
        AtLocationFilter, BindingId, CardQuery, CardSelection, Chooser, ComparisonOp,
        ConditionExpr, CountSource, Distinctness, Duration, DynamicCostFilter, EffectStepId,
        KindFilter, OutcomeMetric, PlayerRef, Predicate, Quantity, SelectionVisibility,
        TriggerExpr, UsagePolicy, ValueExpr, Zone,
    };
    use lorcana_core::expression::Keyword;
    use lorcana_core::schema::{
        CardDefinition, CardDefinitionId, CardName, Classification, Ink, InkSet,
    };

    fn definition_of_kind(kind: CardKind) -> CardDefinition {
        let name = match &kind {
            CardKind::Character { version, .. } => format!("Parse Proof {version}"),
            _ => "Parse Proof".to_owned(),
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

    fn action(song: bool) -> CardDefinition {
        definition_of_kind(CardKind::Action { song })
    }

    fn item() -> CardDefinition {
        definition_of_kind(CardKind::Item)
    }

    fn choose_character() -> ObjectTarget {
        ObjectTarget::Select(Box::new(choose_in_play(KindFilter::Character, Quantity::Exactly(1))))
    }

    /// A selection over in-play cards of `card_type`.
    fn choose_in_play(card_type: KindFilter, quantity: Quantity) -> CardSelection {
        CardSelection {
            query: CardQuery {
                keyword: None,
                zone: Zone::Play,
                owner: PlayerRef::Any,
                card_type,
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
            quantity,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    fn codes(diagnostics: &[Diagnostic]) -> Vec<DiagnosticCode> {
        diagnostics.iter().map(|d| d.code).collect()
    }

    #[test]
    fn keywords_on_actions_and_items_are_character_only() {
        let mut item = item();
        item.keywords = vec![Keyword::Ward, Keyword::Rush];
        let diagnostics = validate_kind_semantics(Path::new("cards/parse-lens.ron"), &item);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::CharacterOnlyOperation, DiagnosticCode::CharacterOnlyOperation,]
        );
        let mut character = character();
        character.keywords = vec![Keyword::Ward];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &character), Vec::new());
    }

    #[test]
    fn sing_together_is_a_song_keyword_while_other_keywords_stay_character_only() {
        // CR 8.12.1: Sing Together is an alternate cost of singing a song,
        // so it prints on song actions, not characters.
        let mut song = action(true);
        song.keywords = vec![Keyword::SingTogether(6)];
        assert_eq!(
            validate_kind_semantics(Path::new("cards/a-pirates-life.ron"), &song),
            Vec::new()
        );

        song.keywords.push(Keyword::Ward);
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/a-pirates-life.ron"), &song)),
            vec![DiagnosticCode::CharacterOnlyOperation]
        );

        let mut nonsong = action(false);
        nonsong.keywords = vec![Keyword::SingTogether(6)];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &nonsong)),
            vec![DiagnosticCode::CharacterOnlyOperation]
        );
    }

    #[test]
    fn a_static_keyword_grant_to_source_on_a_non_character_is_rejected() {
        let mut item = item();
        item.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("HASTE".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::Source,
                keyword: Keyword::Rush,
            },
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/parse-mirror.ron"), &item);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        // The same static on a character stays valid.
        let mut character = character();
        character.abilities = item.abilities.clone();
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &character), Vec::new());
    }

    #[test]
    fn shift_is_a_character_play_option_and_singing_is_a_song_option() {
        let mut singer = action(true);
        singer.play_options = vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &singer), Vec::new());

        let mut nonsong = action(false);
        nonsong.play_options = singer.play_options.clone();
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &nonsong);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::SongOnlyPlayOption]);

        let mut shifter = item();
        shifter.play_options = vec![PlayOption {
            kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
            cost: CostExpr::None,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &shifter);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    }

    #[test]
    fn actions_cannot_exert_themselves_but_items_can() {
        let mut shifty_action = action(false);
        shifty_action.effects = vec![EffectExpr::Exert { target: ObjectRef::ThisCard, bind: None }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &shifty_action);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        let mut exerting_item = item();
        exerting_item.effects = vec![EffectExpr::Exert { target: ObjectRef::ThisCard, bind: None }];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &exerting_item), Vec::new());
    }

    #[test]
    fn only_characters_move_to_a_location() {
        // CR 4.7.1: only characters move. An action or item naming itself
        // as the moved object is rejected before the runtime sees it.
        let mut mover_action = action(false);
        mover_action.effects = vec![EffectExpr::MoveToLocation {
            characters: Box::new(ObjectRef::ThisCard),
            destination: Box::new(ObjectRef::Binding(BindingId::new("target").expect("valid"))),
            free_move: true,
            bind: None,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &mover_action);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        let mut mover_item = item();
        mover_item.effects = vec![EffectExpr::MoveToLocation {
            characters: Box::new(ObjectRef::ThisCard),
            destination: Box::new(ObjectRef::Binding(BindingId::new("target").expect("valid"))),
            free_move: true,
            bind: None,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &mover_item);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        // A character naming itself as the mover is fine.
        let mut mover = character();
        mover.effects = vec![EffectExpr::MoveToLocation {
            characters: Box::new(ObjectRef::ThisCard),
            destination: Box::new(ObjectRef::Binding(BindingId::new("target").expect("valid"))),
            free_move: true,
            bind: None,
        }];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &mover), Vec::new());
    }

    #[test]
    fn only_a_location_receives_a_move_to_location_destination() {
        // A move destination names a location in play (CR 4.7.1): a
        // non-location card naming itself as the destination is rejected.
        let chooser_moves_a_character_here =
            |destination: Box<ObjectRef>| EffectExpr::MoveToLocation {
                characters: Box::new(ObjectRef::Select(Box::new(choose_in_play(
                    KindFilter::Character,
                    Quantity::Exactly(1),
                )))),
                destination,
                free_move: true,
                bind: None,
            };
        for mut definition in [character(), action(false), item()] {
            definition.effects = vec![chooser_moves_a_character_here(Box::new(ObjectRef::Source))];
            let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::LocationOnlyOperation],
                "a non-location destination is rejected"
            );
        }

        // A location's own "move here" wording is the valid shape.
        let mut here = definition_of_kind(CardKind::Location {
            version: "Here".to_owned(),
            move_cost: 2,
            willpower: 3,
            lore: 1,
        });
        here.effects = vec![chooser_moves_a_character_here(Box::new(ObjectRef::Source))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &here), Vec::new());

        // A chosen destination composes through an earlier bound selection.
        let mut mover = character();
        mover.effects = vec![
            EffectExpr::Select {
                selection: Box::new(choose_in_play(KindFilter::Location, Quantity::Exactly(1))),
                bind: BindingId::new("destination").expect("valid"),
            },
            EffectExpr::MoveToLocation {
                characters: Box::new(ObjectRef::ThisCard),
                destination: Box::new(ObjectRef::Binding(
                    BindingId::new("destination").expect("valid"),
                )),
                free_move: false,
                bind: None,
            },
        ];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &mover), Vec::new());
    }

    #[test]
    fn modifiers_for_missing_characteristics_are_rejected() {
        let mut stat_action = action(false);
        stat_action.effects = vec![EffectExpr::ApplyModifier {
            target: ObjectRef::ThisCard,
            characteristic: ModifierCharacteristic::Strength,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,
            unless: None,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &stat_action);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        let mut permission_item = item();
        permission_item.effects = vec![EffectExpr::ApplyModifier {
            target: ObjectRef::ThisCard,
            characteristic: ModifierCharacteristic::CanQuest,
            amount: ValueTiming::Current(Box::new(ValueExpr::Fixed(0))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,
            unless: None,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &permission_item);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    }

    #[test]
    fn damage_operations_on_items_are_character_only() {
        let mut damaging_item = item();
        damaging_item.effects = vec![EffectExpr::RemoveDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
            bind: Some(BindingId::new("removed").expect("valid")),
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &damaging_item);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        let mut damaging_character = character();
        damaging_character.effects = vec![EffectExpr::RemoveDamage {
            target: choose_character(),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        }];
        assert_eq!(
            validate_kind_semantics(Path::new("cards/x.ron"), &damaging_character),
            Vec::new()
        );
    }

    #[test]
    fn quest_triggers_require_a_character_source() {
        let mut questing_action = action(false);
        questing_item_or_action_trigger(&mut questing_action);
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &questing_action);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);

        let mut questing_character = character();
        questing_item_or_action_trigger(&mut questing_character);
        assert_eq!(
            validate_kind_semantics(Path::new("cards/x.ron"), &questing_character),
            Vec::new()
        );
    }

    fn questing_item_or_action_trigger(definition: &mut CardDefinition) {
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            trigger: TriggerExpr::CharacterQuested {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            },
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::default(),
        }))];
    }

    // ------------------------------------------------------------------
    // Round-3 vocabulary validation
    // ------------------------------------------------------------------

    fn round3_triggered(trigger: TriggerExpr, effect: EffectExpr) -> AbilityExpr {
        AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ROUND THREE".to_owned()),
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
        }))
    }

    #[test]
    fn leaves_play_triggers_reject_non_source_cards_and_binding_players() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::CardLeftPlay {
                card: Some(Box::new(ReferenceExpr::TriggeringCard)),
                player: None,
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope],
            "only the ability's own source card can be named"
        );

        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::CardLeftPlay {
                card: None,
                player: Some(PlayerRef::OwnerOf(BindingId::new("its_item").expect("valid"))),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope],
            "trigger scopes never see resolution bindings"
        );
    }

    #[test]
    fn card_moved_triggers_reject_binding_player_scopes() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::CardMoved {
                from: Some(Zone::Play),
                to: Some(Zone::Hand),
                filter: Some(lorcana_core::expression::values::MovedCardFilter {
                    source: lorcana_core::expression::values::MovedCardSource::OtherThanSource,
                    owner: Some(PlayerRef::Iterated),
                    kind: Some(KindFilter::Character),
                }),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope],
            "the iterated player can never resolve in a trigger scope"
        );
    }

    #[test]
    fn damage_on_reads_are_validated_like_stat_reads() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::DamageOn {
                    of: Box::new(ReferenceExpr::Binding(BindingId::new("chosen").expect("valid"))),
                }),
                bind: None,
            },
        )];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::UnresolvedBinding],
            "the bound reference must be established by an earlier clause"
        );

        // An established binding validates cleanly.
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::Sequence(vec![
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
                        chooser: Chooser::default(),
                        visibility: SelectionVisibility::default(),
                        distinct_by: Distinctness::default(),
                    }),
                    bind: BindingId::new("chosen").expect("valid"),
                },
                EffectExpr::Draw {
                    player: PlayerRef::You,
                    count: Box::new(ValueExpr::DamageOn {
                        of: Box::new(ReferenceExpr::Binding(
                            BindingId::new("chosen").expect("valid"),
                        )),
                    }),
                    bind: None,
                },
            ]),
        )];
        assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn player_selections_validate_shape_and_ranking_scope() {
        let ranking_query = |owner| CardQuery {
            keyword: None,
            zone: Zone::Hand,
            owner,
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
        };
        let ranking = |owner| {
            Some(lorcana_core::expression::values::PlayerRanking {
                query: Box::new(ranking_query(owner)),
            })
        };

        // The Friar Tuck shape: rank all players' hands, act through the
        // winner set.
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::SelectPlayers {
                selection: Box::new(SelectionExpr::Player {
                    quantity: Quantity::AllMatching,
                    chooser: Chooser::Controller,
                    criterion: ranking(PlayerRef::Any),
                }),
                bind: Some(BindingId::new("losers").expect("valid")),
            },
        )];
        assert_eq!(
            validate_references(Path::new("cards/x.ron"), &definition),
            Vec::new(),
            "an Any-scoped ranking criterion groups by each card's owner"
        );

        // A single-player ranking scope cannot group across players.
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::SelectPlayers {
                selection: Box::new(SelectionExpr::Player {
                    quantity: Quantity::AllMatching,
                    chooser: Chooser::Controller,
                    criterion: ranking(PlayerRef::You),
                }),
                bind: Some(BindingId::new("losers").expect("valid")),
            },
        )];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidPlayerSelection],
            "a You-scoped ranking ranks one player against itself"
        );

        // No criterion, no candidate set.
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::SelectPlayers {
                selection: Box::new(SelectionExpr::Player {
                    quantity: Quantity::AllMatching,
                    chooser: Chooser::Controller,
                    criterion: None,
                }),
                bind: Some(BindingId::new("losers").expect("valid")),
            },
        )];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidPlayerSelection],
            "a player selection without a ranking criterion has no candidates"
        );

        // Only the player selection form is accepted.
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::SelectPlayers {
                selection: Box::new(SelectionExpr::Card(Box::new(CardSelection {
                    query: ranking_query(PlayerRef::Any),
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::default(),
                    visibility: SelectionVisibility::default(),
                    distinct_by: Distinctness::default(),
                }))),
                bind: None,
            },
        )];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidPlayerSelection],
            "a non-player selection is not a player selection"
        );
    }

    #[test]
    fn empty_multi_keyword_grants_are_rejected() {
        use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("TWO KEYWORDS".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeywords {
                target: StaticTarget::Source,
                keywords: vec![],
            },
        }))];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::EmptyKeywordGrant],
        );
    }

    #[test]
    fn static_ability_grants_must_name_a_defined_activated_payload() {
        use lorcana_core::expression::ability::{StaticAbility, StaticModifier, StaticTarget};
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("GRANT".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantAbility {
                target: StaticTarget::Source,
                ability: AbilityId::new("missing_payload").expect("valid"),
            },
        }))];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::UnresolvedAbilityReference],
        );

        // A defined activated payload validates cleanly.
        definition.abilities.push(AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("missing_payload").expect("valid"),
            name: Some(String::new()),
            text: None,
            cost: CostExpr::ExertSource,
            usage_policy: UsagePolicy::default(),
            effect: EffectExpr::Sequence(vec![]),
        })));
        assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn paid_with_references_resolve_from_the_cost_bindings() {
        let bind = BindingId::new("discarded").expect("valid");
        let stat_of_paid = EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Stat {
                characteristic: lorcana_core::expression::values::Characteristic::Lore,
                of: Box::new(ReferenceExpr::PaidWith(bind.clone())),
            }),
            bind: None,
        };
        let activated = |cost| {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("a_perfect_disguise").expect("valid"),
                name: Some("A PERFECT DISGUISE".to_owned()),
                text: None,
                cost,
                usage_policy: UsagePolicy::default(),
                effect: stat_of_paid.clone(),
            }))];
            definition
        };
        // The cost declares the payment binding the effect reads.
        let paid = activated(CostExpr::DiscardBound {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
                    owner: PlayerRef::You,
                    card_type: lorcana_core::expression::values::KindFilter::Character,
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
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: bind.clone(),
        });
        assert_eq!(validate_references(Path::new("cards/x.ron"), &paid), Vec::new());

        // A payment reference the cost never bound is unresolved.
        let unpaid = activated(CostExpr::Ink(ValueExpr::Fixed(1)));
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &unpaid)),
            vec![DiagnosticCode::UnresolvedBinding],
        );
    }

    #[test]
    fn dynamic_cost_filter_references_are_checked_like_other_query_references() {
        use lorcana_core::expression::values::Characteristic;
        let selection_of = |of: ReferenceExpr| {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("telekinesis").expect("valid"),
                name: Some("TELEKINESIS".to_owned()),
                text: None,
                cost: CostExpr::ExertSource,
                usage_policy: UsagePolicy::default(),
                effect: EffectExpr::Select {
                    selection: Box::new(CardSelection {
                        query: CardQuery {
                            dynamic_cost: Some(DynamicCostFilter {
                                op: ComparisonOp::LessOrEqual,
                                of,
                                characteristic: Characteristic::Strength,
                            }),
                            ..CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Item)
                        },
                        quantity: Quantity::Exactly(1),
                        chooser: Chooser::default(),
                        visibility: SelectionVisibility::default(),
                        distinct_by: Distinctness::default(),
                    }),
                    bind: BindingId::new("taken").expect("valid"),
                },
            }))];
            definition
        };
        // The source read is always in scope: Magica's own wording
        // validates cleanly.
        assert_eq!(
            validate_references(Path::new("cards/x.ron"), &selection_of(ReferenceExpr::Source)),
            Vec::new(),
        );
        // A binding no earlier clause established is unresolved, exactly
        // like any other query reference.
        let dangling = ReferenceExpr::Binding(BindingId::new("chosen").expect("valid"));
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &selection_of(dangling))),
            vec![DiagnosticCode::UnresolvedBinding],
        );
    }

    #[test]
    fn banish_bound_costs_resolve_their_payment_bindings() {
        let bind = BindingId::new("paid_reckless").expect("valid");
        let stat_of_paid = EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Stat {
                characteristic: lorcana_core::expression::values::Characteristic::Strength,
                of: Box::new(ReferenceExpr::PaidWith(bind.clone())),
            }),
            bind: None,
        };
        let activated = |cost| {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("divebomb").expect("valid"),
                name: Some("DIVEBOMB".to_owned()),
                text: None,
                cost,
                usage_policy: UsagePolicy::default(),
                effect: stat_of_paid.clone(),
            }))];
            definition
        };
        // The cost declares the payment binding the effect reads.
        let paid = activated(CostExpr::BanishBound {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Play,
                    owner: PlayerRef::You,
                    card_type: lorcana_core::expression::values::KindFilter::Character,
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
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: bind.clone(),
        });
        assert_eq!(validate_references(Path::new("cards/x.ron"), &paid), Vec::new());

        // A payment reference the cost never bound is unresolved.
        let unpaid = activated(CostExpr::Ink(ValueExpr::Fixed(1)));
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &unpaid)),
            vec![DiagnosticCode::UnresolvedBinding],
        );
    }

    #[test]
    fn pay_then_dependent_effects_read_their_costs_payment_bindings() {
        // "Banish one of your characters with Reckless to banish chosen
        // character with less {S} than that character" (divebomb): a
        // PayThen's dependent clause reads the payment its own cost bound,
        // exactly as an activated ability's effect reads its cost's
        // bindings.
        let bind = BindingId::new("paid_reckless").expect("valid");
        let mut definition = character();
        definition.effects = vec![EffectExpr::PayThen {
            cost: Box::new(CostExpr::BanishBound {
                selection: Box::new(CardSelection {
                    query: CardQuery {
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
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::default(),
                    visibility: SelectionVisibility::default(),
                    distinct_by: Distinctness::default(),
                }),
                bind: bind.clone(),
            }),
            effect: Box::new(EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Stat {
                    characteristic: lorcana_core::expression::values::Characteristic::Strength,
                    of: Box::new(ReferenceExpr::PaidWith(bind)),
                }),
                bind: None,
            }),
            bind_payment: None,
        }];
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![],
            "the PayThen cost's declared payment establishes the binding its dependent clause reads"
        );
    }

    #[test]
    fn banish_bound_selections_outside_play_are_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("divebomb").expect("valid"),
            name: Some("DIVEBOMB".to_owned()),
            text: None,
            cost: CostExpr::BanishBound {
                selection: Box::new(CardSelection {
                    query: CardQuery::new(Zone::Hand, PlayerRef::You, KindFilter::Character),
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::default(),
                    visibility: SelectionVisibility::default(),
                    distinct_by: Distinctness::default(),
                }),
                bind: BindingId::new("paid_reckless").expect("valid"),
            },
            usage_policy: UsagePolicy::default(),
            effect: EffectExpr::Sequence(vec![]),
        }))];
        // Last-known detail exists only for cards banished from play
        // (CR 6.7.7), so the cost shape check rejects a hand selection.
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CostSelectionZone]);
    }

    #[test]
    fn carried_trigger_bindings_must_be_established() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::CreateTrigger {
                trigger: TriggerExpr::EndOfTurn,
                effect: Box::new(EffectExpr::Banish {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                        BindingId::new("mim_targets").expect("valid"),
                    ))),
                    bind: None,
                }),
                duration: Duration::ThisTurn,
                carry_bindings: vec![BindingId::new("mim_targets").expect("valid")],
            },
        )];
        // Both the carried snapshot and the trigger's own reference to the
        // binding are unresolved: the delayed effect resolves against the
        // snapshot, and no earlier clause established the name.
        assert_eq!(
            codes(&validate_references(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::UnresolvedBinding, DiagnosticCode::UnresolvedBinding],
            "the snapshot names a binding no earlier clause established"
        );
    }

    #[test]
    fn challenge_declared_board_scopes_are_accepted_on_characters() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::ControlledChallenger,
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn while_here_triggers_are_location_only_and_pair_subjects_with_matchable_events() {
        let location = || {
            definition_of_kind(CardKind::Location {
                version: "Here".to_owned(),
                move_cost: 2,
                willpower: 3,
                lore: 1,
            })
        };
        let quested = |subject: HereSubject| TriggerExpr::EventAtLocation {
            subject,
            trigger: Box::new(TriggerExpr::CharacterQuested { card: None, player: None }),
        };

        // The valid shapes pass clean on a location.
        let mut definition = location();
        definition.abilities =
            vec![round3_triggered(quested(HereSubject::EventSource), EffectExpr::Sequence(vec![]))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

        let mut definition = location();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::EventAtLocation {
                subject: HereSubject::Banisher,
                trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::Banisher,
                    filter: None,
                }),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

        // A character cannot carry a "while here" trigger.
        let mut character = character();
        character.abilities =
            vec![round3_triggered(quested(HereSubject::EventSource), EffectExpr::Sequence(vec![]))];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &character)),
            vec![DiagnosticCode::LocationOnlyOperation]
        );

        // Event kinds a "while here" wording cannot be about are rejected.
        let mut definition = location();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CardDrawn { player: None, own_turn: false }),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope]
        );

        // Pairings that could never match are rejected: the banisher
        // subject reads challenge provenance, which a quest never
        // carries, and the event-source subject is the banished
        // character, never its banisher.
        let mut definition = location();
        definition.abilities =
            vec![round3_triggered(quested(HereSubject::Banisher), EffectExpr::Sequence(vec![]))];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope]
        );

        let mut definition = location();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::Banisher,
                    filter: None,
                }),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope]
        );

        // The event-source subject is the challenging character, so a
        // Defender role can never match.
        let mut definition = location();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::ChallengeDeclared {
                    participation: ChallengeDeclarationParticipation::Defender,
                }),
            },
            EffectExpr::Sequence(vec![]),
        )];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope]
        );
    }

    #[test]
    fn grant_permission_clauses_validate_their_target_and_duration() {
        let mut definition = character();
        definition.abilities = vec![round3_triggered(
            TriggerExpr::ThisCardPlayed,
            EffectExpr::GrantPermission {
                target: ObjectRef::Source,
                grant: lorcana_core::expression::ability::PermissionGrant::ChallengeReadyCharacters,
                duration: Duration::ThisTurn,
            },
        )];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn play_triggers_reject_the_iterated_player_scope() {
        let play_trigger = |player: PlayerRef| {
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                trigger: TriggerExpr::CardPlayed {
                    kind: KindFilter::Character,
                    player,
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
                effect: EffectExpr::Sequence(vec![]),
                usage_policy: UsagePolicy::default(),
            }))
        };
        let mut iterated = character();
        iterated.abilities = vec![play_trigger(PlayerRef::Iterated)];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &iterated);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);

        for player in [PlayerRef::You, PlayerRef::Opponent, PlayerRef::Any] {
            let mut valid = character();
            valid.abilities = vec![play_trigger(player.clone())];
            assert_eq!(
                validate_kind_semantics(Path::new("cards/x.ron"), &valid),
                Vec::new(),
                "{player:?} is a resolvable play-trigger scope"
            );
        }
    }

    #[test]
    fn challenge_banish_participations_require_a_character_source() {
        use lorcana_core::expression::values::ChallengeParticipation;
        let participation_trigger = |participation| {
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                trigger: TriggerExpr::CharacterBanishedInChallenge { participation, filter: None },
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::Sequence(vec![]),
                usage_policy: UsagePolicy::default(),
            }))
        };
        for participation in [
            ChallengeParticipation::Banisher,
            ChallengeParticipation::Victim,
            ChallengeParticipation::ChallengerVictim,
            ChallengeParticipation::DefenderVictim,
        ] {
            let mut non_character = action(false);
            non_character.abilities = vec![participation_trigger(participation)];
            let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &non_character);
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::CharacterOnlyOperation],
                "{participation:?} names the source card as a challenge participant"
            );

            let mut character = character();
            character.abilities = vec![participation_trigger(participation)];
            assert_eq!(
                validate_kind_semantics(Path::new("cards/x.ron"), &character),
                Vec::new(),
                "{participation:?} is valid on a character"
            );
        }

        // Watching another controlled victim says nothing about the source
        // card's own kind, so any card may carry it.
        let mut non_character = action(false);
        non_character.abilities =
            vec![participation_trigger(ChallengeParticipation::AnotherControlledVictim)];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &non_character), Vec::new());
    }

    fn rapunzel_style_effects() -> Vec<EffectExpr> {
        vec![
            EffectExpr::RemoveDamage {
                target: choose_character(),
                amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(3))),
                bind: Some(BindingId::new("damage_removed").expect("valid")),
            },
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::ActualOutcome {
                    effect: EffectStepId::new(0),
                    metric: OutcomeMetric::AmountRemoved,
                }),
                bind: None,
            },
        ]
    }

    #[test]
    fn golden_removal_binding_resolves_for_a_later_clause() {
        let mut definition = character();
        definition.effects = rapunzel_style_effects();
        assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn bindings_established_by_later_clauses_are_unresolved_earlier() {
        let mut definition = character();
        definition.effects = vec![
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::BoundValue(
                    BindingId::new("damage_removed").expect("valid"),
                )),
                bind: None,
            },
            EffectExpr::Bind {
                name: BindingId::new("damage_removed").expect("valid"),
                value: Box::new(ValueExpr::Fixed(1)),
            },
        ];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn bindings_established_inside_a_branch_do_not_escape_it() {
        let inner_bind = EffectExpr::Bind {
            name: BindingId::new("inner").expect("valid"),
            value: Box::new(ValueExpr::Fixed(1)),
        };
        let mut self_contained = character();
        self_contained.effects =
            vec![EffectExpr::Optional { effect: Box::new(inner_bind.clone()), bind_outcome: None }];
        assert_eq!(validate_references(Path::new("cards/x.ron"), &self_contained), Vec::new());

        let mut leaked = character();
        leaked.effects = vec![
            EffectExpr::Optional { effect: Box::new(inner_bind), bind_outcome: None },
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::BoundValue(BindingId::new("inner").expect("valid"))),
                bind: None,
            },
        ];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &leaked);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn named_abilities_are_addressable_by_the_derived_id() {
        let mut definition = character();
        definition.abilities = vec![
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                name: Some("Loving Heart".to_owned()),
                text: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::default(),
            })),
            AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: StaticTarget::Source,
                    characteristic: ModifierCharacteristic::Strength,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    operation: ModifierOperation::Add,
                },
            })),
        ];
        // A grant referencing the derived ID of the named ability resolves.
        definition.abilities.push(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: None,
            text: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GrantAbility {
                target: ObjectRef::Source,
                ability: AbilityId::new("loving_heart").expect("derived id"),
                duration: Duration::ThisTurn,
            },
            usage_policy: UsagePolicy::default(),
        })));
        assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());

        // Two abilities printing the same name cannot share the derived ID.
        let mut definition = character();
        definition.abilities = vec![
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                name: Some("Loving Heart".to_owned()),
                text: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::default(),
            })),
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                name: Some("LOVING HEART".to_owned()),
                text: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::default(),
            })),
        ];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::DuplicateAbilityName]);
    }

    #[test]
    fn authoring_shape_rejects_legacy_conditions_missing_names_and_redundant_sing() {
        let ability = |name: Option<&str>, guard: Option<ConditionExpr>| {
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: name.map(str::to_owned),
                text: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard,
                resolution_condition: None,
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::default(),
            }))
        };
        let active = || Some(ConditionExpr::Predicate(Predicate::ControllerIsActive));
        let path = Path::new("cards/x.ron");

        let mut definition = character();
        definition.abilities = vec![ability(Some("TEST"), None)];
        assert_eq!(validate_authoring_shape(path, &definition), Vec::new());

        definition.abilities = vec![ability(Some("TEST"), active())];
        assert_eq!(
            codes(&validate_authoring_shape(path, &definition)),
            vec![DiagnosticCode::LegacyAbilityCondition]
        );

        definition.abilities = vec![ability(None, None)];
        let diagnostics = validate_authoring_shape(path, &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::MissingAbilityName]);
        assert!(diagnostics[0].message.contains("ability 0"), "{}", diagnostics[0].message);

        definition.abilities = Vec::new();
        definition.text = "PRINTED Text that belongs on an ability.".to_owned();
        assert_eq!(
            codes(&validate_authoring_shape(path, &definition)),
            vec![DiagnosticCode::MisplacedCardText]
        );

        let mut song = character();
        song.kind = CardKind::Action { song: true };
        song.play_options = vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }];
        assert_eq!(
            codes(&validate_authoring_shape(path, &song)),
            vec![DiagnosticCode::RedundantPlayOption]
        );
    }

    #[test]
    fn an_inline_selection_cannot_be_referenced_by_name() {
        // An inline selection is used by exactly its own effect; a later
        // step referencing a binding that was never established fails.
        let mut definition = character();
        definition.effects = vec![
            EffectExpr::Exert {
                target: ObjectRef::Select(Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Opponent,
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
                })),
                bind: None,
            },
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::BoundValue(BindingId::new("chosen").expect("valid"))),
                bind: None,
            },
        ];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn effect_steps_must_precede_their_actual_outcome_reads() {
        let mut definition = character();
        definition.effects = vec![EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::ActualOutcome {
                effect: EffectStepId::new(3),
                metric: OutcomeMetric::AmountRemoved,
            }),
            bind: None,
        }];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
        definition.effects = rapunzel_style_effects();
        assert_eq!(validate_references(Path::new("cards/x.ron"), &definition), Vec::new());
    }

    #[test]
    fn ability_grants_must_reference_carried_abilities() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("known_ability").expect("valid"),
            name: None,
            text: None,
            cost: CostExpr::None,
            usage_policy: UsagePolicy::default(),
            effect: EffectExpr::Sequence(vec![]),
        }))];
        definition.effects = vec![
            EffectExpr::GrantAbility {
                target: ObjectRef::ThisCard,
                ability: AbilityId::new("known_ability").expect("valid"),
                duration: Duration::ThisTurn,
            },
            EffectExpr::GrantAbility {
                target: ObjectRef::ThisCard,
                ability: AbilityId::new("typoed_ability").expect("valid"),
                duration: Duration::ThisTurn,
            },
        ];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedAbilityReference]);
    }

    fn pay_then_cost(cost: CostExpr) -> CardDefinition {
        let mut def = character();
        def.effects = vec![EffectExpr::PayThen {
            cost: Box::new(cost),
            effect: Box::new(EffectExpr::Sequence(vec![])),
            bind_payment: None,
        }];
        def
    }

    fn selection(zone: Zone, kind: KindFilter) -> CardSelection {
        CardSelection {
            query: CardQuery {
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
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    #[test]
    fn an_explicit_shift_option_on_a_shift_keyword_is_redundant() {
        let mut definition = character();
        definition.keywords = vec![Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(4))),
            target_requirement: ShiftTargetRequirement::SameName,
        }];
        definition.play_options = vec![PlayOption {
            kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
            cost: CostExpr::None,
        }];
        let diagnostics = validate_authoring_shape(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::RedundantPlayOption]);
    }

    #[test]
    fn an_explicit_shift_option_without_the_keyword_is_reported() {
        let mut definition = character();
        definition.play_options = vec![PlayOption {
            kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
            cost: CostExpr::Ink(ValueExpr::Fixed(4)),
        }];
        let diagnostics = validate_authoring_shape(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ShiftOptionWithoutKeyword]);
    }

    #[test]
    fn activated_ability_costs_are_shape_validated() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("costly_activation").expect("valid"),
            name: Some("COSTLY".to_owned()),
            text: None,
            cost: CostExpr::All(vec![]),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::EmptyCostSet]);
    }

    #[test]
    fn play_option_costs_are_shape_validated() {
        let mut definition = character();
        definition.play_options = vec![PlayOption {
            kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
            cost: CostExpr::Ink(ValueExpr::Fixed(-1)),
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::NegativeCostAmount]);
    }

    #[test]
    fn shift_keyword_costs_are_shape_validated() {
        let mut definition = character();
        definition.keywords = vec![Keyword::Shift {
            cost: Box::new(CostExpr::All(vec![])),
            target_requirement: ShiftTargetRequirement::SameName,
        }];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::EmptyCostSet]);
    }

    #[test]
    fn activated_ability_costs_are_reference_checked() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
            id: AbilityId::new("costly_activation").expect("valid"),
            name: Some("COSTLY".to_owned()),
            text: None,
            cost: CostExpr::Exert(Box::new(CardSelection {
                query: CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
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
                    exclude: None,
                    at_location: None,
                    dynamic_cost: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
            usage_policy: UsagePolicy::Unlimited,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
        }))];
        // An exert cost must exert from the play zone, not from a hand
        // (CR 3.1.2 zone rules for costs).
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CostSelectionZone]);
    }

    #[test]
    fn a_trigger_condition_with_an_unknown_binding_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("CONDITIONAL".to_owned()),
            text: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: vec![],
            origin: None,
            condition: Some(unknown_binding_condition("missing")),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_payment_reduction_condition_with_an_unknown_binding_is_rejected() {
        // The reduction's condition re-evaluates at quotation time, outside
        // the effect sequence, so a binding it cannot resolve fails loudly
        // at authoring time instead of never applying at runtime.
        let mut definition = action(false);
        definition.effects = vec![EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(1)),
            kind: None,
            duration: Duration::ThisTurn,
            condition: Some(unknown_binding_condition("missing")),
        }];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_challenge_defender_query_with_an_unknown_binding_is_rejected() {
        // The predicate's participant query is validated like any other:
        // an unresolvable reference inside `other` must fail at authoring
        // time, not silently match nothing at evaluation.
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("DEFENDER GATE".to_owned()),
            text: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: vec![],
            origin: None,
            condition: Some(ConditionExpr::Predicate(Predicate::InChallengeWith {
                role: lorcana_core::expression::values::ChallengeRole::Challenger,
                other: Box::new(CardQuery {
                    filter_group: Some(BindingId::new("missing").expect("valid")),
                    ..CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Location)
                }),
            })),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_source_scoped_payment_reduction_condition_is_accepted() {
        // The "a character here" wording: a source-scoped at-location query
        // needs no binding, so it validates cleanly.
        let mut definition = action(false);
        let mut query = selection(Zone::Play, KindFilter::Character).query;
        query.at_location = Some(AtLocationFilter::Source);
        definition.effects = vec![EffectExpr::CreatePaymentReduction {
            amount: Box::new(ValueExpr::Fixed(1)),
            kind: Some(KindFilter::Item),
            duration: Duration::ThisTurn,
            condition: Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(query)))),
        }];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert!(
            diagnostics.is_empty(),
            "a well-formed conditional reduction validates: {diagnostics:?}"
        );
    }

    #[test]
    fn a_ready_trigger_with_a_foreign_card_filter_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ALWAYS TOGETHER".to_owned()),
            text: None,
            trigger: TriggerExpr::ObjectReadied {
                card: Some(Box::new(ReferenceExpr::TriggeringCard)),
                player: Some(PlayerRef::You),
            },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn a_ready_trigger_scoped_to_the_iterated_player_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ALWAYS TOGETHER".to_owned()),
            text: None,
            trigger: TriggerExpr::ObjectReadied {
                card: Some(Box::new(ReferenceExpr::ThisCard)),
                player: Some(PlayerRef::Iterated),
            },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn a_ready_trigger_on_the_source_with_a_player_scope_is_accepted() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ALWAYS TOGETHER".to_owned()),
            text: None,
            trigger: TriggerExpr::ObjectReadied {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: Some(PlayerRef::You),
            },
            triggers: vec![],
            origin: None,
            condition: Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left: Box::new(ValueExpr::Fixed(2)),
                op: ComparisonOp::GreaterOrEqual,
                right: Box::new(ValueExpr::Fixed(2)),
            })),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::Fixed(2)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert!(diagnostics.is_empty(), "a well-formed ready trigger validates: {diagnostics:?}");
    }

    #[test]
    fn a_damage_taken_trigger_with_a_foreign_card_filter_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("RELENTLESS".to_owned()),
            text: None,
            trigger: TriggerExpr::CharacterDamaged {
                card: Some(Box::new(ReferenceExpr::TriggeringCard)),
                victim: Some(PlayerRef::Opponent),
            },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn a_damage_taken_trigger_scoped_to_the_iterated_player_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("RELENTLESS".to_owned()),
            text: None,
            trigger: TriggerExpr::CharacterDamaged {
                card: None,
                victim: Some(PlayerRef::Iterated),
            },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn a_damage_removed_trigger_with_a_foreign_card_filter_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("OLDEST AND WISEST".to_owned()),
            text: None,
            trigger: TriggerExpr::DamageRemoved {
                card: Some(Box::new(CardQuery {
                    keyword: None,
                    zone: Zone::Hand,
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
                    exclude: None,
                    at_location: None,
                    dynamic_cost: None,
                })),
                player: Some(PlayerRef::You),
            },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn a_damage_removed_trigger_scoped_to_the_iterated_player_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("OLDEST AND WISEST".to_owned()),
            text: None,
            trigger: TriggerExpr::DamageRemoved { card: None, player: Some(PlayerRef::Iterated) },
            triggers: vec![],
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidTriggerScope]);
    }

    #[test]
    fn well_formed_damage_triggers_are_accepted() {
        for trigger in [
            TriggerExpr::CharacterDamaged {
                card: Some(Box::new(ReferenceExpr::Source)),
                victim: Some(PlayerRef::Opponent),
            },
            TriggerExpr::DamageRemoved { card: None, player: Some(PlayerRef::You) },
        ] {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                name: Some("DAMAGE WATCHER".to_owned()),
                text: None,
                trigger,
                triggers: vec![],
                origin: None,
                condition: None,
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::GainLore {
                    player: PlayerRef::You,
                    amount: Box::new(ValueExpr::Fixed(1)),
                    bind: None,
                },
                usage_policy: UsagePolicy::Unlimited,
            }))];
            let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
            assert!(
                diagnostics.is_empty(),
                "a well-formed damage trigger validates: {diagnostics:?}"
            );
        }
    }

    // ------------------------------------------------------------------
    // Round-4 vocabulary validation
    // ------------------------------------------------------------------

    fn round4_triggered(trigger: TriggerExpr) -> AbilityExpr {
        AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ROUND FOUR".to_owned()),
            text: None,
            trigger,
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::default(),
        }))
    }

    #[test]
    fn discard_triggers_reject_the_iterated_player_and_derived_names() {
        let mut definition = character();
        definition.abilities = vec![round4_triggered(TriggerExpr::CardDiscarded {
            filter: None,
            player: Some(PlayerRef::Iterated),
        })];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope],
            "the iterated player can never resolve in a trigger scope"
        );

        let mut definition = character();
        definition.abilities = vec![round4_triggered(TriggerExpr::CardDiscarded {
            filter: Some(lorcana_core::expression::values::DiscardedCardFilter {
                kind: None,
                classifications: None,
                name: Some(lorcana_core::expression::values::NameFilter {
                    name: "x".to_owned(),
                    mode: NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Source)),
                }),
            }),
            player: Some(PlayerRef::OwnerOf(BindingId::new("its_item").expect("valid"))),
        })];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::InvalidTriggerScope, DiagnosticCode::InvalidTriggerScope],
            "a binding-derived owner and a reference-derived name never resolve"
        );
    }

    #[test]
    fn played_card_trigger_filters_reject_derived_names_and_accept_the_source_relation() {
        let mut definition = item();
        definition.abilities = vec![round4_triggered(TriggerExpr::CardPlayed {
            kind: KindFilter::Item,
            player: PlayerRef::You,
            filter: Some(lorcana_core::expression::values::PlayedCardFilter {
                source: lorcana_core::expression::values::PlayedCardSource::OtherThanSource,
                classifications: None,
                name: Some(lorcana_core::expression::values::NameFilter {
                    name: "x".to_owned(),
                    mode: NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Source)),
                }),
                cost: None,
                stat: None,
                play: None,
            }),
        })];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope],
            "a reference-derived name can never match a played card"
        );

        let mut definition = item();
        definition.abilities = vec![round4_triggered(TriggerExpr::CardPlayed {
            kind: KindFilter::Item,
            player: PlayerRef::You,
            filter: Some(lorcana_core::expression::values::PlayedCardFilter {
                source: lorcana_core::expression::values::PlayedCardSource::OtherThanSource,
                classifications: None,
                name: None,
                cost: None,
                stat: None,
                play: None,
            }),
        })];
        assert!(
            validate_kind_semantics(Path::new("cards/x.ron"), &definition).is_empty(),
            "'whenever you play another item' is a valid play trigger"
        );
    }

    #[test]
    fn play_prevention_statics_validate_their_player_scope() {
        use lorcana_core::expression::values::KindFilter;
        let locker = |players: PlayerRef| {
            let mut definition = item();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("LOCK".to_owned()),
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::PreventPlay { players, kind: KindFilter::Action },
            }))];
            definition
        };
        for players in [PlayerRef::You, PlayerRef::Opponent, PlayerRef::Any] {
            assert!(
                validate_kind_semantics(Path::new("cards/x.ron"), &locker(players.clone()))
                    .is_empty(),
                "a static may prevent plays for {players:?}"
            );
        }
        for players in [PlayerRef::Iterated, PlayerRef::OwnerOf(BindingId::new("x").expect("x"))] {
            assert_eq!(
                codes(&validate_kind_semantics(Path::new("cards/x.ron"), &locker(players))),
                vec![DiagnosticCode::InvalidTriggerScope],
                "a static cannot scope plays to a player that never resolves"
            );
        }
    }

    #[test]
    fn played_card_stat_filters_walk_their_value_expression() {
        use lorcana_core::expression::values::StatFilter;
        let stat = |value: ValueExpr| lorcana_core::expression::values::PlayedCardFilter {
            source: lorcana_core::expression::values::PlayedCardSource::Any,
            classifications: None,
            name: None,
            cost: None,
            stat: Some(StatFilter {
                characteristic: lorcana_core::expression::values::Characteristic::Strength,
                op: ComparisonOp::GreaterOrEqual,
                value: Box::new(value),
            }),
            play: None,
        };
        let filter_of = |value: ValueExpr| {
            let mut definition = item();
            definition.abilities = vec![round4_triggered(TriggerExpr::CardPlayed {
                kind: KindFilter::Item,
                player: PlayerRef::You,
                filter: Some(stat(value)),
            })];
            definition
        };

        // A fixed threshold validates cleanly.
        let mut definition = filter_of(ValueExpr::Fixed(4));
        assert!(
            validate_kind_semantics(Path::new("cards/x.ron"), &definition).is_empty(),
            "a fixed stat threshold is a valid play-trigger filter"
        );

        // Trigger filters evaluate without effect bindings, so a binding
        // read in the threshold can never resolve and is reported.
        definition = filter_of(ValueExpr::BoundValue(BindingId::new("never").expect("valid")));
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::UnresolvedBinding],
            "a stat threshold reads no effect bindings at trigger time"
        );

        // A query inside the threshold is walked like any other value.
        definition =
            filter_of(ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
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
                exclude: None,
                at_location: None,
                dynamic_cost: None,
            })))));
        assert!(
            validate_kind_semantics(Path::new("cards/x.ron"), &definition).is_empty(),
            "a count-based stat threshold validates its query"
        );
    }

    fn a_player_lore_condition(player: PlayerRef) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::PlayerLore(player)),
            op: ComparisonOp::Greater,
            right: Box::new(ValueExpr::PlayerLore(PlayerRef::You)),
        })
    }

    #[test]
    fn player_lore_values_reject_multi_player_scopes() {
        for player in [PlayerRef::Opponent, PlayerRef::Any] {
            let mut definition = character();
            definition.abilities = vec![round4_triggered(TriggerExpr::ThisCardPlayed)];
            definition.abilities[0] = AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                name: Some("ROUND FOUR".to_owned()),
                text: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                condition: Some(a_player_lore_condition(player.clone())),
                condition_timing: ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: EffectExpr::Sequence(vec![]),
                usage_policy: UsagePolicy::default(),
            }));
            let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
            assert_eq!(
                codes(&diagnostics),
                vec![DiagnosticCode::InvalidValuePlayerScope],
                "{player:?} cannot resolve to one player"
            );
        }

        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("ROUND FOUR".to_owned()),
            text: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            condition: Some(a_player_lore_condition(PlayerRef::Iterated)),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::default(),
        }))];
        assert!(
            validate_references(Path::new("cards/x.ron"), &definition).is_empty(),
            "You and the iterated player are legal in player-lore values"
        );
    }

    #[test]
    fn a_proposed_event_condition_outside_a_replacement_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("MISPLACED".to_owned()),
            text: None,
            trigger: TriggerExpr::StartOfTurn,
            triggers: vec![],
            origin: None,
            condition: Some(ConditionExpr::Predicate(Predicate::ProposedEvent {
                kind: lorcana_core::expression::values::EventKind::DamageDealt,
                victim: None,
            })),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let mut diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        diagnostics.extend(validate_references(Path::new("cards/x.ron"), &definition));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ProposedEventOutsideReplacement]);
    }

    #[test]
    fn a_replacement_applies_to_may_use_a_proposed_event_condition() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Replacement(Box::new(ReplacementAbility {
            id: None,
            name: Some("SELFLESS PROTECTOR".to_owned()),
            text: None,
            applies_to: ConditionExpr::Predicate(Predicate::ProposedEvent {
                kind: lorcana_core::expression::values::EventKind::DamageDealt,
                victim: Some(Box::new(CardQuery {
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
                    exclude: None,
                    at_location: None,
                    dynamic_cost: None,
                })),
            }),
            effect: EffectExpr::Sequence(vec![]),
            duration: Duration::IndefiniteWhileSourceInPlay,
        }))];
        let mut diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        diagnostics.extend(validate_references(Path::new("cards/x.ron"), &definition));
        assert!(
            diagnostics.is_empty(),
            "a replacement's applies_to is the proposed-event scope: {diagnostics:?}"
        );
    }

    #[test]
    fn a_replacement_applies_to_may_gate_on_the_challenge_defender() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Replacement(Box::new(ReplacementAbility {
            id: None,
            name: Some("CHAMPION OF KUMANDRA".to_owned()),
            text: None,
            applies_to: ConditionExpr::All(vec![
                ConditionExpr::Predicate(Predicate::ProposedEvent {
                    kind: lorcana_core::expression::values::EventKind::DamageDealt,
                    victim: Some(Box::new(CardQuery {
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
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    })),
                }),
                ConditionExpr::Predicate(Predicate::ProposedEventChallenge {
                    role: lorcana_core::expression::values::ChallengeRole::Challenger,
                    other: Box::new(CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Opponent,
                        card_type: KindFilter::Character,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: None,
                        state: Some(lorcana_core::expression::values::StateFilter::Damaged),
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                        dynamic_cost: None,
                    }),
                }),
            ]),
            effect: EffectExpr::Sequence(vec![]),
            duration: Duration::IndefiniteWhileSourceInPlay,
        }))];
        let mut diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        diagnostics.extend(validate_references(Path::new("cards/x.ron"), &definition));
        assert!(
            diagnostics.is_empty(),
            "the challenge gate is a proposed-event scope read: {diagnostics:?}"
        );
    }

    #[test]
    fn a_challenge_defender_predicate_outside_a_replacement_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("MISPLACED GATE".to_owned()),
            text: None,
            trigger: TriggerExpr::StartOfTurn,
            triggers: vec![],
            origin: None,
            condition: Some(ConditionExpr::Predicate(Predicate::ProposedEventChallenge {
                role: lorcana_core::expression::values::ChallengeRole::Challenger,
                other: Box::new(CardQuery {
                    keyword: None,
                    zone: Zone::Play,
                    owner: PlayerRef::Opponent,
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
                }),
            })),
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::Unlimited,
        }))];
        let mut diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        diagnostics.extend(validate_references(Path::new("cards/x.ron"), &definition));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::ProposedEventOutsideReplacement]);
    }

    #[test]
    fn an_entry_marker_on_a_character_is_accepted() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("YAWN!".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::EntersPlayExerted,
        }))];
        let mut diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        diagnostics.extend(validate_references(Path::new("cards/x.ron"), &definition));
        assert!(
            diagnostics.is_empty(),
            "the canonical marker is an unconditional while-source-in-play static: {diagnostics:?}"
        );
    }

    #[test]
    fn an_entry_marker_on_a_non_character_is_rejected() {
        let mut definition = item();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("MISPLACED YAWN".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::EntersPlayExerted,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    }

    #[test]
    fn a_conditional_or_finite_duration_entry_marker_is_rejected() {
        let conditional = || {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("CONDITIONAL YAWN".to_owned()),
                text: None,
                condition: Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::EntersPlayExerted,
            }))];
            definition
        };
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &conditional());
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidEntryMarker]);

        let mut finite = character();
        finite.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("TURN-LONG YAWN".to_owned()),
            text: None,
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::EntersPlayExerted,
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &finite);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidEntryMarker]);
    }

    #[test]
    fn singing_cost_and_permission_grant_statics_are_character_shaped() {
        let singing_cost = || StaticModifier::SingingCost {
            target: StaticTarget::Source,
            amount: Box::new(ValueExpr::Fixed(2)),
        };
        let grant = || StaticModifier::GrantPermission {
            target: StaticTarget::Source,
            grant: lorcana_core::expression::ability::PermissionGrant::ChallengeReadyCharacters,
        };

        // A character carries both continuous statics clean.
        for modifier in [singing_cost(), grant()] {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("SHAPE".to_owned()),
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier,
            }))];
            assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());
        }

        // Singing and the challenge-ready grant are character actions: the
        // same statics on an item are rejected.
        for modifier in [singing_cost(), grant()] {
            let mut definition = item();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("MISPLACED".to_owned()),
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier,
            }))];
            assert_eq!(
                codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
                vec![DiagnosticCode::CharacterOnlyOperation]
            );
        }
    }

    #[test]
    fn can_take_challenge_damage_statics_are_character_shaped() {
        let challenge_damage = || StaticModifier::Prevent {
            target: StaticTarget::Source,
            permission: Permission::ChallengeDamage,
        };

        // A character carries the static clean.
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("SHAPE".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: challenge_damage(),
        }))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

        // On an item, it is rejected as character-only.
        let mut definition = item();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("MISPLACED".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: challenge_damage(),
        }))];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::CharacterOnlyOperation]
        );
    }

    #[test]
    fn hand_inkable_statics_scope_players_and_kinds_freely() {
        // The Hidden Inkcaster shape is an ITEM: a hand-inkable grant has
        // no character-only concern.
        let mut definition = item();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("FRESH INK".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::HandInkable { player: PlayerRef::You },
        }))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

        // The iterated player and bound-card owners never resolve on a
        // continuous static, so both scopes fail validation.
        for player in
            [PlayerRef::Iterated, PlayerRef::OwnerOf(BindingId::new("held").expect("valid"))]
        {
            let mut definition = character();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("MISPLACED SCOPE".to_owned()),
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::HandInkable { player },
            }))];
            assert_eq!(
                codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
                vec![DiagnosticCode::InvalidTriggerScope]
            );
        }
    }

    #[test]
    fn an_inkable_characteristic_static_scopes_the_hand_only() {
        // The Hidden Inkcaster shape through the generic characteristic
        // path: a hand-zone query over the controller's hand, carried by an
        // item, is the valid form.
        let mut definition = item();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("UNEXPECTED TREASURE".to_owned()),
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
        }))];
        assert_eq!(validate_kind_semantics(Path::new("cards/x.ron"), &definition), Vec::new());

        // Any target outside a hand-zone query would grant inkability the
        // ink action can never consult: a play-zone query, a source target,
        // and an owner that cannot resolve on a continuous static all fail.
        let scope = |target| {
            let mut definition = item();
            definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: Some("MISPLACED".to_owned()),
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target,
                    characteristic: ModifierCharacteristic::Inkable,
                    operation: ModifierOperation::Set,
                    amount: Box::new(ValueExpr::Fixed(1)),
                },
            }))];
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition))
        };
        assert_eq!(
            scope(StaticTarget::Query(Box::new(CardQuery::new(
                Zone::Play,
                PlayerRef::You,
                KindFilter::Any,
            )))),
            vec![DiagnosticCode::InvalidTriggerScope]
        );
        assert_eq!(scope(StaticTarget::Source), vec![DiagnosticCode::InvalidTriggerScope]);
        assert_eq!(
            scope(StaticTarget::Query(Box::new(CardQuery::new(
                Zone::Hand,
                PlayerRef::Iterated,
                KindFilter::Any,
            )))),
            vec![DiagnosticCode::InvalidTriggerScope]
        );
        assert_eq!(
            scope(StaticTarget::Query(Box::new(CardQuery::new(
                Zone::Hand,
                PlayerRef::OwnerOf(BindingId::new("held").expect("valid")),
                KindFilter::Any,
            )))),
            vec![DiagnosticCode::InvalidTriggerScope]
        );
    }

    #[test]
    fn an_effect_created_inkable_modifier_is_rejected() {
        // Hand cards are not in-play objects, so an effect-created inkable
        // modifier has nothing to attach to; the hand-scoped continuous
        // static is the only supported form.
        let mut definition = action(false);
        definition.effects = vec![EffectExpr::ApplyModifier {
            target: ObjectRef::Source,
            characteristic: ModifierCharacteristic::Inkable,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
            operation: ModifierOperation::Set,
            duration: Duration::ThisTurn,
            unless: None,
        }];
        assert_eq!(
            codes(&validate_kind_semantics(Path::new("cards/x.ron"), &definition)),
            vec![DiagnosticCode::InvalidTriggerScope]
        );
    }

    #[test]
    fn a_static_amount_with_an_unknown_binding_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("BOOST".to_owned()),
            text: None,
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::BoundValue(BindingId::new("missing").expect("valid"))),
            },
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_static_target_query_exclude_reference_is_checked() {
        let mut definition = character();
        let mut query = CardQuery {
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
            exclude: Some(Box::new(ReferenceExpr::Binding(
                BindingId::new("missing").expect("valid"),
            ))),
            at_location: None,
            dynamic_cost: None,
        };
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("OTHERS".to_owned()),
            text: None,
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(query.clone())),
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);

        // The any-name filter reads its reference the same way.
        query.exclude = None;
        query.name = Some(lorcana_core::expression::values::NameFilter {
            name: String::new(),
            mode: NameMatchMode::AnyNameOf(Box::new(ReferenceExpr::Binding(
                BindingId::new("missing").expect("valid"),
            ))),
        });
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("NAMED".to_owned()),
            text: None,
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Query(Box::new(query)),
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_replacement_applies_to_condition_is_reference_checked() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Replacement(Box::new(ReplacementAbility {
            id: None,
            name: Some("REWRITE".to_owned()),
            text: None,
            applies_to: unknown_binding_condition("missing"),
            effect: EffectExpr::Sequence(vec![]),
            duration: Duration::ThisTurn,
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_while_duration_condition_is_reference_checked() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("WHILE".to_owned()),
            text: None,
            condition: None,
            duration: Duration::While(Box::new(unknown_binding_condition("missing"))),
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    fn unknown_binding_condition(binding: &str) -> ConditionExpr {
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::BoundValue(BindingId::new(binding).expect("valid"))),
            op: ComparisonOp::Equal,
            right: Box::new(ValueExpr::Fixed(1)),
        })
    }

    #[test]
    fn malformed_cost_shapes_produce_stable_diagnostics() {
        let cases: Vec<(CostExpr, DiagnosticCode)> = vec![
            (CostExpr::All(vec![]), DiagnosticCode::EmptyCostSet),
            (CostExpr::OneOf(vec![]), DiagnosticCode::EmptyCostSet),
            (CostExpr::Ink(ValueExpr::Fixed(-1)), DiagnosticCode::NegativeCostAmount),
            (
                CostExpr::LoseLore {
                    player: Chooser::Specific(PlayerRef::You),
                    amount: ValueExpr::Fixed(-2),
                },
                DiagnosticCode::NegativeCostAmount,
            ),
            (
                CostExpr::Exert(Box::new(selection(Zone::Hand, KindFilter::Character))),
                DiagnosticCode::CostSelectionZone,
            ),
            (
                CostExpr::All(vec![
                    CostExpr::Exert(Box::new(selection(Zone::Play, KindFilter::Character))),
                    CostExpr::Exert(Box::new(selection(Zone::Play, KindFilter::Character))),
                ]),
                DiagnosticCode::DuplicateCostObligation,
            ),
            (
                CostExpr::RemoveCounters(lorcana_core::expression::cost::CounterSelection {
                    counter: lorcana_core::expression::cost::CounterId::new("damage")
                        .expect("valid"),
                    quantity: Quantity::AtLeast(1),
                }),
                DiagnosticCode::NonExactCounterQuantity,
            ),
        ];
        for (cost, expected) in cases {
            let diagnostics = validate_references(Path::new("cards/x.ron"), &pay_then_cost(cost));
            assert_eq!(codes(&diagnostics), vec![expected]);
        }
    }

    fn any_of_characteristic_static(target: StaticTarget) -> AbilityExpr {
        AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("ROYAL COUNSEL".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::Characteristic {
                target,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        }))
    }

    fn play_character_query(class: Option<&str>) -> CardQuery {
        CardQuery {
            keyword: None,
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: class
                .map(|value| vec![Classification::from_unchecked(value.to_owned())]),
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

    #[test]
    fn an_empty_any_of_static_target_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![any_of_characteristic_static(StaticTarget::AnyOf(vec![]))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::EmptyAnyOfTarget]);
    }

    #[test]
    fn an_any_of_static_target_with_a_non_character_alternative_is_rejected() {
        let mut definition = character();
        definition.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("STEEL SKIN".to_owned()),
            text: None,
            condition: None,
            duration: Duration::IndefiniteWhileSourceInPlay,
            modifier: StaticModifier::GrantKeyword {
                target: StaticTarget::AnyOf(vec![
                    play_character_query(Some("Prince")),
                    CardQuery {
                        card_type: KindFilter::Item,
                        not_card_type: None,
                        ..play_character_query(None)
                    },
                ]),
                keyword: Keyword::Resist(1),
            },
        }))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::CharacterOnlyOperation]);
    }

    #[test]
    fn an_any_of_static_target_walks_every_alternatives_references() {
        let mut definition = character();
        let mut dangling = play_character_query(Some("Queen"));
        dangling.exclude =
            Some(Box::new(ReferenceExpr::Binding(BindingId::new("missing").expect("valid"))));
        definition.abilities = vec![any_of_characteristic_static(StaticTarget::AnyOf(vec![
            play_character_query(Some("Prince")),
            dangling,
        ]))];
        let diagnostics = validate_references(Path::new("cards/x.ron"), &definition);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnresolvedBinding]);
    }

    #[test]
    fn a_four_classification_any_of_static_target_is_accepted() {
        let mut definition = character();
        definition.abilities = vec![any_of_characteristic_static(StaticTarget::AnyOf(vec![
            play_character_query(Some("Prince")),
            play_character_query(Some("Princess")),
            play_character_query(Some("King")),
            play_character_query(Some("Queen")),
        ]))];
        let diagnostics = validate_kind_semantics(Path::new("cards/x.ron"), &definition);
        assert!(diagnostics.is_empty(), "a royal any-of static validates: {diagnostics:?}");
        assert_eq!(
            validate_references(Path::new("cards/x.ron"), &definition),
            Vec::new(),
            "every alternative's references resolve"
        );
    }
}
