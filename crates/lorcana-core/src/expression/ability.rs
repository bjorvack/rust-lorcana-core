//! Ability categories: triggered, activated, static, and replacement.
//!
//! Trigger guards, resolution conditions, usage receipts, and alternative
//! triggers are distinct concepts and are modeled as distinct fields.

#![expect(
    clippy::module_name_repetitions,
    reason = "domain types such as `AbilityExpr` intentionally repeat the `ability` module name"
)]

use serde::{Deserialize, Serialize};

use crate::expression::cost::CostExpr;
use crate::expression::effects::{EffectExpr, ModifierCharacteristic, ModifierOperation};
use crate::expression::values::{
    CardQuery, ConditionExpr, Duration, TriggerExpr, UsagePolicy, ValueExpr,
};

/// A stable local ability ID used by grants and ability references.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AbilityId(String);

impl AbilityId {
    /// Builds an ability ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::expression::values::InvalidBindingId`] when the
    /// string is not a valid identifier shape.
    pub fn new(id: &str) -> Result<Self, crate::expression::values::InvalidBindingId> {
        crate::expression::values::BindingId::new(id).map(Self::from_binding)
    }

    /// The ability ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn from_binding(binding: crate::expression::values::BindingId) -> Self {
        Self(String::from(binding))
    }
}

/// An ability that waits for its trigger and is queued according to trigger
/// timing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggeredAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// What causes the ability to trigger.
    pub trigger: TriggerExpr,
    /// Whether the ability is currently allowed to trigger; a false guard
    /// blocks queueing entirely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<ConditionExpr>,
    /// Whether the condition still holds when the ability resolves, checked
    /// late rather than at queue time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_condition: Option<ConditionExpr>,
    /// What the ability resolves.
    pub effect: EffectExpr,
    /// How often the ability may resolve.
    #[serde(default)]
    pub usage_policy: UsagePolicy,
}

/// An ability a player activates by paying its cost.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivatedAbility {
    /// Stable local ID for references.
    pub id: AbilityId,
    /// The cost paid before the effect resolves.
    pub cost: CostExpr,
    /// How often the ability may be used.
    #[serde(default)]
    pub usage_policy: UsagePolicy,
    /// What the ability resolves.
    pub effect: EffectExpr,
}

/// The continuous modifier a static ability applies.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticModifier {
    /// Which cards the modifier applies to.
    pub target_query: Box<CardQuery>,
    /// Which characteristic or rule changes.
    pub characteristic: ModifierCharacteristic,
    /// How the amount combines with the current value.
    pub operation: ModifierOperation,
    /// The continuously recalculated amount.
    pub amount: Box<ValueExpr>,
}

/// An ability that applies while its condition holds, recalculated from
/// current state.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// When the ability applies; always when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionExpr>,
    /// How long the ability applies.
    pub duration: Duration,
    /// The continuous modifier it applies.
    pub modifier: StaticModifier,
}

/// An ability that rewrites proposed events before they occur; it can never
/// be implemented as a post-event undo.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// The proposed events this replacement may rewrite.
    pub applies_to: ConditionExpr,
    /// The rewriting clause.
    pub effect: EffectExpr,
    /// How long the replacement exists.
    pub duration: Duration,
}

/// One of the four ability categories, each with its own timing and
/// application behavior.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbilityExpr {
    /// Waits for its trigger.
    Triggered(Box<TriggeredAbility>),
    /// Activated by paying its cost.
    Activated(Box<ActivatedAbility>),
    /// Applies continuously while its condition holds.
    Static(Box<StaticAbility>),
    /// Rewrites proposed events before they occur.
    Replacement(Box<ReplacementAbility>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_policy_defaults_to_unlimited() {
        assert_eq!(UsagePolicy::default(), UsagePolicy::Unlimited);
    }

    #[test]
    fn ability_ids_share_identifier_validation() {
        assert!(AbilityId::new("gleam_and_glow").is_ok());
        assert!(AbilityId::new("Gleam").is_err());
    }
}
