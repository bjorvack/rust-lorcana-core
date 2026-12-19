//! Information-set MCTS: the search agent with machine access (openspec
//! `add-search-and-deck-methodology`, capability `mcts-search`).
//!
//! The agent implements the [`SearchAgent`] plug point (design D5): the
//! runner hands it the machine at the decision point, and it searches by
//! *determinization* — each simulation re-samples every hidden card
//! (both seats' decks, both hands where hidden, hidden inkwell faces)
//! from that seat's known decklist minus the cards the root view shows
//! as observed. No hidden identity is ever read outside a sampled
//! determinization: hidden-ness is decided from the redacted root view,
//! and every sampled definition comes from the decklist-derived pool.
//!
//! Budgets are enforced loudly: a search that exceeds its wall clock
//! with no root statistics, or that is configured with zero simulations,
//! aborts with a diagnostic naming the budget and the decision point.
//! The same seed, view, and budget produce the identical decision — the
//! only nondeterminism is the optional wall-clock cutoff, which by
//! default is off.

use std::time::{Duration, Instant};

use serde::Serialize;

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::state::Zone;
use lorcana_core::turn::{TurnCommand, TurnMachine};

use crate::action::LegalAction;
use crate::agent::{decline_or_first_choice, HeuristicAgent, Knowledge};
use crate::enumerate::{apply, enumerate};
use crate::search::{SearchAgent, SearchContext, SearchError};

/// One determinization's data: the decklist-minus-observed pool and the
/// definitions assigned to the hidden slots, in slot order.
struct Determinization {
    pool: Vec<CardDefinitionId>,
    assigned: Vec<CardDefinitionId>,
}

/// The rollout policy inside simulations (design D9): heuristic-guided
/// by default; uniform-legal kept for measurement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RolloutPolicy {
    /// Optimistic heuristic steps: play the most expensive affordable
    /// character, else quest, else ink, else end the turn.
    Heuristic,
    /// A uniform random draw among the available optimistic categories.
    Uniform,
}

/// The MCTS configuration: budgets, exploration, and rollout shape.
#[derive(Clone, Debug)]
pub struct MctsConfig {
    /// Simulations per decision.
    pub simulations: u32,
    /// How deep the single tree grows before simulations switch to
    /// policy rollouts.
    pub tree_depth: u32,
    /// How many policy actions a rollout may apply past the tree walk
    /// before the lore proxy decides the reward.
    pub rollout_depth: u32,
    /// The UCT exploration constant.
    pub exploration: f64,
    /// The wall-clock budget per decision. `None` (the default) keeps
    /// the search exactly deterministic; a budget that expires with no
    /// root statistics aborts loudly, with partial statistics it decides
    /// from what was searched.
    pub wall_clock: Option<Duration>,
    /// The rollout policy.
    pub rollout_policy: RolloutPolicy,
    /// Whether to record every determinization sample for audit. Off by
    /// default; the redaction test turns it on.
    pub record_determinizations: bool,
}

impl Default for MctsConfig {
    fn default() -> Self {
        Self {
            simulations: 100,
            tree_depth: 24,
            rollout_depth: 32,
            exploration: std::f64::consts::SQRT_2,
            wall_clock: None,
            rollout_policy: RolloutPolicy::Heuristic,
            record_determinizations: false,
        }
    }
}

/// One decision's recorded determinizations: the sample pool the
/// decklist-minus-observed accounting produced, and every per-simulation
/// sample drawn from it.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DeterminizationRecord {
    /// The hidden-information pool (one entry per hidden card slot,
    /// decklist minus observed).
    pub pool: Vec<CardDefinitionId>,
    /// The definitions assigned to hidden slots per simulation, in
    /// slot order.
    pub samples: Vec<Vec<CardDefinitionId>>,
}

/// The information-set MCTS search agent.
#[derive(Debug)]
pub struct MctsAgent {
    name: String,
    config: MctsConfig,
    rng: DeterministicRng,
    determinizations: Vec<DeterminizationRecord>,
}

impl MctsAgent {
    /// Creates an MCTS agent from a per-game seed and seat; the
    /// determinization stream advances deterministically per decision.
    #[must_use]
    pub fn new(seed: u64, seat: usize, config: MctsConfig) -> Self {
        Self {
            name: format!("mcts:{}", config.simulations),
            config,
            rng: DeterministicRng::new(seed ^ (seat as u64)),
            determinizations: Vec::new(),
        }
    }

    /// The determinization records collected when
    /// [`MctsConfig::record_determinizations`] is on, one per decision.
    #[must_use]
    pub fn determinizations(&self) -> &[DeterminizationRecord] {
        &self.determinizations
    }

    /// Re-samples every hidden card in the machine from its owner's
    /// known decklist minus the cards the root view shows as observed.
    ///
    /// Hidden-ness is read from the redacted view (`definition_id`
    /// absent); the true identities behind those slots are never read.
    /// Inkwell slots sample from the pool's inkable subset — a card in
    /// an inkwell is inkable by construction — and the remaining slots
    /// sample uniformly from the rest of the pool. When the pool runs
    /// dry (a decklist that understates the actual cards), the fallback
    /// samples from the full decklist.
    fn determinize(
        machine: &TurnMachine,
        seat: PlayerId,
        decks: &std::collections::BTreeMap<PlayerId, Vec<CardDefinitionId>>,
        knowledge: &Knowledge,
        rng: &mut DeterministicRng,
    ) -> Result<(TurnMachine, Determinization), SearchError> {
        let view = machine.state().view_for(seat).map_err(SearchError::View)?;
        let mut scratch = machine.clone();

        // Hidden slots grouped by owner: (instance, is_inkwell).
        let mut slots: std::collections::BTreeMap<PlayerId, Vec<(CardInstanceId, bool)>> =
            std::collections::BTreeMap::new();
        for (instance, instance_view) in &view.instances {
            if instance_view.definition_id.is_some() {
                continue;
            }
            let Some(location) = instance_view.location else { continue };
            slots
                .entry(instance_view.owner)
                .or_default()
                .push((*instance, location.zone == Zone::Inkwell));
        }

        let mut assigned: Vec<CardDefinitionId> = Vec::new();
        let mut pool: Vec<CardDefinitionId> = Vec::new();
        for (owner, owner_slots) in &slots {
            let Some(decklist) = decks.get(owner) else { continue };
            // Observed copies per definition, from the view only.
            let mut observed: std::collections::BTreeMap<&CardDefinitionId, usize> =
                std::collections::BTreeMap::new();
            for instance_view in view.instances.values() {
                if instance_view.owner != *owner {
                    continue;
                }
                if let Some(definition) = &instance_view.definition_id {
                    *observed.entry(definition).or_insert(0) += 1;
                }
            }
            // The pool: the decklist minus what the view shows.
            let mut remaining_pool: Vec<CardDefinitionId> = Vec::new();
            for definition in decklist {
                let count = observed.entry(definition).or_insert(0);
                if *count > 0 {
                    *count -= 1;
                } else {
                    remaining_pool.push(definition.clone());
                }
            }

            let mut available: Vec<usize> = (0..remaining_pool.len()).collect();
            for (_, is_inkwell) in owner_slots {
                if available.is_empty() {
                    // Decklist fallback when the pool is dry (a
                    // decklist that understates the actual cards).
                    let draw = rng.next_usize(decklist.len()).unwrap_or(0);
                    assigned.push(decklist[draw].clone());
                    continue;
                }
                let pool_index = if *is_inkwell {
                    // An inkwell card is inkable by construction; draw
                    // from the pool's inkable subset.
                    let inkable: Vec<usize> = available
                        .iter()
                        .copied()
                        .filter(|index| {
                            *knowledge.inkable.get(&remaining_pool[*index]).unwrap_or(&false)
                        })
                        .collect();
                    let draw = rng.next_usize(inkable.len().max(available.len())).unwrap_or(0);
                    if inkable.is_empty() {
                        available[draw.min(available.len() - 1)]
                    } else {
                        inkable[draw.min(inkable.len() - 1)]
                    }
                } else {
                    let draw = rng.next_usize(available.len()).unwrap_or(0);
                    available[draw]
                };
                if let Some(position) = available.iter().position(|index| *index == pool_index) {
                    available.remove(position);
                }
                assigned.push(remaining_pool[pool_index].clone());
            }
            pool.extend(remaining_pool);
        }

        // Apply the sampled definitions to the scratch machine's hidden
        // slots, in the order they were collected.
        let mut sample_index = 0;
        for owner_slots in slots.values() {
            for (instance, _) in owner_slots {
                let Some(definition) = assigned.get(sample_index) else { break };
                sample_index += 1;
                if let Some(scratch_instance) = scratch.state_mut().instances.get_mut(instance) {
                    scratch_instance.definition_id = definition.clone();
                }
            }
        }

        Ok((scratch, Determinization { pool, assigned }))
    }

    /// The root decision: the best root edge whose action is in the
    /// root enumeration — highest average reward, then most visits,
    /// then enumeration order. Average reward rather than raw visits:
    /// at small simulation budgets the visit counts are too diffuse to
    /// rank actions (every root action gets one expansion visit), and
    /// the rollout averages are the only signal the search has. With no
    /// searched action that is root-legal (every determinization made it
    /// illegal), the first enumerated action decides — a safe legal
    /// fallback.
    fn root_choice(root: &MctsNode, legal: &[LegalAction]) -> usize {
        let mut best: Option<(usize, f64, u64)> = None;
        for (index, action) in legal.iter().enumerate() {
            let Some(edge) = root.edges.iter().find(|edge| edge.action.as_ref() == Some(action))
            else {
                continue;
            };
            let average = edge.reward / visits_f(edge.visits.max(1));
            let replace = match best {
                Some((_, top_average, top_visits)) => {
                    // `total_cmp` gives the averages a total order; the
                    // visit count breaks exact ties, then enumeration
                    // order (the loop's strict-greater rule) decides.
                    match average.total_cmp(&top_average) {
                        std::cmp::Ordering::Greater => true,
                        std::cmp::Ordering::Equal => edge.visits > top_visits,
                        std::cmp::Ordering::Less => false,
                    }
                }
                None => true,
            };
            if replace {
                best = Some((index, average, edge.visits));
            }
        }
        best.map_or(0, |(index, _, _)| index)
    }
}

impl SearchAgent for MctsAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide_search(&mut self, context: &SearchContext<'_>) -> Result<usize, SearchError> {
        // Mulligan and pending-choice decisions reuse the shared fixed
        // rules: structured decisions outside strategy weighting.
        if matches!(context.legal.first(), Some(LegalAction::Mulligan { .. })) {
            let view = context.machine.state().view_for(context.seat).map_err(SearchError::View)?;
            return Ok(HeuristicAgent::mulligan_choice(&view, context.knowledge, context.legal));
        }
        if context.legal.iter().any(|action| matches!(action, LegalAction::Choice(_))) {
            return Ok(decline_or_first_choice(context.legal));
        }
        if self.config.simulations == 0 {
            return Err(SearchError::BudgetExhausted {
                budget: "simulations",
                decision_index: context.decision_index,
            });
        }

        let mut root = MctsNode::default();
        let started = Instant::now();
        let mut searched = 0u32;
        let mut record = DeterminizationRecord::default();
        while searched < self.config.simulations {
            if let Some(budget) = self.config.wall_clock {
                if started.elapsed() >= budget {
                    if searched == 0 {
                        return Err(SearchError::BudgetExhausted {
                            budget: "wall-clock",
                            decision_index: context.decision_index,
                        });
                    }
                    // A wall-clock cutoff with partial statistics
                    // decides from what was searched; without the
                    // budget the decision is exactly deterministic.
                    break;
                }
            }
            let (mut scratch, determinization) = Self::determinize(
                context.machine,
                context.seat,
                context.decks,
                context.knowledge,
                &mut self.rng,
            )?;
            if self.config.record_determinizations {
                if record.pool.is_empty() {
                    record.pool = determinization.pool;
                }
                record.samples.push(determinization.assigned);
            }
            iterate(&mut root, &mut scratch, context, 0, &mut self.rng, &self.config);
            searched += 1;
        }
        if self.config.record_determinizations {
            self.determinizations.push(record);
        }
        Ok(Self::root_choice(&root, context.legal))
    }
}

/// One searched edge: an action with its statistics and, once expanded
/// into, the child node.
#[derive(Debug, Default)]
struct MctsEdge {
    action: Option<LegalAction>,
    visits: u64,
    reward: f64,
    child: Box<MctsNode>,
}

/// One searched node: aggregated statistics and its edges.
#[derive(Debug, Default)]
struct MctsNode {
    visits: u64,
    reward: f64,
    edges: Vec<MctsEdge>,
}

/// Converts a visit count to a UCT float. Visit counts stay far below
/// 2^52, so the conversion is exact.
#[expect(clippy::cast_precision_loss, reason = "visit counts stay far below the f64 mantissa")]
fn visits_f(visits: u64) -> f64 {
    visits as f64
}

/// Runs one simulation from `node` on the determinized scratch machine:
/// UCT selection while every legal action has an edge, expansion plus
/// policy rollout at the first untried action, statistics updated on
/// every node and edge the path touches.
fn iterate(
    node: &mut MctsNode,
    scratch: &mut TurnMachine,
    context: &SearchContext<'_>,
    depth: u32,
    rng: &mut DeterministicRng,
    config: &MctsConfig,
) -> f64 {
    if let Some(result) = scratch.state().result {
        let reward = terminal_reward(result.winner == context.seat);
        node.visits += 1;
        node.reward += reward;
        return reward;
    }
    let legal = enumerate(scratch);
    if legal.is_empty() {
        // `enumerate` only returns empty on a terminal machine; this
        // branch is defensive against a state the probes cannot act in.
        let reward = lore_proxy(scratch, context.seat);
        node.visits += 1;
        node.reward += reward;
        return reward;
    }

    // Expansion: the first enumerated action without an edge; the
    // policy rollout from the new action supplies its value.
    let untried = legal
        .iter()
        .position(|action| !node.edges.iter().any(|edge| edge.action.as_ref() == Some(action)));
    if let Some(action_index) = untried {
        let action = legal[action_index].clone();
        let reward = if apply(scratch, &action).is_ok() {
            rollout(scratch, context, rng, config)
        } else {
            lore_proxy(scratch, context.seat)
        };
        node.edges.push(MctsEdge {
            action: Some(action),
            visits: 1,
            reward,
            child: Box::default(),
        });
        node.visits += 1;
        node.reward += reward;
        return reward;
    }

    // Selection: UCT among the edges legal in this determinization.
    #[expect(
        clippy::cast_precision_loss,
        reason = "visit counts convert to UCT floats; visit counts stay far below 2^52"
    )]
    let parent_visits = node.visits.max(1) as f64;
    let mut best: Option<(usize, f64)> = None;
    for (edge_index, edge) in node.edges.iter().enumerate() {
        let Some(action) = &edge.action else { continue };
        if !legal.contains(action) {
            continue;
        }
        let exploitation = edge.reward / visits_f(edge.visits);
        let exploration = config.exploration * (parent_visits / visits_f(edge.visits)).ln();
        let score = exploitation + exploration;
        match best {
            Some((_, top)) if score <= top => {}
            _ => best = Some((edge_index, score)),
        }
    }
    let Some((edge_index, _)) = best else {
        let reward = lore_proxy(scratch, context.seat);
        node.visits += 1;
        node.reward += reward;
        return reward;
    };
    let action = node.edges[edge_index].action.clone().unwrap_or_else(|| legal[0].clone());
    let reward = if apply(scratch, &action).is_err() {
        lore_proxy(scratch, context.seat)
    } else if depth + 1 >= config.tree_depth {
        rollout(scratch, context, rng, config)
    } else {
        let child = &mut node.edges[edge_index].child;
        iterate(child, scratch, context, depth + 1, rng, config)
    };
    node.edges[edge_index].visits += 1;
    node.edges[edge_index].reward += reward;
    node.visits += 1;
    node.reward += reward;
    reward
}

/// The policy rollout from the tree walk's end: optimistic heuristic or
/// uniform steps without probing, an end-turn fallback for rejected
/// guesses, and the lore proxy when the horizon caps.
fn rollout(
    scratch: &mut TurnMachine,
    context: &SearchContext<'_>,
    rng: &mut DeterministicRng,
    config: &MctsConfig,
) -> f64 {
    for _ in 0..config.rollout_depth {
        if let Some(result) = scratch.state().result {
            return terminal_reward(result.winner == context.seat);
        }
        if scratch.pending_choice().is_some() {
            let answers = enumerate(scratch);
            let index = decline_or_first_choice(&answers);
            if apply(scratch, &answers[index].clone()).is_err() {
                return lore_proxy(scratch, context.seat);
            }
            continue;
        }
        if let Some(player) = scratch.awaiting_mulligan() {
            let Ok(view) = scratch.state().view_for(player) else {
                return lore_proxy(scratch, context.seat);
            };
            let legal = enumerate(scratch);
            let index = HeuristicAgent::mulligan_choice(&view, context.knowledge, &legal);
            if apply(scratch, &legal[index].clone()).is_err() {
                return lore_proxy(scratch, context.seat);
            }
            continue;
        }
        let actor = scratch.state().players.active();
        let guess = rollout_command(scratch, context, actor, rng, config.rollout_policy);
        let guessed = guess.or(Some(LegalAction::Command(TurnCommand::EndTurn { player: actor })));
        let Some(action) = guessed else {
            return lore_proxy(scratch, context.seat);
        };
        if apply(scratch, &action).is_err() {
            let end = LegalAction::Command(TurnCommand::EndTurn { player: actor });
            if apply(scratch, &end).is_err() {
                return lore_proxy(scratch, context.seat);
            }
        }
    }
    lore_proxy(scratch, context.seat)
}

/// One optimistic rollout command: the policy guesses an action that is
/// *probably* legal and the engine judges the guess (a rejection falls
/// back to ending the turn). No probing — a rollout step costs one
/// submit, not a full enumeration.
fn rollout_command(
    scratch: &TurnMachine,
    context: &SearchContext<'_>,
    actor: PlayerId,
    rng: &mut DeterministicRng,
    policy: RolloutPolicy,
) -> Option<LegalAction> {
    let state = scratch.state();
    let knowledge = context.knowledge;
    let ink: i64 = state.resources.ink_drop_counters.get(&actor).copied().unwrap_or(0).into();

    let hand: Vec<CardInstanceId> =
        state.zones.cards_in_zone(Zone::Hand, actor).unwrap_or_default().to_vec();
    let ready: Vec<ObjectInstanceId> = state
        .objects
        .values()
        .filter(|object| object.controller == actor && object.ready && !object.drying)
        .map(|object| object.id)
        .collect();

    // Optimistic affordability: printed cost against ready ink. A wrong
    // guess costs one rejected submit, not a probe.
    let playable: Vec<CardInstanceId> = hand
        .iter()
        .copied()
        .filter(|card| {
            let definition =
                state.instances.get(card).map(|instance| instance.definition_id.clone());
            let Some(definition) = definition else { return false };
            i64::from(*knowledge.costs.get(&definition).unwrap_or(&0)) <= ink
        })
        .collect();
    let inkable: Vec<CardInstanceId> = hand
        .iter()
        .copied()
        .filter(|card| {
            state
                .instances
                .get(card)
                .map(|instance| instance.definition_id.clone())
                .is_some_and(|definition| *knowledge.inkable.get(&definition).unwrap_or(&false))
        })
        .collect();

    let end = || Some(LegalAction::Command(TurnCommand::EndTurn { player: actor }));
    let mut categories: Vec<u8> = Vec::new();
    if !playable.is_empty() {
        categories.push(0);
    }
    if !ready.is_empty() {
        categories.push(1);
    }
    if !inkable.is_empty() && ink < 10 {
        categories.push(2);
    }
    if categories.is_empty() {
        return end();
    }
    match policy {
        RolloutPolicy::Heuristic => match categories[0] {
            0 => play_most_expensive(state, knowledge, &playable)
                .map(|card| {
                    LegalAction::Command(TurnCommand::PlayCard {
                        card,
                        option: Some(0),
                        shift_target: None,
                        enter_exerted: false,
                    })
                })
                .or_else(end),
            1 => quest_highest_lore(state, knowledge, &ready)
                .map(|object| LegalAction::Command(TurnCommand::Quest { object }))
                .or_else(end),
            _ => ink_most_expensive(state, knowledge, &inkable)
                .map(|card| LegalAction::Command(TurnCommand::Ink { card }))
                .or_else(end),
        },
        RolloutPolicy::Uniform => match rng.next_usize(categories.len()).unwrap_or(0) {
            0 => playable
                .get(rng.next_usize(playable.len()).unwrap_or(0))
                .copied()
                .map(|card| {
                    LegalAction::Command(TurnCommand::PlayCard {
                        card,
                        option: Some(0),
                        shift_target: None,
                        enter_exerted: false,
                    })
                })
                .or_else(end),
            1 => ready
                .get(rng.next_usize(ready.len()).unwrap_or(0))
                .copied()
                .map(|object| LegalAction::Command(TurnCommand::Quest { object }))
                .or_else(end),
            _ => inkable
                .get(rng.next_usize(inkable.len()).unwrap_or(0))
                .copied()
                .map(|card| LegalAction::Command(TurnCommand::Ink { card }))
                .or_else(end),
        },
    }
}

/// The most expensive playable card (ties: first in hand order).
fn play_most_expensive(
    state: &lorcana_core::state::GameState,
    knowledge: &Knowledge,
    playable: &[CardInstanceId],
) -> Option<CardInstanceId> {
    playable.iter().copied().max_by_key(|card| {
        state
            .instances
            .get(card)
            .map(|instance| instance.definition_id.clone())
            .and_then(|definition| knowledge.costs.get(&definition).copied())
            .unwrap_or(0)
    })
}

/// The highest-lore ready object (ties: first in object order).
fn quest_highest_lore(
    state: &lorcana_core::state::GameState,
    knowledge: &Knowledge,
    ready: &[ObjectInstanceId],
) -> Option<ObjectInstanceId> {
    ready.iter().copied().max_by_key(|object| {
        state
            .objects
            .get(object)
            .and_then(lorcana_core::state::Object::top_instance)
            .and_then(|card| state.instances.get(&card))
            .and_then(|instance| knowledge.lore.get(&instance.definition_id).copied())
            .unwrap_or(0)
    })
}

/// The most expensive inkable card (ties: first in hand order).
fn ink_most_expensive(
    state: &lorcana_core::state::GameState,
    knowledge: &Knowledge,
    inkable: &[CardInstanceId],
) -> Option<CardInstanceId> {
    inkable.iter().copied().max_by_key(|card| {
        state
            .instances
            .get(card)
            .map(|instance| instance.definition_id.clone())
            .and_then(|definition| knowledge.costs.get(&definition).copied())
            .unwrap_or(0)
    })
}

/// The terminal reward from the root seat's perspective (design D5):
/// ±1.
fn terminal_reward(root_won: bool) -> f64 {
    if root_won {
        1.0
    } else {
        -1.0
    }
}

/// The non-terminal reward at the rollout horizon: the signed lore gap
/// scaled by the winning total (20 lore), from the root seat's
/// perspective. Documented proxy, not a terminal result.
fn lore_proxy(scratch: &TurnMachine, seat: PlayerId) -> f64 {
    let own = f64::from(scratch.state().resources.lore.get(&seat).copied().unwrap_or(0));
    let opponents: f64 = scratch
        .state()
        .resources
        .lore
        .iter()
        .filter(|(player, _)| **player != seat)
        .map(|(_, lore)| f64::from(*lore))
        .sum();
    ((own - opponents) / 20.0).clamp(-1.0, 1.0)
}
