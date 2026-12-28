//! Schema-owned mappings from closed engine enums to feature indices and
//! vocabulary names.
//!
//! These families are part of the feature schema, not the generated
//! vocabulary: the engine enums are closed, so every variant has a fixed
//! index here and a new engine variant is a compile error at every match —
//! the loud-growth rule. The generated vocabulary covers only
//! registry-derived families (definition IDs, effect ops, trigger kinds,
//! keywords, classifications, play options).

use lorcana_core::expression::ability::StaticModifier;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::expression::values::Characteristic;
use lorcana_core::expression::values::TriggerExpr;
use lorcana_core::schema::{CardKind, Ink};
use lorcana_core::state::ModifierOperation as ViewModifierOperation;
use lorcana_core::state::TurnPhase;
use lorcana_core::state::Visibility;

/// The ink's one-hot index over the schema's fixed ink order (Amber,
/// Amethyst, Emerald, Ruby, Sapphire, Steel).
#[must_use]
pub const fn ink_index(ink: Ink) -> usize {
    match ink {
        Ink::Amber => 0,
        Ink::Amethyst => 1,
        Ink::Emerald => 2,
        Ink::Ruby => 3,
        Ink::Sapphire => 4,
        Ink::Steel => 5,
    }
}

/// The card-kind feature index: character 0, action 1, item 2, location 3.
#[must_use]
pub const fn kind_index(kind: &CardKind) -> usize {
    match kind {
        CardKind::Character { .. } => 0,
        CardKind::Action { .. } => 1,
        CardKind::Item => 2,
        CardKind::Location { .. } => 3,
    }
}

/// The visibility feature index.
#[must_use]
pub const fn visibility_index(visibility: Visibility) -> usize {
    match visibility {
        Visibility::FaceUp => 0,
        Visibility::FaceDown => 1,
        Visibility::Revealed => 2,
        Visibility::PrivatelyKnown(_) => 3,
    }
}

/// The turn-phase feature index.
#[must_use]
pub const fn phase_index(phase: TurnPhase) -> usize {
    match phase {
        TurnPhase::StartOfTurn => 0,
        TurnPhase::Main => 1,
        TurnPhase::EndOfTurn => 2,
    }
}

/// The view-characteristic feature index: the expression-layer
/// `Characteristic` enum the redacted view carries.
#[must_use]
pub const fn view_characteristic_index(characteristic: Characteristic) -> usize {
    match characteristic {
        Characteristic::Strength => 0,
        Characteristic::Willpower => 1,
        Characteristic::Lore => 2,
    }
}

/// The view-modifier operation feature index: the state-layer operation
/// enum the redacted view carries.
#[must_use]
pub const fn view_operation_index(operation: ViewModifierOperation) -> usize {
    match operation {
        ViewModifierOperation::Add => 0,
        ViewModifierOperation::Subtract => 1,
        ViewModifierOperation::Set => 2,
        ViewModifierOperation::Min => 3,
        ViewModifierOperation::Max => 4,
    }
}

/// The keyword's vocabulary-family name.
#[must_use]
pub fn keyword_name(keyword: &Keyword) -> &'static str {
    keyword_kind_name(keyword.kind())
}

/// The keyword-family name of a keyword kind.
#[must_use]
pub const fn keyword_kind_name(
    kind: lorcana_core::expression::keyword::KeywordKind,
) -> &'static str {
    use lorcana_core::expression::keyword::KeywordKind;
    match kind {
        KeywordKind::Bodyguard => "Bodyguard",
        KeywordKind::Challenger => "Challenger",
        KeywordKind::Evasive => "Evasive",
        KeywordKind::Reckless => "Reckless",
        KeywordKind::Rush => "Rush",
        KeywordKind::Resist => "Resist",
        KeywordKind::Shift => "Shift",
        KeywordKind::Singer => "Singer",
        KeywordKind::Support => "Support",
        KeywordKind::Ward => "Ward",
        KeywordKind::SingTogether => "Sing Together",
        KeywordKind::Vanish => "Vanish",
        KeywordKind::Alert => "Alert",
        KeywordKind::Adventurous => "Adventurous",
    }
}

/// The effect clause's vocabulary-family name. Structural clauses
/// (`Sequence`, `Optional`, ...) are named like primitives: the policy
/// reads the clause shape, not just the leaf operation.
#[must_use]
pub fn effect_op_name(effect: &EffectExpr) -> &'static str {
    match effect {
        EffectExpr::Sequence(_) => "Sequence",
        EffectExpr::Optional { .. } => "Optional",
        EffectExpr::If { .. } => "If",
        EffectExpr::ChooseOne { .. } => "ChooseOne",
        EffectExpr::ChooseModes { .. } => "ChooseModes",
        EffectExpr::PayThen { .. } => "PayThen",
        EffectExpr::Bind { .. } => "Bind",
        EffectExpr::Select { .. } => "Select",
        EffectExpr::SelectPlayers { .. } => "SelectPlayers",
        EffectExpr::RecordChosen { .. } => "RecordChosen",
        EffectExpr::ForEachPlayer { .. } => "ForEachPlayer",
        EffectExpr::PhasedForEachPlayer { .. } => "PhasedForEachPlayer",
        EffectExpr::ApplyModifier { .. } => "ApplyModifier",
        EffectExpr::GrantAbility { .. } => "GrantAbility",
        EffectExpr::GrantKeyword { .. } => "GrantKeyword",
        EffectExpr::GrantPermission { .. } => "GrantPermission",
        EffectExpr::DrawCardOwners { .. } => "DrawCardOwners",
        EffectExpr::CreateTrigger { .. } => "CreateTrigger",
        EffectExpr::CreatePaymentReduction { .. } => "CreatePaymentReduction",
        EffectExpr::PlayCards { .. } => "PlayCards",
        EffectExpr::CreateReplacement { .. } => "CreateReplacement",
        EffectExpr::MoveReferencedCards { .. } => "MoveReferencedCards",
        EffectExpr::MoveCards { .. } => "MoveCards",
        EffectExpr::MoveToLocation { .. } => "MoveToLocation",
        EffectExpr::Exert { .. } => "Exert",
        EffectExpr::Ready { .. } => "Ready",
        EffectExpr::DealDamage { .. } => "DealDamage",
        EffectExpr::PutDamage { .. } => "PutDamage",
        EffectExpr::RemoveDamage { .. } => "RemoveDamage",
        EffectExpr::MoveDamage { .. } => "MoveDamage",
        EffectExpr::GainLore { .. } => "GainLore",
        EffectExpr::LoseLore { .. } => "LoseLore",
        EffectExpr::Draw { .. } => "Draw",
        EffectExpr::Discard { .. } => "Discard",
        EffectExpr::Banish { .. } => "Banish",
        EffectExpr::Reveal { .. } => "Reveal",
        EffectExpr::LookAt { .. } => "LookAt",
        EffectExpr::Search { .. } => "Search",
        EffectExpr::Shuffle { .. } => "Shuffle",
        EffectExpr::Unencoded { .. } => "Unencoded",
    }
}

/// The trigger's vocabulary-family name.
#[must_use]
pub fn trigger_kind_name(trigger: &TriggerExpr) -> &'static str {
    match trigger {
        TriggerExpr::ThisCardPlayed => "ThisCardPlayed",
        TriggerExpr::CharacterBanishedInChallenge { .. } => "CharacterBanishedInChallenge",
        TriggerExpr::CharacterBanished { .. } => "CharacterBanished",
        TriggerExpr::CardPlayed { .. } => "CardPlayed",
        TriggerExpr::CharacterQuested { .. } => "CharacterQuested",
        TriggerExpr::CardChosen { .. } => "CardChosen",
        TriggerExpr::CharacterSangSong { .. } => "CharacterSangSong",
        TriggerExpr::CardDrawn { .. } => "CardDrawn",
        TriggerExpr::ChallengeDeclared { .. } => "ChallengeDeclared",
        TriggerExpr::ChallengeDamageDealt { .. } => "ChallengeDamageDealt",
        TriggerExpr::ObjectReadied { .. } => "ObjectReadied",
        TriggerExpr::CharacterDamaged { .. } => "CharacterDamaged",
        TriggerExpr::DamageRemoved { .. } => "DamageRemoved",
        TriggerExpr::CardDiscarded { .. } => "CardDiscarded",
        TriggerExpr::StartOfTurn => "StartOfTurn",
        TriggerExpr::EndOfTurn => "EndOfTurn",
        TriggerExpr::CardLeftPlay { .. } => "CardLeftPlay",
        TriggerExpr::CardMoved { .. } => "CardMoved",
        TriggerExpr::CardInked { .. } => "CardInked",
        TriggerExpr::PaymentApplied { .. } => "PaymentApplied",
        TriggerExpr::CharacterMovedToLocation { .. } => "CharacterMovedToLocation",
        TriggerExpr::EventAtLocation { .. } => "EventAtLocation",
    }
}

/// The static modifier's vocabulary-family name. Static modifiers join the
/// effect-op family: they are what a card does while its condition holds.
#[must_use]
pub fn static_modifier_name(modifier: &StaticModifier) -> &'static str {
    match modifier {
        StaticModifier::Characteristic { .. } => "StaticCharacteristic",
        StaticModifier::GrantKeyword { .. } => "StaticGrantKeyword",
        StaticModifier::GrantKeywords { .. } => "StaticGrantKeywords",
        StaticModifier::GrantAbility { .. } => "StaticGrantAbility",
        StaticModifier::GrantPermission { .. } => "StaticGrantPermission",
        StaticModifier::Prevent { .. } => "StaticPrevent",
        StaticModifier::PreventPlay { .. } => "StaticPreventPlay",
        StaticModifier::PreventChallenge { .. } => "StaticPreventChallenge",
        StaticModifier::PaymentReduction { .. } => "StaticPaymentReduction",
        StaticModifier::SingingCost { .. } => "StaticSingingCost",
        StaticModifier::AdditionalInk { .. } => "StaticAdditionalInk",
        StaticModifier::HandInkable { .. } => "StaticHandInkable",
        StaticModifier::EntersPlayExerted => "StaticEntersPlayExerted",
    }
}

/// The play-option's vocabulary-family name.
#[must_use]
pub fn play_option_name(kind: &lorcana_core::expression::cost::PlayOptionKind) -> &'static str {
    use lorcana_core::expression::cost::PlayOptionKind;
    match kind {
        PlayOptionKind::Normal => "Normal",
        PlayOptionKind::Shift { .. } => "Shift",
        PlayOptionKind::Sing => "Sing",
        PlayOptionKind::Free => "Free",
    }
}

#[cfg(test)]
mod tests {
    use lorcana_core::expression::keyword::KeywordKind;

    use super::keyword_kind_name;

    #[test]
    fn later_set_keyword_names_use_printed_spelling() {
        assert_eq!(keyword_kind_name(KeywordKind::SingTogether), "Sing Together");
        assert_eq!(keyword_kind_name(KeywordKind::Vanish), "Vanish");
    }
}
