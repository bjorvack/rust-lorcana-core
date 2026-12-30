//! Duration checkpoints, replacement effects, and game-state checks:
//! the scheduled passes that expire and rewrite work between effects.

use super::Resolver;
use crate::expression::effects::{AmountSpec, EffectExpr, ObjectTarget};
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{Characteristic, ConditionExpr, Duration, EventKind, Zone};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::{EffectCursor, EffectFrame};
use crate::state::events::EventCause;
use crate::state::queue::EffectContext;
use crate::state::EvalScope;
use crate::state::{GameEndReason, GameResult, GameState, Visibility};

impl Resolver {
    /// Expires modifiers and generated effects whose durations ended at
    /// this checkpoint (CR 6.1.13). A floating trigger whose duration
    /// expired is removed, so it can no longer queue.
    ///
    /// Expiry-trigger queueing (triggers caused by an effect expiring) is
    /// extendable by the turn-action work: the vocabulary has no
    /// expiration trigger yet, so expiry itself records no event.
    pub(super) fn run_duration_checkpoint(state: &mut GameState) -> Result<(), ResolutionError> {
        let mut expired_modifiers = Vec::new();
        for modifier in state.modifier_registry.characteristic.values() {
            if state.is_modifier_expired(modifier)? {
                expired_modifiers.push(modifier.id);
            }
        }
        for id in expired_modifiers {
            state.modifier_registry.characteristic.remove(&id);
        }
        let mut expired_rule_modifiers = Vec::new();
        for modifier in state.modifier_registry.rule.values() {
            if state.is_rule_modifier_expired(modifier)? {
                expired_rule_modifiers.push(modifier.id);
            }
        }
        for id in expired_rule_modifiers {
            state.modifier_registry.rule.remove(&id);
        }
        let mut expired_effects = Vec::new();
        for effect in state.durations.generated.values() {
            if state.is_generated_effect_expired(effect)? {
                expired_effects.push(effect.id);
            }
        }
        for id in expired_effects {
            state.durations.generated.remove(&id);
        }
        state.expire_replacements()?;
        Ok(())
    }

    /// Collects the replacements that may rewrite the node currently being
    /// proposed, split into self-replacements — the proposing context's own
    /// source — and the remaining applicants, each group in stable
    /// identifier order (CR 6.5.2). Replacements already applied to this
    /// node are excluded: one application applies per event, and duplicate
    /// instances do not stack.
    pub(super) fn applicable_replacements(
        &mut self,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<
        (Vec<crate::state::EffectInstanceId>, Vec<crate::state::EffectInstanceId>),
        ResolutionError,
    > {
        let mut selfs = Vec::new();
        let mut others = Vec::new();
        for replacement in state.durations.replacements.values() {
            if self.applied_replacements.contains(&replacement.id) {
                continue;
            }
            // CR 6.5: the replacement is the ability whose condition it is,
            // so player- and source-relative reads ("a character of yours",
            // "while this character is …") resolve against the
            // replacement's own controller and source — never the
            // proposing effect's, which for damage names the damage
            // source's controller.
            let scope = EvalScope::state_only(
                replacement.source,
                replacement.source,
                replacement.controller,
            )
            .with_resolution(&self.context)
            .with_proposed_event(self.proposed_event.as_ref());
            let applies = state.evaluate_condition_with(&replacement.applies_to, &scope)?;
            if !applies {
                continue;
            }
            if replacement.source == context.source {
                selfs.push(replacement.id);
            } else {
                others.push(replacement.id);
            }
        }
        Ok((selfs, others))
    }

    /// The identity of a replacement effect for the duplicate-instance rule
    /// (CR 6.5.8): two instances of the same effect share its condition, its
    /// rewriting clause, and its duration. The source object, the controller,
    /// and the creation bookkeeping differ per instance and are not part of
    /// the identity.
    fn replacement_identity(
        replacement: &crate::state::game::ReplacementEffect,
    ) -> (&ConditionExpr, &EffectExpr, &Duration) {
        (&replacement.applies_to, &replacement.effect, &replacement.duration)
    }

    /// CR 6.5.8: when the affected player chooses one instance of a
    /// replacement effect, the other offered instances of that same effect
    /// cease to exist — removed from the registry without applying,
    /// consuming receipts, or recording history. Instances of distinct
    /// effects are untouched: they remain applicable to future events.
    pub(crate) fn cease_unchosen_duplicates(
        state: &mut GameState,
        options: &[crate::state::EffectInstanceId],
        chosen: crate::state::EffectInstanceId,
    ) {
        let Some(chosen_effect) = state.durations.replacements.get(&chosen) else {
            return;
        };
        let identity = Self::replacement_identity(chosen_effect);
        let duplicates: Vec<crate::state::EffectInstanceId> = options
            .iter()
            .copied()
            .filter(|id| *id != chosen)
            .filter(|id| {
                state
                    .durations
                    .replacements
                    .get(id)
                    .is_some_and(|other| Self::replacement_identity(other) == identity)
            })
            .collect();
        for id in duplicates {
            state.durations.replacements.remove(&id);
        }
    }

    /// Whether one replacement's `applies_to` holds for `facts`, evaluated
    /// against the replacement's own controller and source. The turn
    /// machine's challenge-damage checkpoint uses this outside any
    /// resolver; the same evaluation rules as
    /// [`Resolver::applicable_replacements`] apply, minus resolution
    /// bindings (a proposed-event condition never reads them — a
    /// binding-reading condition fails loudly here as it does at cost
    /// quotation).
    pub(crate) fn replacement_applies_to_facts(
        state: &GameState,
        replacement: &crate::state::game::ReplacementEffect,
        facts: &crate::state::ProposedEventFacts,
    ) -> Result<bool, ResolutionError> {
        let scope =
            EvalScope::state_only(replacement.source, replacement.source, replacement.controller)
                .with_proposed_event(Some(facts));
        Ok(state.evaluate_condition_with(&replacement.applies_to, &scope)?)
    }

    /// The facts of the event node `clause` would produce, for
    /// proposed-event predicates and the rewrite's proposed amount (CR 6.5).
    /// Only damage-shaped clauses over referenced targets propose facts: a
    /// selection resolves interactively through its own choice work, so
    /// there is nothing to predict, and other clauses record no
    /// damage-shaped event.
    pub(super) fn proposed_event_facts(
        &self,
        clause: Option<&EffectExpr>,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Option<crate::state::ProposedEventFacts>, ResolutionError> {
        let Some(clause) = clause else { return Ok(None) };
        let (kind, target, amount) = match clause {
            // Every printed damage effect deals damage; removal proposes
            // its own event kind.
            EffectExpr::DealDamage { target, amount, .. }
            | EffectExpr::PutDamage { target, amount, .. } => {
                (EventKind::DamageDealt, target, amount)
            }
            EffectExpr::RemoveDamage { target, amount, .. } => {
                (EventKind::DamageRemoved, target, amount)
            }
            _ => return Ok(None),
        };
        let ObjectTarget::Referenced(_) = target else { return Ok(None) };
        let victims = self.resolve_object_target(target, context, state)?;
        let amount = match amount {
            AmountSpec::Exactly(expr) => Some(self.evaluate_value(expr, context, state)?),
            // An up-to amount is chosen interactively; no determined number
            // exists for the rewrite to read.
            AmountSpec::UpTo(_) => None,
        };
        Ok(Some(crate::state::ProposedEventFacts { kind, victims, amount, challenge: None }))
    }

    /// Applies the chosen replacement to the node being proposed: the
    /// rewriting clause becomes the node, the replacement is consumed for
    /// this node so duplicates cannot stack, the instance is spent so it
    /// rewrites exactly one node — sibling clauses continue as originally
    /// defined — and the rewrite resolves against the proposed event's
    /// facts so expressions such as the proposed amount resolve.
    pub(super) fn apply_node_replacement(
        &mut self,
        replacement_id: crate::state::EffectInstanceId,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let Some(replacement) = state.durations.replacements.remove(&replacement_id) else {
            return Err(ResolutionError::Unsupported("the chosen replacement no longer exists"));
        };
        let rewrite = replacement.effect.clone();
        self.applied_replacements.insert(replacement_id);
        let mut context = cursor.top_context();
        // The rewrite is the replacement ability's effect: source-relative
        // references ("this character") read the replacement's own source,
        // not the rewritten clause's.
        if let Some(source) = replacement.source {
            context.source = Some(source);
        }
        context.proposed_event = self.proposed_event.take();
        cursor.frames.push(EffectFrame::Sequence {
            clauses: vec![rewrite],
            next: 0,
            completed_binding: None,
            context,
            from_replacement: true,
        });
        Ok(())
    }

    /// Runs the checkpointed game-state-check fixpoint: scan new events
    /// and queue matching triggers without resolving them, apply all
    /// state-based results found in the check, and repeat until a full pass
    /// finds neither new conditions nor new events (CR 1.8.1).
    ///
    /// Because results apply only at the checkpoint, transient internal
    /// states — such as lethal damage that a later clause removes — never
    /// apply.
    pub(super) fn run_game_state_check(
        &mut self,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        loop {
            let queued = self.queue_triggers_for_new_events(state)?;
            let applied = Self::apply_state_conditions(state)?;
            if !queued && !applied {
                break;
            }
        }
        // CR 1.8.1.4: damage attributes a banishment only since the last
        // game state check, so the attribution window closes when this
        // check completes.
        for object in state.objects.values_mut() {
            object.challenge_damage = None;
        }
        Ok(())
    }

    /// Applies all state-based results found in the check: the 20-lore
    /// victory (CR 1.8.1.1), and in-play objects whose damage has reached
    /// their willpower (CR 1.8.1.4). Returns whether anything was applied.
    pub(super) fn apply_state_conditions(state: &mut GameState) -> Result<bool, ResolutionError> {
        // CR 1.8.1.1 with CR 1.8.5: the condition is met when the check
        // occurs, so current lore totals decide; event history is not
        // consulted. Several eligible players resolve in turn order
        // (CR 1.8.4) — the scan starts at the active player, matching
        // `next_bag_player`'s rotation.
        if state.result.is_none() {
            let order = state.players.all();
            let start =
                order.iter().position(|&player| player == state.players.active()).unwrap_or(0);
            let eligible = (0..order.len()).find_map(|offset| {
                let player = order[(start + offset) % order.len()];
                state.lore_of(player).is_ok_and(|lore| lore >= 20).then_some(player)
            });
            if let Some(winner) = eligible {
                state.result = Some(GameResult { winner, reason: GameEndReason::LoreReached20 });
                return Ok(false);
            }
        }
        let mut lethal = Vec::new();
        for (object_id, object) in &state.objects {
            if !object.is_in_play() || object.damage == 0 {
                continue;
            }
            let willpower =
                i64::from(state.effective_characteristic(*object_id, Characteristic::Willpower)?);
            if i64::from(object.damage) >= willpower {
                lethal.push(*object_id);
            }
        }
        if lethal.is_empty() {
            return Ok(false);
        }
        // All results found in this check apply together, preserving
        // simultaneous causation. Victim provenance is captured before the
        // move because leaving play dissolves the object.
        for object_id in lethal {
            let Some(object) = state.objects.get(&object_id) else { continue };
            let victim_controller = object.controller;
            let challenge_damage = object.challenge_damage;
            // The subject's location is read before the move dissolves the
            // object, so a "while here" trigger can still place the
            // banished character (CR 5.6.6).
            let subject_at_location = object.at_location;
            let mut subject_keywords = Vec::new();
            for kind in KeywordKind::ALL {
                if state.has_keyword(object_id, kind)? {
                    subject_keywords.push(kind);
                }
            }
            let Some(top) = object.top_instance() else { continue };
            let Some(owner) = state.instances.get(&top).map(|instance| instance.owner) else {
                continue;
            };
            state.move_object(object_id, Zone::Discard, owner, Visibility::FaceUp)?;
            // CR 1.8.1.4: a victim of damage taken from a character in
            // a challenge since the last check is banished in the
            // challenge, provenance-distinct from any other banishment.
            state
                .record_event_with_banishment_details(
                    if challenge_damage.is_some() {
                        EventKind::CharacterBanishedInChallenge
                    } else {
                        EventKind::Banished
                    },
                    Some(object_id),
                    EventCause::Rule,
                    victim_controller,
                    vec![top],
                    challenge_damage,
                    subject_keywords,
                    subject_at_location,
                )
                .map_err(ResolutionError::from)?;
        }
        Ok(true)
    }

    /// Evaluates a trigger guard at queue time; no guard means the ability
    /// may always trigger.
    pub(super) fn evaluate_guard(
        &self,
        guard: Option<&ConditionExpr>,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<bool, ResolutionError> {
        match guard {
            None => Ok(true),
            Some(condition) => self.evaluate_condition(condition, context, state),
        }
    }
}
