//! Legal-action enumeration by probe: every candidate is tried on a cloned
//! machine, so the enumerated set and the engine's acceptance agree by
//! construction.
//!
//! Candidates follow the command grammar (CR 4.1.3 turn actions, mulligan
//! subsets per CR 2.2.2.1) and the pending choice's request shape. Rejected
//! probes are discarded; accepted probes are the enumeration.

use lorcana_core::expression::ability::AbilityId;
use lorcana_core::expression::cost::PlayOptionKind;
use lorcana_core::expression::values::{Quantity, Zone};
use lorcana_core::resolution::{ChoiceRequest, OptionalAnswer};
use lorcana_core::state::id::{CardInstanceId, ObjectInstanceId, PlayerId};
use lorcana_core::state::Object;
use lorcana_core::turn::TurnCommand;
use lorcana_core::turn::TurnMachine;

use crate::action::{Answer, LegalAction};
use crate::{ORDERING_ENUMERATION_LIMIT, SUBSET_ENUMERATION_CAP};

/// Every action the machine would accept right now, in deterministic
/// order.
#[must_use]
pub fn enumerate(machine: &TurnMachine) -> Vec<LegalAction> {
    if machine.state().result.is_some() {
        return Vec::new();
    }
    if let Some(player) = machine.awaiting_mulligan() {
        let hand = hand_cards(machine, player);
        return subsets(&hand, 0, hand.len())
            .into_iter()
            .map(|cards| LegalAction::Mulligan { player, cards })
            .collect();
    }
    if let Some(pending) = machine.pending_choice() {
        return choice_answers(machine, &pending.request);
    }
    command_candidates(machine)
}

/// Applies one enumerated action for real.
///
/// # Errors
///
/// Returns the machine's error when the action is rejected or processing
/// fails.
pub fn apply(
    machine: &mut TurnMachine,
    action: &LegalAction,
) -> Result<lorcana_core::turn::TurnOutcome, lorcana_core::turn::TurnError> {
    match action {
        LegalAction::Mulligan { player, cards } => {
            machine.submit(TurnCommand::Mulligan { player: *player, cards: cards.clone() })
        }
        LegalAction::Command(command) => machine.submit(command.clone()),
        LegalAction::Choice(answer) => match answer {
            Answer::Optional(answer) => machine.submit_optional(*answer),
            Answer::Mode(index) => machine.submit_mode(*index),
            Answer::Modes(indices) => machine.submit_modes(indices),
            Answer::Cards(cards) => machine.submit_cards(cards),
            Answer::Players(players) => machine.submit_players(players),
            Answer::Name(name) => machine.submit_name(name),
            Answer::CostBranch(index) => machine.submit_cost_branch(*index),
            Answer::BagAbility(effect) => machine.submit_bag_ability(*effect),
            Answer::Ordering(cards) => machine.submit_ordering(cards),
            Answer::Replacement(replacement) => machine.submit_replacement(*replacement),
        },
    }
}

/// Whether the machine would accept `action` right now, tried on a clone.
fn accepted(machine: &TurnMachine, action: &LegalAction) -> bool {
    let mut probe = machine.clone();
    apply(&mut probe, action).is_ok()
}

/// The Main-Phase command candidates for the active player, probe-filtered.
fn command_candidates(machine: &TurnMachine) -> Vec<LegalAction> {
    let state = machine.state();
    let active = state.players.active();
    let mut candidates = vec![LegalAction::Command(TurnCommand::EndTurn { player: active })];

    for card in hand_cards(machine, active) {
        candidates.push(LegalAction::Command(TurnCommand::Ink { card }));
        candidates.extend(play_candidates(machine, active, card));
    }

    let controlled: Vec<&Object> = state
        .objects
        .values()
        .filter(|object| object.controller == active && object.is_in_play())
        .collect();
    let opposing: Vec<ObjectInstanceId> = state
        .objects
        .values()
        .filter(|object| object.controller != active && object.is_in_play())
        .map(|object| object.id)
        .collect();
    for object in &controlled {
        candidates.push(LegalAction::Command(TurnCommand::Quest { object: object.id }));
        for defender in &opposing {
            candidates.push(LegalAction::Command(TurnCommand::Challenge {
                challenger: object.id,
                defender: *defender,
            }));
        }
        for ability in ability_ids(machine, object.id, active) {
            candidates.push(LegalAction::Command(TurnCommand::ActivateAbility {
                object: object.id,
                ability,
            }));
        }
    }

    candidates.into_iter().filter(|candidate| accepted(machine, candidate)).collect()
}

/// The play candidates for one hand card: the normal play plus each
/// configured option, with its parameter variants (Shift targets, the
/// Bodyguard's exerted entry).
fn play_candidates(
    machine: &TurnMachine,
    active: PlayerId,
    card: CardInstanceId,
) -> Vec<LegalAction> {
    let state = machine.state();
    let Some(instance) = state.instances.get(&card) else { return Vec::new() };
    let Some(definition) = state.definition(&instance.definition_id) else { return Vec::new() };

    let mut candidates = Vec::new();
    for option in 0..=definition.play_options.len() {
        let shift_kind = option > 0
            && matches!(definition.play_options[option - 1].kind, PlayOptionKind::Shift { .. });
        if shift_kind {
            let Ok(targets) = lorcana_core::state::planner::shift_targets(state, active, card)
            else {
                continue;
            };
            for target in targets {
                candidates.push(play_card(card, option, Some(target), false));
            }
        } else {
            for enter_exerted in [false, true] {
                candidates.push(play_card(card, option, None, enter_exerted));
            }
        }
    }
    candidates
}

fn play_card(
    card: CardInstanceId,
    option: usize,
    shift_target: Option<ObjectInstanceId>,
    enter_exerted: bool,
) -> LegalAction {
    LegalAction::Command(TurnCommand::PlayCard {
        card,
        option: Some(option),
        shift_target,
        enter_exerted,
    })
}

/// The ability IDs instanced on one object for one controller.
fn ability_ids(
    machine: &TurnMachine,
    object: ObjectInstanceId,
    controller: PlayerId,
) -> Vec<AbilityId> {
    machine
        .state()
        .ability_instances
        .values()
        .filter(|instance| instance.source == object && instance.controller == controller)
        .map(|instance| instance.ability_id.clone())
        .collect()
}

/// The answers the pending choice accepts, probe-filtered.
fn choice_answers(machine: &TurnMachine, request: &ChoiceRequest) -> Vec<LegalAction> {
    let candidates: Vec<Answer> = match request {
        ChoiceRequest::Optional => {
            vec![
                Answer::Optional(OptionalAnswer::Accepted),
                Answer::Optional(OptionalAnswer::Declined),
            ]
        }
        ChoiceRequest::Mode { mode_count } => (0..*mode_count).map(Answer::Mode).collect(),
        ChoiceRequest::Modes { mode_count, quantity } => {
            subset_candidates(&(0..*mode_count).collect::<Vec<_>>(), quantity, Answer::Modes)
        }
        ChoiceRequest::Cards { candidates: offered, quantity } => {
            subset_candidates(offered, quantity, Answer::Cards)
        }
        ChoiceRequest::Players { candidates: offered, quantity } => {
            subset_candidates(offered, quantity, Answer::Players)
        }
        ChoiceRequest::Name => machine
            .state()
            .definitions
            .values()
            .map(|definition| Answer::Name(definition.name.name.clone()))
            .collect(),
        ChoiceRequest::CostBranch { branch_count } => {
            (0..*branch_count).map(Answer::CostBranch).collect()
        }
        ChoiceRequest::BagAbility { entries } => {
            entries.iter().map(|entry| Answer::BagAbility(*entry)).collect()
        }
        ChoiceRequest::Ordering { cards } => {
            orderings(cards).into_iter().map(Answer::Ordering).collect()
        }
        ChoiceRequest::Mulligan { hand } => {
            subsets(hand, 0, hand.len()).into_iter().map(Answer::Cards).collect()
        }
        ChoiceRequest::Replacement { options } => {
            options.iter().map(|option| Answer::Replacement(*option)).collect()
        }
    };
    candidates
        .into_iter()
        .map(LegalAction::Choice)
        .filter(|candidate| accepted(machine, candidate))
        .collect()
}

/// The quantity's inclusive size range, clamped to the candidate count.
fn quantity_range(quantity: &Quantity, offered: usize) -> (usize, usize) {
    let (min, max) = match quantity {
        Quantity::Exactly(n) => (usize::try_from(*n), usize::try_from(*n)),
        Quantity::UpTo(n) => (Ok(0), usize::try_from(*n)),
        Quantity::AtLeast(n) => (usize::try_from(*n), Ok(offered)),
        Quantity::Between { min, max } => (usize::try_from(*min), usize::try_from(*max)),
        // Any number of candidates, zero allowed; all matching candidates
        // are one answer covering the whole set.
        Quantity::AnyNumber | Quantity::AllMatching => (Ok(0), Ok(offered)),
    };
    let min = min.unwrap_or(offered).min(offered);
    let max = max.unwrap_or(offered).min(offered);
    (min, max)
}

/// Subset answers for one quantity: the powerset filtered to the quantity's
/// size range while it fits under the enumeration cap, else a deterministic
/// restricted sample (empty, singletons, one window per size, the full set).
fn subset_candidates<T, F>(offered: &[T], quantity: &Quantity, wrap: F) -> Vec<Answer>
where
    T: Clone,
    F: Fn(Vec<T>) -> Answer,
{
    let (min, max) = quantity_range(quantity, offered.len());
    let mut answers = Vec::new();
    for subset in subsets(offered, min, max) {
        answers.push(wrap(subset));
        if answers.len() >= SUBSET_ENUMERATION_CAP {
            break;
        }
    }
    answers
}

/// Subsets of `offered` with sizes in `min..=max`, deterministic order.
/// Falls back to a restricted sample when the full powerset would exceed
/// [`SUBSET_ENUMERATION_CAP`].
fn subsets<T: Clone>(offered: &[T], min: usize, max: usize) -> Vec<Vec<T>> {
    let total = 1usize << offered.len();
    if total <= SUBSET_ENUMERATION_CAP {
        let mut result = Vec::new();
        for mask in 0..total {
            let size = mask.count_ones() as usize;
            if size < min || size > max {
                continue;
            }
            result.push(
                offered
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| mask & (1 << index) != 0)
                    .map(|(_, value)| value.clone())
                    .collect(),
            );
        }
        return result;
    }
    let mut result = Vec::new();
    if min == 0 {
        result.push(Vec::new());
    }
    if max >= 1 {
        for value in offered {
            result.push(vec![value.clone()]);
        }
    }
    for size in min.max(2)..=max.min(offered.len().saturating_sub(1)) {
        result.push(offered[..size].to_vec());
    }
    if offered.len() >= min && offered.len() <= max {
        result.push(offered.to_vec());
    }
    result
}

/// Orderings of `cards`, listed bottom-to-top. Five cards or fewer
/// enumerate every permutation; more fall back to the identity order, its
/// reverse, and the rotations.
fn orderings(cards: &[CardInstanceId]) -> Vec<Vec<CardInstanceId>> {
    if cards.len() <= ORDERING_ENUMERATION_LIMIT {
        let mut permutations = Vec::new();
        heap_permutations(&mut cards.to_vec(), cards.len(), &mut permutations);
        return permutations;
    }
    let mut sampled = vec![cards.to_vec()];
    let reversed: Vec<CardInstanceId> = cards.iter().rev().copied().collect();
    sampled.push(reversed);
    for rotation in 1..cards.len() {
        let mut rotated = cards.to_vec();
        rotated.rotate_left(rotation);
        sampled.push(rotated);
    }
    sampled
}

/// Heap's algorithm over an owned working vector, filling `out` with every
/// permutation.
fn heap_permutations<T: Clone>(values: &mut [T], size: usize, out: &mut Vec<Vec<T>>) {
    if size <= 1 {
        out.push(values.to_vec());
        return;
    }
    for index in 0..size - 1 {
        heap_permutations(values, size - 1, out);
        let swap_with = if size % 2 == 0 { index } else { 0 };
        values.swap(swap_with, size - 1);
    }
    heap_permutations(values, size - 1, out);
}

/// The hand cards of one player.
fn hand_cards(machine: &TurnMachine, player: PlayerId) -> Vec<CardInstanceId> {
    machine
        .state()
        .zones
        .cards_in_zone(Zone::Hand, player)
        .map(<[CardInstanceId]>::to_vec)
        .unwrap_or_default()
}
