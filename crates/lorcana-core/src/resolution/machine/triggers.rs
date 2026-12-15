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

#[derive(Clone, Copy)]
struct TriggerWatcher<'a> {
    object_id: ObjectInstanceId,
    controller: PlayerId,
    definition: &'a crate::schema::CardDefinition,
    source_left_play: bool,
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
        // banishment it caused.
        let mut banished_watchers = Vec::new();
        for event in &events {
            if !matches!(event.kind, EventKind::CharacterBanishedInChallenge | EventKind::Banished)
            {
                continue;
            }
            let (Some(object), Some(card)) = (event.source, event.affected_cards.first()) else {
                continue;
            };
            let Some(instance) = state.instances.get(card) else { continue };
            let Some(definition) = state.definition(&instance.definition_id) else { continue };
            banished_watchers.push((object, event.controller, *card, definition.clone()));
        }
        let mut queued = false;
        for event in &events {
            queued = self.queue_object_triggers(state, event)? || queued;
            for (object, controller, _card, definition) in &banished_watchers {
                queued = self.queue_watcher_triggers(
                    state,
                    event,
                    TriggerWatcher {
                        object_id: *object,
                        controller: *controller,
                        definition,
                        source_left_play: true,
                    },
                )? || queued;
            }
            queued = self.queue_generated_triggers(state, event)? || queued;
        }
        Ok(queued)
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
            queued = self.queue_watcher_triggers(
                state,
                event,
                TriggerWatcher {
                    object_id,
                    controller,
                    definition: &definition,
                    source_left_play: false,
                },
            )? || queued;
        }
        Ok(queued)
    }

    /// Queues one event's triggers from one watcher object's triggered
    /// abilities, evaluating match, guard, and usage identity the same way
    /// whether the watcher is in play or a banished victim read through
    /// event provenance.
    fn queue_watcher_triggers(
        &mut self,
        state: &mut GameState,
        event: &crate::state::events::EventRecord,
        watcher: TriggerWatcher<'_>,
    ) -> Result<bool, ResolutionError> {
        let object_id = watcher.object_id;
        let controller = watcher.controller;
        let mut queued = false;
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
            // Each listed occurrence is an independent trigger opportunity;
            // one event may satisfy several, queueing one entry each.
            for trigger in triggered.trigger_occurrences() {
                if !event_matches_trigger(state, event, trigger, Some(object_id), controller)? {
                    continue;
                }
                let instance_id = if watcher.source_left_play {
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
                };
                if !self.evaluate_guard(triggered.queue_condition(), &context, state)? {
                    continue;
                }
                let entry = crate::state::BagEntry::new(
                    next_bag_entry_id(state)?,
                    crate::state::QueuedPayload::Ability(Box::new(triggered.clone())),
                    context,
                );
                state.zones.add_to_bag(entry, controller).map_err(ResolutionError::from)?;
                queued = true;
            }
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
