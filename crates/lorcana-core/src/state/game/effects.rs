//! Generated effects, replacement effects, and modifier/keyword-grant
//! lifecycles, including their duration-driven expiry.

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::ability::{AbilityExpr, TriggeredAbility};
use crate::expression::effects::EffectExpr;
use crate::expression::keyword::Keyword;
use crate::expression::values::{Characteristic, ConditionExpr, Duration, ValueExpr};

use crate::state::id::{
    EffectInstanceId, EventId, KeywordGrantId, ModifierId, ObjectInstanceId, PlayerId,
};
use crate::state::keyword::KeywordGrant;
use crate::state::modifier::{
    AmountTiming, ApplicationMode, Modifier, ModifierOperation, RuleModifier,
};

use super::{
    GameState, GameStateError, GeneratedEffect, ReplacementEffect, ReplacementOrigin, TurnPhase,
};
use crate::state::EvalScope;

impl GameState {
    /// Rebuilds printed replacements when an object's top card changes. Only
    /// the current top card supplies rules text; generated replacements are
    /// independent and may outlive that object.
    pub(super) fn refresh_printed_replacements(
        &mut self,
        object_id: ObjectInstanceId,
    ) -> Result<(), GameStateError> {
        let controller = self
            .objects
            .get(&object_id)
            .ok_or(GameStateError::UnknownObject(object_id))?
            .controller;
        self.durations.replacements.retain(|_, replacement| {
            !(replacement.from_printed_ability && replacement.source == Some(object_id))
        });
        let abilities = self.definition_of_object(object_id).map_or_else(Vec::new, |definition| {
            definition
                .abilities
                .iter()
                .filter_map(|expression| match expression {
                    AbilityExpr::Replacement(ability) => Some((**ability).clone()),
                    _ => None,
                })
                .collect()
        });
        for ability in abilities {
            self.create_replacement_with_origin(
                Some(object_id),
                controller,
                ability.applies_to,
                ability.effect,
                ability.duration,
                ReplacementOrigin::Printed,
            )?;
        }
        Ok(())
    }

    /// Creates a generated effect that may outlive its source.
    ///
    /// `trigger` carries the ability the effect resolves when the effect is a
    /// floating or delayed trigger; pass `None` for modifiers and other
    /// payload-free generated effects.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] for durations whose
    /// expiry driver is not modeled (`While`, `UntilConsumed`), or
    /// [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_generated_effect(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        duration: Duration,
        trigger: Option<TriggeredAbility>,
        generation_event: Option<EventId>,
    ) -> Result<EffectInstanceId, GameStateError> {
        self.create_generated_effect_with_bindings(
            source,
            controller,
            duration,
            trigger,
            generation_event,
            BTreeMap::new(),
        )
    }

    /// Creates a generated effect carrying a binding snapshot, for created
    /// triggers whose delayed effect resolves against creation-time
    /// bindings.
    ///
    /// # Errors
    ///
    /// Same as [`Self::create_generated_effect`].
    #[allow(clippy::too_many_arguments)]
    pub fn create_generated_effect_with_bindings(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        duration: Duration,
        trigger: Option<TriggeredAbility>,
        generation_event: Option<EventId>,
        bindings: BTreeMap<crate::expression::values::BindingId, crate::state::context::Binding>,
    ) -> Result<EffectInstanceId, GameStateError> {
        if matches!(duration, Duration::While(_) | Duration::UntilConsumed) {
            // Neither expiry driver exists: condition evaluation and
            // consumption tracking are not modeled for generated effects,
            // so creating one would silently never expire.
            return Err(GameStateError::UnsupportedValue(
                "duration is not yet modeled for generated effects",
            ));
        }
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.events.log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.id_gens.effect.next_id()?;
        let effect = GeneratedEffect {
            id,
            source,
            controller,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.events.sequence,
            generation_event,
            trigger,
            bindings,
        };
        self.durations.generated.insert(id, effect);
        Ok(id)
    }

    /// Stores a replacement effect that rewrites proposed event nodes
    /// before they occur (CR 6.5).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::Id`] when identifiers are exhausted.
    pub fn create_replacement(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        applies_to: ConditionExpr,
        effect: EffectExpr,
        duration: Duration,
    ) -> Result<EffectInstanceId, GameStateError> {
        self.create_replacement_with_origin(
            source,
            controller,
            applies_to,
            effect,
            duration,
            ReplacementOrigin::Generated,
        )
    }

    fn create_replacement_with_origin(
        &mut self,
        source: Option<ObjectInstanceId>,
        controller: PlayerId,
        applies_to: ConditionExpr,
        effect: EffectExpr,
        duration: Duration,
        origin: ReplacementOrigin,
    ) -> Result<EffectInstanceId, GameStateError> {
        if duration == Duration::DuringNextTurnOfTargetController {
            return Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            ));
        }
        let id = self.id_gens.effect.next_id()?;
        let replacement = ReplacementEffect {
            id,
            source,
            from_printed_ability: matches!(origin, ReplacementOrigin::Printed),
            controller,
            applies_to,
            effect,
            duration,
            created_turn: self.turn.number,
            created_sequence: self.events.sequence,
        };
        self.durations.replacements.insert(id, replacement);
        Ok(id)
    }

    /// Adds a characteristic modifier to `target`.
    ///
    /// `generation_event` is the recorded event whose resolution created the
    /// modifier; pass `None` for direct setup outside effect resolution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in play,
    /// [`GameStateError::UnsupportedValue`] when `duration` needs turn
    /// sequencing or consumption tracking, [`GameStateError::UnknownEvent`]
    /// when `generation_event` is not in the event log, or
    /// [`GameStateError::Id`] when identifiers are exhausted.
    #[allow(clippy::too_many_arguments)]
    pub fn add_modifier(
        &mut self,
        target: ObjectInstanceId,
        characteristic: Characteristic,
        operation: ModifierOperation,
        amount: ValueExpr,
        timing: AmountTiming,
        source: Option<EffectInstanceId>,
        duration: Duration,
        application_mode: ApplicationMode,
        generation_event: Option<EventId>,
        controller: PlayerId,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            // Consumption tracking belongs to the payment layer; a
            // characteristic modifier has no use count to exhaust.
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for modifiers",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.events.log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.id_gens.modifier.next_id()?;
        let source_object =
            source.and_then(|s| self.durations.generated.get(&s)).and_then(|e| e.source);
        // Player-relative durations anchor to the creating effect's
        // controller (CR 3.2.1.3, CR 6.1.13), whatever turn the effect
        // resolved during — never to the active player.
        let resolved = if timing == AmountTiming::ResolvedOnce {
            Some(
                i32::try_from(
                    self.evaluate_value_with(
                        &amount,
                        &EvalScope::state_only(source_object, Some(target), controller)
                            .with_excluded(&[id]),
                    )?,
                )
                .map_err(|_| GameStateError::IntegerOverflow)?,
            )
        } else {
            None
        };
        let modifier = Modifier::new(
            id,
            target,
            characteristic,
            operation,
            amount,
            resolved,
            timing,
            source,
            duration,
            application_mode,
            generation_event,
            controller,
            self.turn.number,
            self.events.sequence,
        );
        self.modifier_registry.characteristic.insert(id, modifier);
        Ok(id)
    }

    /// Adds a generated prevention of a rules-governed action on `target`.
    ///
    /// Rule modifiers are target-captured at resolution and carry no amount:
    /// while one is active, the action is prevented regardless of effects or
    /// rules that would otherwise permit it (CR 1.2.2). An optional escape
    /// condition lifts the prevention while it holds for the target.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in
    /// play, [`GameStateError::UnsupportedValue`] for consumption-tracked
    /// durations, [`GameStateError::UnknownEvent`] when `generation_event`
    /// is absent, or [`GameStateError::Id`] when identifiers are exhausted.
    #[allow(clippy::too_many_arguments)]
    pub fn add_rule_modifier(
        &mut self,
        target: ObjectInstanceId,
        permission: crate::expression::ability::Permission,
        source: Option<EffectInstanceId>,
        duration: Duration,
        generation_event: Option<EventId>,
        controller: PlayerId,
        unless: Option<ConditionExpr>,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for rule modifiers",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.events.log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.id_gens.modifier.next_id()?;
        self.modifier_registry.rule.insert(
            id,
            RuleModifier {
                id,
                target,
                permission,
                source,
                duration,
                generation_event,
                controller,
                generation_turn: self.turn.number,
                generation_sequence: self.events.sequence,
                unless,
            },
        );
        Ok(id)
    }

    /// Whether any active generated prevention denies `permission` to
    /// `object`.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated.
    pub fn rule_modifier_prevents(
        &self,
        object: ObjectInstanceId,
        permission: crate::expression::ability::Permission,
    ) -> Result<bool, GameStateError> {
        for modifier in self.modifier_registry.rule.values() {
            if modifier.target == object
                && modifier.permission == permission
                && self.is_rule_modifier_active(modifier)?
            {
                // An escape condition lifts the prevention while it holds
                // for the prevented object ("can't ready unless at a
                // location"). It evaluates state-only, from the creating
                // effect's perspective, against the prevented object.
                if let Some(unless) = &modifier.unless {
                    let controller = self
                        .objects
                        .get(&object)
                        .map_or(modifier.controller, |object| object.controller);
                    let scope = EvalScope::state_only(Some(object), Some(object), controller);
                    if self.evaluate_condition_with(unless, &scope)? {
                        continue;
                    }
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Grants a keyword instance to an in-play object.
    ///
    /// Duplicate grants of a non-valued keyword do not stack (CR 8.1.2):
    /// every grant is recorded, the keyword applies while any active grant
    /// covers it, and the longer duration therefore controls expiry. Valued
    /// keywords such as Challenger keep every instance, each contributing
    /// its own parameter.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in
    /// play, [`GameStateError::UnsupportedValue`] for
    /// [`Duration::UntilConsumed`], [`GameStateError::UnknownEvent`] when
    /// `generation_event` is not in the event log, or
    /// [`GameStateError::Id`] when identifiers are exhausted.
    #[allow(clippy::too_many_arguments)]
    pub fn grant_keyword(
        &mut self,
        target: ObjectInstanceId,
        keyword: Keyword,
        source: Option<ObjectInstanceId>,
        duration: Duration,
        controller: PlayerId,
        generation_event: Option<EventId>,
    ) -> Result<KeywordGrantId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        // Every keyword is character-shaped (CR 8): granting one to another
        // card kind would be a silent no-op, so it fails loudly instead.
        let is_character = self
            .objects
            .get(&target)
            .and_then(crate::state::stack::Object::top_instance)
            .and_then(|top| self.instances.get(&top).map(|instance| &instance.definition_id))
            .is_some_and(|definition_id| {
                self.kind_matches(definition_id, crate::expression::values::KindFilter::Character)
            });
        if !is_character {
            return Err(GameStateError::InvalidMove(
                "keyword grants require a character, not this card kind",
            ));
        }
        if duration == Duration::UntilConsumed {
            // Consumption tracking belongs to the payment layer; a keyword
            // grant has no use count to exhaust.
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for keyword grants",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.events.log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        // CR 8.1.2: a non-valued keyword does not stack. When a duplicate
        // grant applies, the longer-duration instance applies and the other
        // ceases to exist; equal durations keep the incumbent grant.
        if !keyword.is_valued() {
            let incumbent = self.modifier_registry.keyword_grants.values().find_map(|grant| {
                (grant.target == target && grant.keyword.kind() == keyword.kind())
                    .then_some((grant.id, grant.duration.clone()))
            });
            if let Some((incumbent_id, incumbent_duration)) = incumbent {
                if crate::state::keyword::duration_outlasts(&duration, &incumbent_duration) {
                    self.modifier_registry.keyword_grants.remove(&incumbent_id);
                } else {
                    return Ok(incumbent_id);
                }
            }
        }
        let id = self.id_gens.keyword_grant.next_id()?;
        self.modifier_registry.keyword_grants.insert(
            id,
            KeywordGrant {
                id,
                target,
                keyword,
                source,
                duration,
                controller,
                created_turn: self.turn.number,
                created_sequence: self.events.sequence,
                generation_event,
            },
        );
        Ok(id)
    }

    /// Whether a generated effect's duration has ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the duration cannot be evaluated.
    pub(crate) fn is_generated_effect_expired(
        &self,
        effect: &GeneratedEffect,
    ) -> Result<bool, GameStateError> {
        match &effect.duration {
            // Active through the whole turn, including the End-of-Turn
            // phase; removal happens at the turn boundary per CR 3.4.
            Duration::ThisTurn => Ok(effect.created_turn != self.turn.number),
            Duration::DuringNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, effect.controller)?;
                Ok(self.turn.number > self.next_turn_of(target, effect.created_turn)?)
            }
            Duration::UntilStartOfNextTurn(player_ref) => {
                let target = self.resolve_duration_player(player_ref, effect.controller)?;
                let next = self.next_turn_of(target, effect.created_turn)?;
                Ok(self.turn.number > next
                    || (self.turn.number == next && self.turn.phase != TurnPhase::StartOfTurn))
            }
            Duration::UntilEvent(query) => {
                // Same watermark rule as modifiers: the generating event's
                // position when known, otherwise creation — only events
                // strictly after the watermark can end the duration.
                let watermark = match effect.generation_event {
                    Some(event_id) => self
                        .events
                        .log
                        .iter()
                        .find(|event| event.id == event_id)
                        .map_or((effect.created_turn, effect.created_sequence), |event| {
                            (event.turn_number, event.sequence)
                        }),
                    None => (effect.created_turn, effect.created_sequence),
                };
                Ok(self.event_occurs_after(query, effect.controller, watermark)?)
            }
            Duration::IndefiniteWhileSourceInPlay => Ok(match effect.source {
                Some(object) => !self.objects.contains_key(&object),
                None => false,
            }),
            Duration::DuringNextTurnOfTargetController => Err(GameStateError::UnsupportedValue(
                "target-controller durations require an affected object",
            )),
            Duration::UntilConsumed | Duration::While(_) => Ok(false),
        }
    }

    /// Removes generated effects whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// effect set is left unchanged.
    pub(crate) fn expire_generated_effects(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for effect in self.durations.generated.values() {
            if !self.is_generated_effect_expired(effect)? {
                alive.insert(effect.id);
            }
        }
        self.durations.generated.retain(|id, _| alive.contains(id));
        // Granted ability instances die with the grant effect that anchors
        // them; instances created for printed triggers carry no anchor and
        // die with their object. The sweep runs at turn boundaries, so a
        // bearer banished mid-turn keeps its granted trigger until then.
        self.ability_instances.retain(|_, instance| {
            instance.grant_effect.map_or(true, |effect| alive.contains(&effect))
        });
        // A removed effect can never resolve again, so its usage receipt is
        // dead weight. Receipts for live effects stay: they are the
        // historical record `usage_turn` queries.
        self.usage_receipts.retain(
            |key, _| !matches!(key, crate::state::context::UsageKey::Effect(id) if !alive.contains(id)),
        );
        Ok(())
    }

    /// Removes replacement effects whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// replacement set is left unchanged.
    pub(crate) fn expire_replacements(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for replacement in self.durations.replacements.values() {
            let expired = match &replacement.duration {
                Duration::ThisTurn => replacement.created_turn != self.turn.number,
                Duration::DuringNextTurn(player_ref) => {
                    let target =
                        self.resolve_duration_player(player_ref, replacement.controller)?;
                    self.turn.number > self.next_turn_of(target, replacement.created_turn)?
                }
                Duration::UntilStartOfNextTurn(player_ref) => {
                    let target =
                        self.resolve_duration_player(player_ref, replacement.controller)?;
                    let next = self.next_turn_of(target, replacement.created_turn)?;
                    self.turn.number > next
                        || (self.turn.number == next && self.turn.phase != TurnPhase::StartOfTurn)
                }
                Duration::UntilEvent(query) => self.event_occurs_after(
                    query,
                    replacement.controller,
                    (replacement.created_turn, replacement.created_sequence),
                )?,
                Duration::IndefiniteWhileSourceInPlay => match replacement.source {
                    Some(object) => !self.objects.contains_key(&object),
                    None => false,
                },
                Duration::DuringNextTurnOfTargetController => {
                    return Err(GameStateError::UnsupportedValue(
                        "target-controller durations require an affected object",
                    ));
                }
                Duration::UntilConsumed | Duration::While(_) => false,
            };
            if !expired {
                alive.insert(replacement.id);
            }
        }
        self.durations.replacements.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes modifiers whose durations have ended.
    ///
    /// Expiry differs from current application: a `DuringNextTurn` modifier
    /// applies nothing before its target turn without having ended, so this
    /// evaluates the duration's end rather than the current contribution.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    pub fn expire_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.modifier_registry.characteristic.values() {
            if !self.is_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.modifier_registry.characteristic.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes rule modifiers whose durations have ended.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// modifier set is left unchanged.
    pub fn expire_rule_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.modifier_registry.rule.values() {
            if !self.is_rule_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.modifier_registry.rule.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Adds a generated permission to `target`: a normally-illegal action
    /// the bearer may take while the grant is active. Grants live in their
    /// own registry; prevention checks never read them.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `target` is not in
    /// play, [`GameStateError::UnsupportedValue`] for consumption-tracked
    /// durations, [`GameStateError::UnknownEvent`] when `generation_event`
    /// is absent, or [`GameStateError::Id`] when identifiers are exhausted.
    pub fn add_permission_modifier(
        &mut self,
        target: ObjectInstanceId,
        grant: crate::expression::ability::PermissionGrant,
        source: Option<EffectInstanceId>,
        duration: Duration,
        generation_event: Option<EventId>,
        controller: PlayerId,
    ) -> Result<ModifierId, GameStateError> {
        if !self.objects.contains_key(&target) {
            return Err(GameStateError::UnknownObject(target));
        }
        if duration == Duration::UntilConsumed {
            return Err(GameStateError::UnsupportedValue(
                "duration requires consumption tracking not modeled for permission modifiers",
            ));
        }
        if let Some(event_id) = generation_event {
            if !self.events.log.iter().any(|event| event.id == event_id) {
                return Err(GameStateError::UnknownEvent(event_id));
            }
        }
        let id = self.id_gens.modifier.next_id()?;
        self.modifier_registry.permission_grants.insert(
            id,
            crate::state::modifier::PermissionModifier {
                id,
                target,
                grant,
                source,
                duration,
                generation_event,
                controller,
                generation_turn: self.turn.number,
                generation_sequence: self.events.sequence,
            },
        );
        Ok(id)
    }

    /// Whether any active permission grant permits `grant` on `object`,
    /// from generated grants or continuous
    /// [`crate::expression::ability::StaticModifier::GrantPermission`]
    /// statics while their source is in play and their condition holds.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration or a static's condition or
    /// target query cannot be evaluated.
    pub fn permission_grant_active(
        &self,
        object: ObjectInstanceId,
        grant: crate::expression::ability::PermissionGrant,
    ) -> Result<bool, GameStateError> {
        for modifier in self.modifier_registry.permission_grants.values() {
            if modifier.target == object
                && modifier.grant == grant
                && self.is_permission_modifier_active(modifier)?
            {
                return Ok(true);
            }
        }
        self.static_permission_grant_applies(object, grant)
    }

    /// Removes keyword grants whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// grant set is left unchanged.
    pub fn expire_keyword_grants(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for grant in self.modifier_registry.keyword_grants.values() {
            if !self.is_keyword_grant_expired(grant)? {
                alive.insert(grant.id);
            }
        }
        self.modifier_registry.keyword_grants.retain(|id, _| alive.contains(id));
        Ok(())
    }

    /// Removes permission modifiers whose durations have ended at the turn
    /// boundary.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a duration cannot be evaluated; the
    /// grant set is left unchanged.
    pub fn expire_permission_modifiers(&mut self) -> Result<(), GameStateError> {
        let mut alive = BTreeSet::new();
        for modifier in self.modifier_registry.permission_grants.values() {
            if !self.is_permission_modifier_expired(modifier)? {
                alive.insert(modifier.id);
            }
        }
        self.modifier_registry.permission_grants.retain(|id, _| alive.contains(id));
        Ok(())
    }
}
