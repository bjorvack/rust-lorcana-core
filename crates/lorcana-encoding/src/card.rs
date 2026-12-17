//! Per-card feature extraction over the vocabulary, plus the registry walk
//! that collects every vocabulary family a definition touches.
//!
//! The walk is the single source of family names for both the generated
//! vocabulary (the CLI maps registry walks to `CardVocabulary`) and the
//! encoder: a card's features use exactly the names this module derives,
//! so a regenerated vocabulary can never drift from what encoding looks
//! up.

use std::collections::BTreeSet;

use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::TriggerExpr;
use lorcana_core::schema::{CardDefinition, CardKind};

use crate::names::{
    effect_op_name, ink_index, keyword_name, kind_index, play_option_name, static_modifier_name,
    trigger_kind_name,
};
use crate::vocab::CardVocabulary;

/// The vocabulary family names one card definition touches.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CardFamilies {
    /// Effect-operation names, including structural clauses and static
    /// modifiers.
    pub effect_ops: BTreeSet<String>,
    /// Trigger-kind names, including triggers created inside effects.
    pub trigger_kinds: BTreeSet<String>,
    /// Keyword-family names, including keyword grants inside abilities.
    pub keywords: BTreeSet<String>,
    /// Story-classification names.
    pub classifications: BTreeSet<String>,
    /// Play-option names.
    pub play_options: BTreeSet<String>,
}

/// Collects every vocabulary family name `definition` touches, walking its
/// effects recursively.
#[must_use]
pub fn definition_families(definition: &CardDefinition) -> CardFamilies {
    let mut families = CardFamilies::default();
    for classification in &definition.classifications {
        families.classifications.insert(classification.as_str().to_owned());
    }
    for keyword in &definition.keywords {
        families.keywords.insert(keyword_name(keyword).to_owned());
    }
    for option in &definition.play_options {
        families.play_options.insert(play_option_name(&option.kind).to_owned());
    }
    for effect in &definition.effects {
        walk_effect(effect, &mut families);
    }
    for ability in &definition.abilities {
        walk_ability(ability, &mut families);
    }
    families
}

fn walk_ability(ability: &AbilityExpr, families: &mut CardFamilies) {
    match ability {
        AbilityExpr::Triggered(triggered) => {
            walk_trigger(&triggered.trigger, families);
            walk_effect(&triggered.effect, families);
        }
        AbilityExpr::Activated(activated) => walk_effect(&activated.effect, families),
        AbilityExpr::Static(static_ability) => {
            families.effect_ops.insert(static_modifier_name(&static_ability.modifier).to_owned());
            walk_static_modifier(&static_ability.modifier, families);
        }
        AbilityExpr::Replacement(replacement) => walk_effect(&replacement.effect, families),
        AbilityExpr::Unencoded { .. } => {}
    }
}

fn walk_static_modifier(
    modifier: &lorcana_core::expression::ability::StaticModifier,
    families: &mut CardFamilies,
) {
    use lorcana_core::expression::ability::StaticModifier;
    match modifier {
        StaticModifier::GrantKeyword { keyword, .. } => {
            families.keywords.insert(keyword_name(keyword).to_owned());
        }
        StaticModifier::GrantKeywords { keywords, .. } => {
            for keyword in keywords {
                families.keywords.insert(keyword_name(keyword).to_owned());
            }
        }
        _ => {}
    }
}

fn walk_trigger(trigger: &TriggerExpr, families: &mut CardFamilies) {
    families.trigger_kinds.insert(trigger_kind_name(trigger).to_owned());
}

fn walk_keyword(keyword: &Keyword, families: &mut CardFamilies) {
    families.keywords.insert(keyword_name(keyword).to_owned());
}

/// Recursive effect walk: records every clause's operation name and
/// descends into nested clauses so triggers and granted keywords of
/// composed abilities surface in the families.
#[expect(
    clippy::match_same_arms,
    reason = "structural clauses share one walk shape by design; merging the arms keeps the walker a table"
)]
fn walk_effect(effect: &EffectExpr, families: &mut CardFamilies) {
    families.effect_ops.insert(effect_op_name(effect).to_owned());
    match effect {
        EffectExpr::Sequence(clauses) => {
            for clause in clauses {
                walk_effect(clause, families);
            }
        }
        EffectExpr::Optional { effect, .. }
        | EffectExpr::PayThen { effect, .. }
        | EffectExpr::ForEachPlayer { effect, .. } => walk_effect(effect, families),
        EffectExpr::If { then_effect, else_effect, .. } => {
            walk_effect(then_effect, families);
            if let Some(else_effect) = else_effect {
                walk_effect(else_effect, families);
            }
        }
        EffectExpr::ChooseOne { modes, .. } | EffectExpr::ChooseModes { modes, .. } => {
            for mode in modes {
                walk_effect(mode, families);
            }
        }
        EffectExpr::PhasedForEachPlayer { phases, .. } => {
            for phase in phases {
                walk_effect(phase, families);
            }
        }
        EffectExpr::GrantKeyword { keyword, .. } => walk_keyword(keyword, families),
        EffectExpr::CreateTrigger { trigger, effect, .. } => {
            walk_trigger(trigger, families);
            walk_effect(effect, families);
        }
        EffectExpr::CreateReplacement { effect, .. } => walk_effect(effect, families),
        _ => {}
    }
}

/// The typed-AST features of one card definition, all indices resolved
/// against the vocabulary. Unknown names (a newer set than the vocabulary)
/// take the family's reserved unknown bucket and raise `unknown_hits`.
#[derive(Clone, Debug, PartialEq)]
pub struct CardFeatures {
    /// The definition's vocabulary index.
    pub definition_index: usize,
    /// The printed ink cost.
    pub cost: f32,
    /// Whether the card can be used as ink.
    pub inkable: f32,
    /// The kind-family index (character 0, action 1, item 2, location 3).
    pub kind: usize,
    /// Whether an action is a song.
    pub song: f32,
    /// Printed strength; zero when the kind has none.
    pub strength: f32,
    /// Printed willpower; zero when the kind has none.
    pub willpower: f32,
    /// Printed lore; zero when the kind has none.
    pub lore: f32,
    /// One-hot ink vector over the schema ink order (Amber, Amethyst,
    /// Emerald, Ruby, Sapphire, Steel).
    pub inks: [f32; 6],
    /// Classification indices.
    pub classifications: Vec<usize>,
    /// Keyword indices.
    pub keywords: Vec<usize>,
    /// Effect-op indices.
    pub effect_ops: Vec<usize>,
    /// Trigger-kind indices.
    pub trigger_kinds: Vec<usize>,
    /// Play-option indices.
    pub play_options: Vec<usize>,
    /// How many vocabulary lookups missed; nonzero means low confidence.
    pub unknown_hits: u32,
}

impl CardFeatures {
    /// Whether any vocabulary lookup missed.
    #[must_use]
    pub fn low_confidence(&self) -> bool {
        self.unknown_hits > 0
    }
}

/// Resolves a family name to its index, recording a miss (unknown bucket
/// plus an unknown hit) in `unknown_hits`.
fn index_of(family: &[String], name: &str, unknown_hits: &mut u32) -> usize {
    family.iter().position(|candidate| candidate == name).unwrap_or_else(|| {
        *unknown_hits = unknown_hits.saturating_add(1);
        family.len()
    })
}

/// Encodes one definition's features against `vocabulary`.
#[expect(
    clippy::cast_precision_loss,
    reason = "stats and costs are small bounded integers; f32 width loss is intended"
)]
#[must_use]
pub fn encode_card(definition: &CardDefinition, vocabulary: &CardVocabulary) -> CardFeatures {
    let mut unknown_hits = 0u32;
    let mut inks = [0.0f32; 6];
    for ink in definition.inks.as_slice() {
        inks[ink_index(*ink)] = 1.0;
    }
    let (strength, willpower, lore) = match &definition.kind {
        CardKind::Character { strength, willpower, lore, .. } => {
            (*strength as f32, *willpower as f32, *lore as f32)
        }
        CardKind::Action { .. } | CardKind::Item | CardKind::Location { .. } => (0.0, 0.0, 0.0),
    };
    let song = f32::from(matches!(definition.kind, CardKind::Action { song: true }));

    let families = definition_families(definition);
    let classifications = families
        .classifications
        .iter()
        .map(|name| index_of(&vocabulary.classifications, name, &mut unknown_hits))
        .collect();
    let keywords = families
        .keywords
        .iter()
        .map(|name| index_of(&vocabulary.keywords, name, &mut unknown_hits))
        .collect();
    let effect_ops = families
        .effect_ops
        .iter()
        .map(|name| index_of(&vocabulary.effect_ops, name, &mut unknown_hits))
        .collect();
    let trigger_kinds = families
        .trigger_kinds
        .iter()
        .map(|name| index_of(&vocabulary.trigger_kinds, name, &mut unknown_hits))
        .collect();
    let play_options = families
        .play_options
        .iter()
        .map(|name| index_of(&vocabulary.play_options, name, &mut unknown_hits))
        .collect();

    let (definition_index, definition_misses) = match vocabulary.definition_index(&definition.id) {
        Some(index) => (index, 0),
        None => (vocabulary.definitions.len(), 1),
    };
    unknown_hits = unknown_hits.saturating_add(definition_misses);

    CardFeatures {
        definition_index,
        cost: f32::from(definition.cost),
        inkable: f32::from(definition.inkable),
        kind: kind_index(&definition.kind),
        song,
        strength,
        willpower,
        lore,
        inks,
        classifications,
        keywords,
        effect_ops,
        trigger_kinds,
        play_options,
        unknown_hits,
    }
}
