//! Trigger queueing and the bag: scanning new events for watchers,
//! generated triggers, and the per-player bag barrier and resolution.

use super::matching::event_matches_trigger;
use super::Resolver;
use super::StepResume;
use crate::expression::ability::TriggeredAbility;
use crate::expression::effects::EffectExpr;
use crate::expression::values::{EventKind, UsagePolicy};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::{
    ChoiceRequest, EffectCursor, PendingChoice, ResolutionOutcome, ResolutionStep,
};
use crate::state::queue::EffectContext;
use crate::state::{GameState, ObjectInstanceId, PlayerId};
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct TriggerWatcher<'a> {
    object_id: ObjectInstanceId,
    controller: PlayerId,
    definition: &'a crate::schema::CardDefinition,
    source_left_play: bool,
    /// Granted complete triggered abilities carried by this object's
    /// ability instances; the bearer is the trigger's source (CR 6.1.13
    /// grant lifetime: the grant expires with its anchor effect).
    granted: &'a [(crate::expression::ability::AbilityId, TriggeredAbility)],
}

impl Resolver {
    /// Queues triggered abilities for events committed since the last
    /// check. Guards evaluate at trigger time; a false guard blocks
    /// queueing entirely. Returns whether anything was queued.
    pub(super) fn queue_triggers_for_new_events(
        &mut self,
        state: &mut GameState,
    ) -> Result<bool, ResolutionError> {
        let mut events = Vec::new();
        while self.scanned_events < state.events.log.len() {
            events.push(state.events.log[self.scanned_events].clone());
            self.scanned_events += 1;
        }
        // CR 1.8.2 leaves-play checks: objects banished in this batch still
        // scan every simultaneous event, not only their own banishment —
        // a banisher dying in the same damage step still sees the
        // banishment it caused. Departures by zone move scan the same way,
        // so a card's own "when he leaves play" ability queues even though
        // the card is no longer in play.
        let mut left_play_watchers = Vec::new();
        for event in &events {
            if !matches!(
                event.kind,
                EventKind::CharacterBanishedInChallenge
                    | EventKind::Banished
                    | EventKind::CardLeftPlay
            ) {
                continue;
            }
            let (Some(object), Some(card)) = (event.source, event.affected_cards.first()) else {
                continue;
            };
            // Banishment events record exactly the victim's top card;
            // departure events record the whole leaving stack bottom to
            // top, so the ability-bearing card is the last instance.
            let card = match event.kind {
                EventKind::CardLeftPlay => event.affected_cards.last().copied().unwrap_or(*card),
                _ => *card,
            };
            let Some(instance) = state.instances.get(&card) else { continue };
            let Some(definition) = state.definition(&instance.definition_id) else { continue };
            left_play_watchers.push((object, event.controller, card, definition.clone()));
        }
        let mut queued = false;
        for event in &events {
            queued = self.queue_object_triggers(state, event)? || queued;
            for (object, controller, _card, definition) in &left_play_watchers {
                // The banished scan reads what was live when the banishment
                // committed, without an expiry check: a grant anchored to
                // the bearer itself reads expired the moment the bearer
                // leaves play, and its banished trigger must still fire
                // (CR 1.8.2). Boundary sweeps remove the instance later.
                let granted = Self::granted_triggered_abilities(state, *object)?;
                queued = self.queue_watcher_triggers(
                    state,
                    event,
                    TriggerWatcher {
                        object_id: *object,
                        controller: *controller,
                        definition,
                        source_left_play: true,
                        granted: &granted,
                    },
                )? || queued;
            }
            queued = self.queue_generated_triggers(state, event)? || queued;
        }
        Ok(queued)
    }

    /// Collects the granted complete triggered abilities one object
    /// carries, skipping grants whose anchor effect has lapsed. Printed
    /// abilities are not included; callers read them from the definition.
    fn granted_triggered_abilities(
        state: &GameState,
        object: ObjectInstanceId,
    ) -> Result<Vec<(crate::expression::ability::AbilityId, TriggeredAbility)>, ResolutionError>
    {
        let mut granted = Vec::new();
        for instance in state.ability_instances.values() {
            if instance.source != object {
                continue;
            }
            let Some(payload) = instance.granted.as_ref() else { continue };
            // A swept anchor means the grant is gone; an unswept but
            // phase-granularly expired one must not queue work either.
            if let Some(anchor) = instance.grant_effect {
                let Some(effect) = state.durations.generated.get(&anchor) else { continue };
                if state.is_generated_effect_expired(effect)? {
                    continue;
                }
            }
            if let crate::expression::ability::AbilityExpr::Triggered(triggered) = payload {
                granted.push((instance.ability_id.clone(), (**triggered).clone()));
            }
        }
        Ok(granted)
    }

    /// Queues one event's triggers from card abilities on in-play objects:
    /// the scan reads the object's top card definition, so a card's
    /// abilities work without a separate registration step. Usage receipts
    /// key by a stable ability instance per object and ability.
    fn queue_object_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
    ) -> Result<bool, ResolutionError> {
        let mut queued = false;
        let object_ids: Vec<ObjectInstanceId> = state.objects.keys().copied().collect();
        for object_id in object_ids {
            let Some(object) = state.objects.get(&object_id) else { continue };
            if !object.is_in_play() {
                continue;
            }
            let controller = object.controller;
            let Some(definition) = state.definition_of_object(object_id) else {
                continue;
            };
            let definition = definition.clone();
            let granted = Self::granted_triggered_abilities(state, object_id)?;
            queued = self.queue_watcher_triggers(
                state,
                event,
                TriggerWatcher {
                    object_id,
                    controller,
                    definition: &definition,
                    source_left_play: false,
                    granted: &granted,
                },
            )? || queued;
        }
        Ok(queued)
    }

    /// Queues one event's triggers from one watcher object's triggered
    /// abilities, evaluating match, guard, and usage identity the same way
    /// whether the watcher is in play or a banished victim read through
    /// event provenance. Printed abilities come from the definition;
    /// granted complete abilities come from the object's ability instances.
    fn queue_watcher_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
        watcher: TriggerWatcher<'_>,
    ) -> Result<bool, ResolutionError> {
        let object_id = watcher.object_id;
        let controller = watcher.controller;
        let mut queued = false;
        let mut printed_ids = std::collections::BTreeSet::new();
        let triggered_abilities: Vec<(usize, TriggeredAbility)> = watcher
            .definition
            .abilities
            .iter()
            .enumerate()
            .filter_map(|(index, ability)| match ability {
                crate::expression::ability::AbilityExpr::Triggered(triggered) => {
                    Some((index, (**triggered).clone()))
                }
                _ => None,
            })
            .collect();
        for (ability_index, triggered) in triggered_abilities {
            // Card data may omit optional local IDs. A positional ID is
            // stable for the loaded definition and keeps usage receipts
            // distinct without silently dropping the ability. A printed
            // name addresses the ability through its derived ID.
            let ability_id = crate::expression::ability::effective_ability_id(
                triggered.id.as_ref(),
                triggered.name.as_deref(),
            )
            .or_else(|| {
                crate::expression::ability::AbilityId::new(&format!("triggered_{ability_index}"))
                    .ok()
            })
            .ok_or(ResolutionError::Unsupported("cannot create positional ability id"))?;
            printed_ids.insert(ability_id.clone());
            queued = self.queue_trigger_occurrences(
                state,
                event,
                object_id,
                controller,
                &ability_id,
                &triggered,
                watcher.source_left_play,
            )? || queued;
        }
        // Granted complete triggered abilities queue like printed ones.
        // A granted copy of an ability the bearer already has printed (a
        // granter granting to itself) must not fire twice, so printed IDs
        // shadow granted ones.
        for (ability_id, triggered) in watcher.granted {
            if printed_ids.contains(ability_id) {
                continue;
            }
            queued = self.queue_trigger_occurrences(
                state,
                event,
                object_id,
                controller,
                ability_id,
                triggered,
                watcher.source_left_play,
            )? || queued;
        }
        Ok(queued)
    }

    /// Queues every occurrence of one triggered ability of one watcher:
    /// event match, guard, usage identity, and bag entry.
    #[expect(
        clippy::too_many_arguments,
        reason = "the parameters mirror the watcher's match and queue inputs"
    )]
    fn queue_trigger_occurrences(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
        object_id: ObjectInstanceId,
        controller: PlayerId,
        ability_id: &crate::expression::ability::AbilityId,
        triggered: &TriggeredAbility,
        source_left_play: bool,
    ) -> Result<bool, ResolutionError> {
        let mut queued = false;
        // Each listed occurrence is an independent trigger opportunity;
        // one event may satisfy several, queueing one entry each.
        for trigger in triggered.trigger_occurrences() {
            if !event_matches_trigger(state, event, trigger, Some(object_id), controller)? {
                continue;
            }
            let instance_id = if source_left_play {
                state.leaves_play_ability_instance(object_id, ability_id.clone(), controller)?
            } else {
                state.ability_instance_for(object_id, ability_id.clone(), controller)?
            };
            let context = EffectContext {
                source: Some(object_id),
                controller,
                triggering_card: event.affected_cards.first().copied(),
                triggering_player: Some(event.controller),
                generation_event: Some(event.id),
                iterated_player: None,
                usage_key: Some(crate::state::UsageKey::Ability(instance_id)),
                proposed_event: None,
                bindings: BTreeMap::new(),
            };
            if !self.evaluate_guard(triggered.queue_condition(), &context, state)? {
                continue;
            }
            // Once-per-turn: if the ability's usage policy is OncePerTurn and
            // it's already been used this turn, skip queuing this occurrence.
            // Failed resolutions (condition failed, targets gone) do not
            // consume the limit; the check at resolution time already handles
            // that case, so we only short-circuit here when the guard passes.
            if triggered.usage_policy == UsagePolicy::OncePerTurn {
                if let Some(key) = context.usage_key {
                    if state.usage_used_this_turn(key) {
                        continue;
                    }
                }
            }
            let entry = crate::state::BagEntry::new(
                next_bag_entry_id(state)?,
                crate::state::QueuedPayload::Ability(Box::new(triggered.clone())),
                context,
            );
            state.zones.add_to_bag(entry, controller).map_err(ResolutionError::from)?;
            queued = true;
        }
        Ok(queued)
    }

    /// Queues one event's floating and delayed triggers carried by
    /// generated effects; they stay active outside their source card's
    /// presence in play.
    fn queue_generated_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
    ) -> Result<bool, ResolutionError> {
        let mut queued = false;
        let generated: Vec<_> = state
            .durations
            .generated
            .values()
            .filter(|effect| effect.trigger.is_some())
            .cloned()
            .collect();
        for effect in generated {
            // Expiry is swept at turn boundaries and duration
            // checkpoints, but phase-granular durations can lapse in
            // between: a dead trigger must not queue work.
            if state.is_generated_effect_expired(&effect)? {
                continue;
            }
            let Some(triggered) = effect.trigger.clone() else { continue };
            let source = effect.source;
            if !event_matches_trigger(state, event, &triggered.trigger, source, effect.controller)?
            {
                continue;
            }
            let context = EffectContext {
                source,
                controller: effect.controller,
                triggering_card: event.affected_cards.first().copied(),
                triggering_player: Some(event.controller),
                generation_event: Some(event.id),
                iterated_player: None,
                usage_key: Some(crate::state::UsageKey::Effect(effect.id)),
                proposed_event: None,
                bindings: effect.bindings.clone(),
            };
            if !self.evaluate_guard(triggered.queue_condition(), &context, state)? {
                continue;
            }
            let entry = crate::state::BagEntry::new(
                next_bag_entry_id(state)?,
                crate::state::QueuedPayload::Ability(Box::new(triggered)),
                context,
            );
            state.zones.add_to_bag(entry, effect.controller).map_err(ResolutionError::from)?;
            queued = true;
        }
        Ok(queued)
    }

    /// Runs the bag process at a barrier: the next player in turn order
    /// with pending abilities chooses one, it resolves fully, a game-state
    /// check runs, and the player continues while they still have abilities
    /// (CR 7.7). New triggers join later passes.
    pub(super) fn run_bag_barrier(
        &mut self,
        state: &mut GameState,
    ) -> Result<StepResume, ResolutionError> {
        let Some(player) = Self::next_bag_player(state) else {
            return Ok(StepResume::Continue);
        };
        let entries: Vec<crate::state::EffectInstanceId> = state
            .zones
            .bag(player)
            .map_err(ResolutionError::from)?
            .iter()
            .map(|entry| entry.effect_id)
            .collect();
        // The empty continuation only carries the chooser: the bag logic
        // runs when the selection resolves.
        let chooser_context = EffectContext::for_controller(player);
        self.pending.push_front(ResolutionStep::Choice {
            request: ChoiceRequest::BagAbility { entries: entries.clone() },
            answer: None,
            continuation: EffectCursor::new(EffectExpr::Sequence(Vec::new()), chooser_context),
            bind_outcome: None,
            action: None,
            chooser: player,
        });
        Ok(StepResume::Suspend(ResolutionOutcome::AwaitingChoice(PendingChoice {
            request: ChoiceRequest::BagAbility { entries },
            chooser: player,
        })))
    }

    /// The next player in turn order, starting from the active player, with
    /// pending bag abilities.
    fn next_bag_player(state: &GameState) -> Option<PlayerId> {
        let order = state.players.all();
        let start = order.iter().position(|&p| p == state.players.active()).unwrap_or(0);
        (0..order.len()).find_map(|offset| {
            let player = order[(start + offset) % order.len()];
            let has_entries = state.zones.bag_is_empty(player).is_ok_and(|empty| !empty);
            has_entries.then_some(player)
        })
    }

    /// Resolves one bag ability: takes the chosen entry from the bag,
    /// evaluates its resolution condition and usage receipts, and schedules
    /// the ability's effect before the finish step.
    pub(super) fn run_bag_resolution(
        &mut self,
        player: PlayerId,
        effect_id: crate::state::EffectInstanceId,
        state: &mut GameState,
    ) -> Result<StepResume, ResolutionError> {
        let entry = state.zones.take_from_bag(player, effect_id).map_err(ResolutionError::from)?;
        let crate::state::QueuedPayload::Ability(ability) = entry.payload else {
            return Err(ResolutionError::Unsupported(
                "only triggered abilities resolve from the bag",
            ));
        };
        let context = entry.context;
        // A created trigger's binding snapshot seeds the resolving context,
        // so the delayed wording's "them" resolves even though the creating
        // resolution finished turns ago. Same-named live bindings are
        // replaced by the snapshot for this resolution.
        for (name, binding) in &context.bindings {
            self.context.seed_binding(name.clone(), binding.clone());
        }
        // The usage key comes from the entry's origin: card abilities key by
        // their ability instance, floating triggers by their generated
        // effect. The queueing step recorded it in the entry's context.
        let usage_key = context.usage_key;

        // The resolution condition is evaluated late, at resolution time.
        if let Some(condition) = ability.resolve_condition() {
            let holds = self.evaluate_condition(condition, &context, state)?;
            if !holds {
                // The ability resolves according to the resolution-time
                // condition: no effect, but it still counts as resolving.
                self.continue_bag_process();
                return Ok(StepResume::Continue);
            }
        }

        // Once-per-turn and once-per-resolution receipts are checked here,
        // at resolution; queueing never consumes them (CR 6.1.13.2).
        if let Some(key) = usage_key {
            let exhausted = match ability.usage_policy {
                UsagePolicy::OncePerTurn => state.usage_used_this_turn(key),
                UsagePolicy::OncePerResolution => self.context.receipt_is_used(key),
                UsagePolicy::Unlimited => false,
            };
            if exhausted {
                self.failures.push(crate::resolution::step::RecordedFailure {
                    kind: crate::resolution::step::FailureKind::UsageExhausted,
                    controller: context.controller,
                    reason: "the ability's usage receipt is already spent",
                });
                self.continue_bag_process();
                return Ok(StepResume::Continue);
            }
        }

        self.pending.push_front(ResolutionStep::BagFinish { player });
        let mut cursor = EffectCursor::new(ability.effect.clone(), context);
        cursor.schedules_check = false;
        cursor.usage_completion = usage_key.map(|key| (key, ability.usage_policy));
        self.pending.push_front(ResolutionStep::Effect { cursor });
        Ok(StepResume::Continue)
    }

    /// Continues the bag process: a game-state check, then the next bag
    /// pass (CR 7.7).
    fn continue_bag_process(&mut self) {
        self.pending.push_front(ResolutionStep::BagBarrier);
        self.pending.push_front(ResolutionStep::GameStateCheck);
    }

    /// Continues the bag process after a resolved ability: a game-state
    /// check, then the next bag pass. The usage receipt was consumed when
    /// the ability's work completed, before any work that completion
    /// scheduled.
    pub(super) fn run_bag_finish(&mut self) -> StepResume {
        self.continue_bag_process();
        StepResume::Continue
    }
}

/// Issues an effect identifier for a queued bag entry.
fn next_bag_entry_id(
    state: &mut GameState,
) -> Result<crate::state::EffectInstanceId, ResolutionError> {
    state.next_effect_id().map_err(ResolutionError::from)
}
