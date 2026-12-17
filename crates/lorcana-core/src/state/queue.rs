//! Queued resolution work: bag entries and the payloads they carry.
//!
//! A bag entry or queued trigger references the effect and trigger it
//! resolves plus the context captured at creation, instead of a bare effect
//! identifier. Generated and delayed triggers have no defining card left in
//! play to read a payload from at resolve time, so the payload travels with
//! the queued work.

use crate::expression::ability::TriggeredAbility;
use crate::expression::effects::EffectExpr;
use std::collections::BTreeMap;

use super::context::Binding;
use super::id::{CardInstanceId, EffectInstanceId, EventId, ObjectInstanceId, PlayerId};
use crate::expression::values::BindingId;

/// The creation context captured when queued work is created.
///
/// Resolution evaluates references such as `Source` and `TriggeringCard`
/// against this context, so the work stays resolvable after its source card
/// has left play.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectContext {
    /// The in-play object that created this work, if any.
    pub source: Option<ObjectInstanceId>,
    /// The controller of the work at creation.
    pub controller: PlayerId,
    /// The card instance that caused the triggering event, if any.
    pub triggering_card: Option<CardInstanceId>,
    /// The player whose action caused the triggering event, if any.
    pub triggering_player: Option<PlayerId>,
    /// The recorded event that created this work, if any.
    pub generation_event: Option<EventId>,
    /// The player a per-player clause is currently resolving for, when the
    /// work runs inside per-player iteration.
    pub iterated_player: Option<PlayerId>,
    /// The usage receipt key of a queued triggered ability, consumed by its
    /// successful full resolution.
    pub usage_key: Option<super::context::UsageKey>,
    /// The facts of the event node a replacement rewrite is resolving, so
    /// the rewrite can read the proposed event's kind, victims, and amount
    /// (CR 6.5). Set only on a rewrite's context.
    pub proposed_event: Option<crate::state::eval::ProposedEventFacts>,
    /// Bindings a created trigger snapshots at creation, seeded into the
    /// resolving context when the queued work resolves. Empty elsewhere.
    pub bindings: BTreeMap<BindingId, Binding>,
}

impl EffectContext {
    /// Builds a context for work created by `controller` with no source
    /// object, triggering card or player, or generation event.
    #[must_use]
    pub const fn for_controller(controller: PlayerId) -> Self {
        Self {
            source: None,
            controller,
            triggering_card: None,
            triggering_player: None,
            generation_event: None,
            iterated_player: None,
            usage_key: None,
            proposed_event: None,
            bindings: BTreeMap::new(),
        }
    }

    /// The same context carrying a usage receipt key.
    #[must_use]
    pub const fn with_usage_key(mut self, key: super::context::UsageKey) -> Self {
        self.usage_key = Some(key);
        self
    }

    /// The same context resolving for `player` in per-player iteration.
    #[must_use]
    pub const fn for_iterated(mut self, player: PlayerId) -> Self {
        self.iterated_player = Some(player);
        self
    }

    /// The same context carrying a binding snapshot for a created trigger.
    #[must_use]
    pub fn with_bindings(mut self, bindings: BTreeMap<BindingId, Binding>) -> Self {
        self.bindings = bindings;
        self
    }
}

/// What a bag entry resolves.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QueuedPayload {
    /// A triggered ability queued from a trigger occurrence; carries the
    /// trigger, guard, resolution condition, effect, and usage policy.
    Ability(Box<TriggeredAbility>),
    /// A bare effect waiting for its turn to resolve, such as a nested
    /// action waiting for its parent effect to finish.
    Effect(Box<EffectExpr>),
}

impl QueuedPayload {
    /// The effect this payload resolves.
    #[must_use]
    pub fn effect(&self) -> &EffectExpr {
        match self {
            Self::Ability(ability) => &ability.effect,
            Self::Effect(effect) => effect,
        }
    }
}

/// One pending piece of resolution work in a player's bag.
///
/// The entry owns its payload and creation context, so it can be resolved
/// even when the ability's defining card is no longer in play to read from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BagEntry {
    /// The effect instance identifier for this queued work.
    pub effect_id: EffectInstanceId,
    /// The work to resolve.
    pub payload: QueuedPayload,
    /// The context captured when this work was created.
    pub context: EffectContext,
}

impl BagEntry {
    /// Builds a bag entry for `payload` with `context`.
    #[must_use]
    pub fn new(
        effect_id: EffectInstanceId,
        payload: QueuedPayload,
        context: EffectContext,
    ) -> Self {
        Self { effect_id, payload, context }
    }

    /// The effect this entry resolves.
    #[must_use]
    pub fn effect(&self) -> &EffectExpr {
        self.payload.effect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::values::TriggerExpr;
    use crate::expression::ConditionTiming;

    fn payload() -> QueuedPayload {
        QueuedPayload::Effect(Box::new(EffectExpr::GainLore {
            player: crate::expression::values::PlayerRef::You,
            amount: Box::new(crate::expression::values::ValueExpr::Fixed(1)),
            bind: None,
        }))
    }

    #[test]
    fn bag_entry_carries_its_payload_and_context() {
        let expected = EffectContext {
            source: Some(ObjectInstanceId::new(3)),
            controller: PlayerId::new(1),
            triggering_card: Some(CardInstanceId::new(7)),
            triggering_player: Some(PlayerId::new(2)),
            generation_event: None,
            iterated_player: None,
            usage_key: None,
            proposed_event: None,
            bindings: BTreeMap::new(),
        };
        let context = expected.clone();
        let entry = BagEntry::new(EffectInstanceId::new(11), payload(), context);

        assert_eq!(entry.context, expected);
        assert_eq!(
            entry.effect(),
            &EffectExpr::GainLore {
                player: crate::expression::values::PlayerRef::You,
                amount: Box::new(crate::expression::values::ValueExpr::Fixed(1)),
                bind: None,
            }
        );
    }

    #[test]
    fn ability_payload_exposes_its_effect_and_trigger() {
        let ability = TriggeredAbility {
            id: None,
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            name: None,
            text: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::GainLore {
                player: crate::expression::values::PlayerRef::You,
                amount: Box::new(crate::expression::values::ValueExpr::Fixed(2)),
                bind: None,
            },
            usage_policy: crate::expression::values::UsagePolicy::OncePerTurn,
        };
        let payload = QueuedPayload::Ability(Box::new(ability.clone()));

        assert_eq!(payload.effect(), &ability.effect);
    }
}
