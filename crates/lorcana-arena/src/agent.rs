//! The agent boundary and the reference agents.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use lorcana_core::resolution::OptionalAnswer;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind};
use lorcana_core::state::events::GameView;
use lorcana_core::state::id::{CardInstanceId, ObjectInstanceId};
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::turn::TurnCommand;

use crate::action::{Answer, LegalAction};

/// The public card knowledge an agent may consult: every definition's
/// observable data. Private zones stay behind the redacted view.
#[derive(Clone, Debug, Default, Serialize, Deserialize, Eq, PartialEq)]
pub struct Knowledge {
    /// Printed ink cost per definition.
    pub costs: BTreeMap<CardDefinitionId, u8>,
    /// Whether the definition can go into an inkwell.
    pub inkable: BTreeMap<CardDefinitionId, bool>,
    /// Whether the definition is a character.
    pub characters: BTreeSet<CardDefinitionId>,
    /// The printed lore per definition.
    pub lore: BTreeMap<CardDefinitionId, i32>,
}

impl Knowledge {
    /// Builds the knowledge surface from the game's definitions.
    #[must_use]
    pub fn from_definitions<'a>(definitions: impl IntoIterator<Item = &'a CardDefinition>) -> Self {
        let mut knowledge = Self::default();
        for definition in definitions {
            knowledge.costs.insert(definition.id.clone(), definition.cost);
            knowledge.inkable.insert(definition.id.clone(), definition.inkable);
            if let CardKind::Character { lore, .. } = &definition.kind {
                knowledge.characters.insert(definition.id.clone());
                knowledge.lore.insert(definition.id.clone(), *lore);
            }
        }
        knowledge
    }

    /// The printed cost of the instance's definition, from the view.
    #[must_use]
    pub fn cost_of(&self, view: &GameView, card: CardInstanceId) -> i64 {
        view.instances
            .get(&card)
            .and_then(|instance| instance.definition_id.as_ref())
            .and_then(|definition| self.costs.get(definition))
            .map_or(0, |cost| i64::from(*cost))
    }

    /// Whether the instance's definition is a character.
    fn is_character(&self, view: &GameView, card: CardInstanceId) -> bool {
        view.instances
            .get(&card)
            .and_then(|instance| instance.definition_id.as_ref())
            .is_some_and(|definition| self.characters.contains(definition))
    }

    /// Whether the instance's definition can go into an inkwell.
    fn is_inkable(&self, view: &GameView, card: CardInstanceId) -> bool {
        view.instances
            .get(&card)
            .and_then(|instance| instance.definition_id.as_ref())
            .and_then(|definition| self.inkable.get(definition))
            .copied()
            .unwrap_or(false)
    }

    /// The printed lore of the object's top card.
    pub(crate) fn lore_of(&self, view: &GameView, object: ObjectInstanceId) -> i64 {
        view.objects
            .get(&object)
            .and_then(|object_view| object_view.top_instance)
            .and_then(|card| view.instances.get(&card))
            .and_then(|instance| instance.definition_id.as_ref())
            .and_then(|definition| self.lore.get(definition))
            .map_or(0, |lore| i64::from(*lore))
    }

    /// The printed cost of the object's top card, 0 when hidden.
    pub(crate) fn cost_of_object(&self, view: &GameView, object: ObjectInstanceId) -> i64 {
        view.objects
            .get(&object)
            .and_then(|object_view| object_view.top_instance)
            .map_or(0, |card| self.cost_of(view, card))
    }
}

/// The pending-choice rule shared by the reference heuristic and the
/// search agents: decline optionals, otherwise answer with the first
/// enumerated choice.
pub(crate) fn decline_or_first_choice(legal: &[LegalAction]) -> usize {
    legal
        .iter()
        .position(|action| {
            matches!(action, LegalAction::Choice(Answer::Optional(OptionalAnswer::Declined)))
        })
        .or_else(|| legal.iter().position(|action| matches!(action, LegalAction::Choice(_))))
        .unwrap_or(0)
}

/// One seat's decision-maker.
///
/// The agent receives the redacted view for its seat, its own decklist and
/// the public card knowledge, and the enumerated legal actions, and returns
/// the index of its choice. It never sees the underlying game state.
pub trait Agent: Send {
    /// The agent's stable name, recorded in telemetry.
    fn name(&self) -> &str;

    /// Chooses one of `legal` by index. The runner rejects an
    /// out-of-range index loudly.
    fn decide(
        &mut self,
        view: &GameView,
        own_deck: &[CardDefinitionId],
        knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize;
}

/// The seeded uniform-random reference agent: the sanity floor every
/// trained agent must beat.
#[derive(Debug)]
pub struct RandomAgent {
    name: String,
    rng: DeterministicRng,
}

impl RandomAgent {
    /// Creates a random agent from a per-seat seed derived from the game
    /// seed, so episodes replay identically regardless of thread schedule.
    #[must_use]
    pub fn new(seed: u64, seat: usize) -> Self {
        Self { name: "random".to_owned(), rng: DeterministicRng::new(seed ^ (seat as u64)) }
    }
}

impl Agent for RandomAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(
        &mut self,
        _view: &GameView,
        _own_deck: &[CardDefinitionId],
        _knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize {
        self.rng.next_usize(legal.len()).unwrap_or(0)
    }
}

/// The scripted heuristic reference agent: the strength floor the
/// benchmark gates on.
///
/// Priority order (deterministic; ties break on the earliest enumerated
/// action):
///
/// 1. Mulligan: keep a hand with at least three inkable cards, else
///    mulligan the whole hand.
/// 2. Decline every optional clause; answer other choices with the first
///    enumerated entry.
/// 3. Play the most expensive legal character.
/// 4. Quest with the highest-lore legal character.
/// 5. Ink the most expensive legal inkable card.
/// 6. End the turn (the last enumerated action).
#[derive(Debug)]
pub struct HeuristicAgent {
    name: String,
}

impl HeuristicAgent {
    /// Creates the heuristic agent.
    #[must_use]
    pub fn new() -> Self {
        Self { name: "heuristic".to_owned() }
    }

    /// The keep-or-mulligan rule shared by the reference heuristic and
    /// the strategy family: keep when the hand holds at least three
    /// inkable cards, else mulligan toward the largest hand.
    pub(crate) fn mulligan_choice(
        view: &GameView,
        knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize {
        // The enumerated subsets include the full hand; its inkable count
        // decides keep versus mulligan.
        let hand: Vec<CardInstanceId> = legal
            .iter()
            .filter_map(|action| match action {
                LegalAction::Mulligan { cards, .. } => Some(cards.len()),
                _ => None,
            })
            .max()
            .map(|longest| {
                legal
                    .iter()
                    .find_map(|action| match action {
                        LegalAction::Mulligan { cards, .. } if cards.len() == longest => {
                            Some(cards.clone())
                        }
                        _ => None,
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let inkable = hand.iter().filter(|card| knowledge.is_inkable(view, **card)).count();
        let keep = legal.iter().position(
            |action| matches!(action, LegalAction::Mulligan { cards, .. } if cards.is_empty()),
        );
        if inkable >= 3 {
            return keep.unwrap_or(0);
        }
        let largest = legal
            .iter()
            .enumerate()
            .filter(|(_, action)| matches!(action, LegalAction::Mulligan { cards, .. } if !cards.is_empty()))
            .max_by_key(|(_, action)| match action {
                LegalAction::Mulligan { cards, .. } => cards.len(),
                _ => 0,
            })
            .map(|(index, _)| index);
        largest.or(keep).unwrap_or(0)
    }

    /// The earliest index of the highest-scoring action matching `wants`.
    fn best_of<F, W>(legal: &[LegalAction], score: F, wants: W) -> Option<usize>
    where
        F: Fn(&LegalAction) -> i64,
        W: Fn(&LegalAction) -> bool,
    {
        let mut best: Option<(usize, i64)> = None;
        for (index, action) in legal.iter().enumerate() {
            if !wants(action) {
                continue;
            }
            let value = score(action);
            match best {
                Some((_, top)) if value <= top => {}
                _ => best = Some((index, value)),
            }
        }
        best.map(|(index, _)| index)
    }
}

impl Default for HeuristicAgent {
    fn default() -> Self {
        Self::new()
    }
}

impl Agent for HeuristicAgent {
    fn name(&self) -> &str {
        &self.name
    }

    fn decide(
        &mut self,
        view: &GameView,
        _own_deck: &[CardDefinitionId],
        knowledge: &Knowledge,
        legal: &[LegalAction],
    ) -> usize {
        if matches!(legal.first(), Some(LegalAction::Mulligan { .. })) {
            return Self::mulligan_choice(view, knowledge, legal);
        }

        // Choices: decline optionals; otherwise the first enumerated entry.
        if legal.iter().any(|action| matches!(action, LegalAction::Choice(_))) {
            return legal
                .iter()
                .position(|action| {
                    matches!(
                        action,
                        LegalAction::Choice(Answer::Optional(OptionalAnswer::Declined))
                    )
                })
                .or_else(|| {
                    legal.iter().position(|action| matches!(action, LegalAction::Choice(_)))
                })
                .unwrap_or(0);
        }

        // Play the most expensive legal character.
        if let Some(index) = HeuristicAgent::best_of(
            legal,
            |action| match action {
                LegalAction::Command(TurnCommand::PlayCard { card, .. }) => {
                    knowledge.cost_of(view, *card)
                }
                _ => 0,
            },
            |action| matches!(action, LegalAction::Command(TurnCommand::PlayCard { card, .. }) if knowledge.is_character(view, *card)),
        ) {
            return index;
        }

        // Quest with the highest-lore legal character.
        if let Some(index) = HeuristicAgent::best_of(
            legal,
            |action| match action {
                LegalAction::Command(TurnCommand::Quest { object }) => {
                    knowledge.lore_of(view, *object)
                }
                _ => 0,
            },
            |action| matches!(action, LegalAction::Command(TurnCommand::Quest { .. })),
        ) {
            return index;
        }

        // Ink the most expensive legal inkable card.
        if let Some(index) = HeuristicAgent::best_of(
            legal,
            |action| match action {
                LegalAction::Command(TurnCommand::Ink { card })
                    if knowledge.is_inkable(view, *card) =>
                {
                    knowledge.cost_of(view, *card)
                }
                _ => 0,
            },
            |action| matches!(action, LegalAction::Command(TurnCommand::Ink { card }) if knowledge.is_inkable(view, *card)),
        ) {
            return index;
        }

        // End the turn (the last enumerated action).
        legal.len() - 1
    }
}
