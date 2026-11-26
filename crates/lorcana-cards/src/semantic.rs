//! Semantic validation of kind-specific operations.
//!
//! The rules engine never silently no-ops an operation a card kind cannot
//! perform. Where the target of an operation is statically known — the
//! card's own `Source`/`ThisCard` references — validation rejects
//! character-only operations on actions and items before the runtime ever
//! sees them. Targets behind bindings are resolved by the binding-reference
//! pass; their kinds are only known at runtime.

use std::path::Path;

use lorcana_core::expression::values::KindFilter;
use lorcana_core::expression::{
    AbilityExpr, EffectExpr, ModifierCharacteristic, ObjectRef, ObjectTarget, PlayOptionKind,
    ReferenceExpr, TriggerExpr,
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

    for ability in &definition.abilities {
        match ability {
            AbilityExpr::Triggered(triggered) => {
                validate_trigger(path, context, &triggered.trigger, &mut diagnostics);
                walk_effect(path, context, &triggered.effect, &mut diagnostics);
            }
            AbilityExpr::Activated(activated) => {
                walk_effect(path, context, &activated.effect, &mut diagnostics);
            }
            AbilityExpr::Static(static_ability) => {
                check_static_modifier(path, &static_ability.modifier, &mut diagnostics);
            }
            AbilityExpr::Replacement(replacement) => {
                walk_effect(path, context, &replacement.effect, &mut diagnostics);
            }
        }
    }
    for effect in &definition.effects {
        walk_effect(path, context, effect, &mut diagnostics);
    }
    diagnostics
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
            | ModifierCharacteristic::CanReady => self.is_character(),
            ModifierCharacteristic::Willpower | ModifierCharacteristic::Lore => {
                matches!(self, Self::Character | Self::Location)
            }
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
    if !context.is_character() {
        for keyword in &definition.keywords {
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

fn validate_trigger(
    path: &Path,
    context: KindContext,
    trigger: &TriggerExpr,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let TriggerExpr::CharacterQuested { card: Some(reference) } = trigger {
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
}

/// Static modifiers apply continuously to a target query; permission
/// modifiers only make sense for characters, and stat modifiers only for
/// kinds that carry statistics.
fn check_static_modifier(
    path: &Path,
    modifier: &lorcana_core::expression::ability::StaticModifier,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let character_only = matches!(
        modifier.characteristic,
        ModifierCharacteristic::CanQuest
            | ModifierCharacteristic::CanChallenge
            | ModifierCharacteristic::CanReady
    );
    let target_is_non_character =
        !matches!(modifier.target_query.card_type, KindFilter::Character | KindFilter::Any);
    if character_only && target_is_non_character {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::CharacterOnlyOperation,
            path,
            "permission modifiers require character targets",
        ));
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
            for clause in clauses {
                walk_effect(path, context, clause, diagnostics);
            }
        }
        EffectExpr::ChooseModes { modes, .. } => {
            for clause in modes {
                walk_effect(path, context, clause, diagnostics);
            }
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
            for phase in phases {
                walk_effect(path, context, phase, diagnostics);
            }
        }
        EffectExpr::ApplyModifier { target, characteristic, .. } => {
            if references_this_definition(target) {
                check_characteristic(path, context, *characteristic, diagnostics);
            }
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
    use std::str::FromStr;

    use super::*;
    use lorcana_core::expression::ability::TriggeredAbility;
    use lorcana_core::expression::cost::{CostExpr, PlayOption, ShiftTargetRequirement};
    use lorcana_core::expression::effects::{AmountSpec, ModifierOperation, ValueTiming};
    use lorcana_core::expression::values::{
        BindingId, CardQuery, CardSelection, Chooser, Distinctness, Duration, KindFilter,
        PlayerRef, Quantity, SelectionVisibility, UsagePolicy, ValueExpr, Zone,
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
            id: CardDefinitionId::from_str(&lorcana_core::schema::slug_from_full_name(&name))
                .expect("valid id"),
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
        ObjectTarget::Select(Box::new(CardSelection {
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
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }))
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
    fn modifiers_for_missing_characteristics_are_rejected() {
        let mut stat_action = action(false);
        stat_action.effects = vec![EffectExpr::ApplyModifier {
            target: ObjectRef::ThisCard,
            characteristic: ModifierCharacteristic::Strength,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(1))),
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,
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
            trigger: TriggerExpr::CharacterQuested { card: Some(Box::new(ReferenceExpr::Source)) },
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Sequence(vec![]),
            usage_policy: UsagePolicy::default(),
        }))];
    }
}
