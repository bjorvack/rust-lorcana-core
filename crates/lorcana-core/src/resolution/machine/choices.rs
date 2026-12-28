//! Player-decision handling: pending choices and payments, the `submit_*`
//! entry points, choice application, and the selection helpers they share.

use super::Resolver;
use super::{ChoiceFlow, ClauseFlow};
use crate::expression::cost::CostExpr;
use crate::expression::effects::PerPlayerScope;
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{
    BindingId, CardSelection, Chooser, PlayerRanking, PlayerRef, Quantity, SelectionExpr,
    ShuffleScope, Zone,
};
use crate::resolution::error::ResolutionError;
use crate::resolution::step::{
    ChoiceAnswer, ChoiceRequest, EffectCursor, EffectFrame, OptionalAnswer, PendingChoice,
    PendingDecision, PendingPayment, ResolutionStep, SelectionAction,
};
use crate::state::queue::EffectContext;
use crate::state::EvalScope;
use crate::state::{Binding, CardInstanceId, GameState, PlayerId};
use std::collections::{BTreeMap, BTreeSet};

impl Resolver {
    /// The choice currently waiting for an answer, if any.
    #[must_use]
    pub fn pending_choice(&self) -> Option<PendingChoice> {
        match self.pending.front() {
            Some(ResolutionStep::Choice { request, answer: None, chooser, .. }) => {
                Some(PendingChoice { request: request.clone(), chooser: *chooser })
            }
            _ => None,
        }
    }

    /// The decision context for the choice currently waiting for an answer,
    /// if any: the pending choice plus the source object the deciding
    /// effect came from, read from the parked step's continuation context.
    #[must_use]
    pub fn pending_decision(&self) -> Option<PendingDecision> {
        match self.pending.front() {
            Some(ResolutionStep::Choice {
                request, answer: None, chooser, continuation, ..
            }) => Some(PendingDecision {
                request: request.clone(),
                chooser: *chooser,
                source: continuation.context.source,
            }),
            _ => None,
        }
    }

    /// Submits the answer to an optional-clause choice.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no optional choice is pending or the
    /// answer does not match it. The state is not touched.
    pub fn submit_optional(&mut self, answer: OptionalAnswer) -> Result<(), ResolutionError> {
        self.submit(&ChoiceRequest::Optional, ChoiceAnswer::Optional(answer))
    }

    /// Submits the index of a selected mode.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no mode choice is pending, the index
    /// is out of range, or the answer does not match the pending choice.
    pub fn submit_mode(&mut self, index: usize) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Mode { mode_count } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if index >= mode_count {
            return Err(ResolutionError::IllegalChoice { reason: "mode index out of range" });
        }
        self.submit(&ChoiceRequest::Mode { mode_count }, ChoiceAnswer::Mode(index))
    }

    /// Submits the indices of the selected modes, in selection order.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no modes choice is pending, an index
    /// is out of range, the count violates the quantity, or the answer does
    /// not match the pending choice.
    pub fn submit_modes(&mut self, indices: &[usize]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Modes { mode_count, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if indices.iter().any(|&index| index >= mode_count) {
            return Err(ResolutionError::IllegalChoice { reason: "mode index out of range" });
        }
        let unique = indices.iter().collect::<BTreeSet<_>>();
        if unique.len() != indices.len() {
            return Err(ResolutionError::IllegalChoice { reason: "duplicate mode index" });
        }
        if !quantity_allows(quantity, indices.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "mode count violates quantity" });
        }
        self.submit(
            &ChoiceRequest::Modes { mode_count, quantity },
            ChoiceAnswer::Modes(indices.to_vec()),
        )
    }

    /// The payment currently waiting for a cost-branch submission, if any.
    #[must_use]
    pub fn pending_payment(&self) -> Option<PendingPayment> {
        match self.pending.front() {
            Some(ResolutionStep::Payment { cost, continuation, branch: None, .. }) => {
                Some(PendingPayment { cost: cost.clone(), payer: continuation.context.controller })
            }
            _ => None,
        }
    }

    /// Submits the [`CostExpr::OneOf`] branch to pay.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no payment is pending, the cost has
    /// no branches, or the index is out of range.
    pub fn submit_cost_branch(&mut self, index: usize) -> Result<(), ResolutionError> {
        let Some(ResolutionStep::Payment { cost, branch: slot, .. }) = self.pending.front_mut()
        else {
            return Err(ResolutionError::NoPendingChoice);
        };
        let CostExpr::OneOf(branches) = &**cost else {
            return Err(ResolutionError::ChoiceMismatch {
                pending: Box::new(ChoiceRequest::CostBranch { branch_count: 0 }),
            });
        };
        if index >= branches.len() {
            return Err(ResolutionError::IllegalChoice { reason: "branch index out of range" });
        }
        if slot.is_some() {
            return Err(ResolutionError::IllegalChoice {
                reason: "the pending payment already has a branch",
            });
        }
        *slot = Some(index);
        Ok(())
    }

    /// Submits the cards chosen for a pending card selection.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no card selection is pending, a card
    /// is outside the offered candidates, the count violates the quantity,
    /// or duplicates are submitted for a distinct selection.
    pub fn submit_cards(&mut self, cards: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Cards { candidates, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if cards.iter().any(|card| !candidates.contains(card)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted card is not among the offered candidates",
            });
        }
        let unique = cards.iter().collect::<BTreeSet<_>>();
        if unique.len() != cards.len() {
            return Err(ResolutionError::IllegalChoice { reason: "duplicate card submission" });
        }
        if !quantity_allows(quantity, cards.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "count violates the quantity" });
        }
        self.submit(
            &ChoiceRequest::Cards { candidates, quantity },
            ChoiceAnswer::Cards(cards.to_vec()),
        )
    }

    /// Submits the players chosen for a pending player selection.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no player selection is pending, a
    /// player is outside the offered candidates, or the count violates the
    /// quantity.
    pub fn submit_players(&mut self, players: &[PlayerId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Players { candidates, quantity } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if players.iter().any(|player| !candidates.contains(player)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted player is not among the offered candidates",
            });
        }
        if !quantity_allows(quantity, players.len()) {
            return Err(ResolutionError::IllegalChoice { reason: "count violates the quantity" });
        }
        self.submit(
            &ChoiceRequest::Players { candidates, quantity },
            ChoiceAnswer::Players(players.to_vec()),
        )
    }

    /// Submits the named card name.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no naming choice is pending or the
    /// name is not part of any loaded definition's namespace.
    pub fn submit_name(&mut self, name: &str, state: &GameState) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        if !matches!(pending.request, ChoiceRequest::Name) {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        }
        if !state.known_card_name(name) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the named card is not in the loaded card namespace",
            });
        }
        self.submit(&ChoiceRequest::Name, ChoiceAnswer::Name(name.to_owned()))
    }

    /// Submits the ordering of the offered cards, from the bottom of the
    /// group to the top.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no ordering choice is pending or the
    /// submission is not a permutation of the offered cards.
    pub fn submit_ordering(&mut self, order: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Ordering { cards } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        let mut sorted_submitted = order.to_vec();
        sorted_submitted.sort();
        let mut sorted_offered = cards.clone();
        sorted_offered.sort();
        if sorted_submitted != sorted_offered {
            return Err(ResolutionError::IllegalChoice {
                reason: "the submitted order is not a permutation of the offered cards",
            });
        }
        self.submit(&ChoiceRequest::Ordering { cards }, ChoiceAnswer::Ordering(order.to_vec()))
    }

    /// Submits which cards to mulligan.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no mulligan choice is pending or a
    /// submitted card is not in the offered hand.
    pub fn submit_mulligan(&mut self, cards: &[CardInstanceId]) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Mulligan { hand } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if cards.iter().any(|card| !hand.contains(card)) {
            return Err(ResolutionError::IllegalChoice {
                reason: "a submitted card is not in the offered hand",
            });
        }
        self.submit(&ChoiceRequest::Mulligan { hand }, ChoiceAnswer::Mulligan(cards.to_vec()))
    }

    /// Submits which applicable replacement rewrites the proposed node.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no replacement choice is pending or
    /// the chosen replacement was not offered.
    pub fn submit_replacement(
        &mut self,
        replacement_id: crate::state::EffectInstanceId,
    ) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::Replacement { options } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if !options.contains(&replacement_id) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the chosen replacement was not among the offered options",
            });
        }
        self.submit(
            &ChoiceRequest::Replacement { options },
            ChoiceAnswer::Replacement(replacement_id),
        )
    }

    /// Submits which pending bag ability to resolve.
    ///
    /// # Errors
    ///
    /// Returns [`ResolutionError`] when no bag-ability choice is pending or
    /// the entry is not among the offered ones.
    pub fn submit_bag_ability(
        &mut self,
        effect_id: crate::state::EffectInstanceId,
    ) -> Result<(), ResolutionError> {
        let pending = self.pending_choice().ok_or(ResolutionError::NoPendingChoice)?;
        let ChoiceRequest::BagAbility { entries } = pending.request else {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(pending.request) });
        };
        if !entries.contains(&effect_id) {
            return Err(ResolutionError::IllegalChoice {
                reason: "the selected ability is not among the offered bag entries",
            });
        }
        self.submit(&ChoiceRequest::BagAbility { entries }, ChoiceAnswer::BagAbility(effect_id))
    }

    fn submit(
        &mut self,
        expected: &ChoiceRequest,
        answer: ChoiceAnswer,
    ) -> Result<(), ResolutionError> {
        let Some(ResolutionStep::Choice { request, answer: slot, .. }) = self.pending.front_mut()
        else {
            return Err(ResolutionError::NoPendingChoice);
        };
        if *request != *expected {
            return Err(ResolutionError::ChoiceMismatch { pending: Box::new(request.clone()) });
        }
        if slot.is_some() {
            return Err(ResolutionError::IllegalChoice {
                reason: "the pending choice already has an answer",
            });
        }
        *slot = Some(answer);
        Ok(())
    }

    /// Applies a submitted choice to its continuation.
    #[allow(clippy::too_many_lines)]
    pub(super) fn apply_choice(
        &mut self,
        answer: ChoiceAnswer,
        continuation: &mut EffectCursor,
        bind_outcome: Option<BindingId>,
        action: Option<&SelectionAction>,
        chooser: PlayerId,
        state: &mut GameState,
    ) -> Result<ChoiceFlow, ResolutionError> {
        match answer {
            ChoiceAnswer::Optional(OptionalAnswer::Declined) => Ok(ChoiceFlow::Declined),
            ChoiceAnswer::Optional(OptionalAnswer::Accepted) => Ok(ChoiceFlow::Ran),
            ChoiceAnswer::Cards(cards) => {
                if let Some(name) = bind_outcome {
                    let selected: Vec<CardInstanceId> = cards.clone();
                    self.context.bind_cards(name, selected);
                }
                match action {
                    None => Ok(ChoiceFlow::Ran),
                    Some(SelectionAction::Discard) => {
                        let context = continuation.top_context();
                        Self::discard_cards(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Move {
                        destination,
                        placement,
                        destination_owner,
                        reveal,
                        enter_exerted,
                    }) => {
                        // Multi-card deck moves wait for the owner's ordering
                        // choice before the cards land.
                        if *destination == Zone::Deck && cards.len() > 1 {
                            let requeued = ResolutionStep::Choice {
                                request: ChoiceRequest::Ordering { cards },
                                answer: None,
                                continuation: continuation.clone(),
                                bind_outcome: None,
                                action: action.cloned(),
                                chooser,
                            };
                            self.pending.push_front(requeued);
                            return Ok(ChoiceFlow::Requeued);
                        }
                        let context = continuation.top_context();
                        Self::move_cards(
                            &cards,
                            *destination,
                            *placement,
                            *destination_owner,
                            *reveal,
                            *enter_exerted,
                            &context,
                            state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::MoveToLocation { destination, free_move }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        let outcome = Self::move_characters_to_location(
                            &objects,
                            *destination,
                            *free_move,
                            &context,
                            state,
                        )?;
                        self.record_move_outcome(&outcome, &context);
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Damage { amount, source, delivery }) => {
                        let context = continuation.top_context();
                        let mut objects = Vec::new();
                        for card in &cards {
                            if let Some(object) = state.object_for_instance(*card) {
                                if !objects.contains(&object) {
                                    objects.push(object);
                                }
                            }
                        }
                        Self::apply_damage(&objects, *amount, *source, *delivery, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::RemoveDamage { amount }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        Self::remove_damage_up_to(&objects, *amount, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Exert) => {
                        let context = continuation.top_context();
                        Self::exert_selected_objects(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Ready) => {
                        let context = continuation.top_context();
                        Self::ready_selected_objects(&cards, &context, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::Banish) => {
                        let _context = continuation.top_context();
                        Self::banish_selected_objects(&cards, state)?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::ApplyModifier {
                        characteristic,
                        amount,
                        operation,
                        duration,
                        unless,
                    }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        self.apply_modifier_to_objects(
                            objects,
                            *characteristic,
                            amount,
                            *operation,
                            duration,
                            unless.as_ref(),
                            &context,
                            state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::GrantKeyword { keyword, duration }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        Self::grant_keyword_to_objects(
                            objects, keyword, duration, &context, state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::GrantAbility { ability, duration }) => {
                        let context = continuation.top_context();
                        let objects = Self::objects_of_cards(&cards, state);
                        Self::grant_ability_to_objects(
                            objects, ability, duration, &context, state,
                        )?;
                        Ok(ChoiceFlow::Ran)
                    }
                    Some(SelectionAction::GrantPermission { grant, duration }) => {
                        let context = continuation.top_context();
                        for object in Self::objects_of_cards(&cards, state) {
                            if !state.objects.contains_key(&object) {
                                continue;
                            }
                            state.add_permission_modifier(
                                object,
                                *grant,
                                None,
                                duration.clone(),
                                context.generation_event,
                                context.controller,
                            )?;
                        }
                        Ok(ChoiceFlow::Ran)
                    }
                }
            }
            ChoiceAnswer::Ordering(order) => {
                let Some(SelectionAction::Move {
                    destination,
                    placement,
                    destination_owner,
                    reveal,
                    enter_exerted,
                }) = action
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending ordering choice has no move to apply",
                    });
                };
                let context = continuation.top_context();
                Self::move_cards(
                    &order,
                    *destination,
                    *placement,
                    *destination_owner,
                    *reveal,
                    *enter_exerted,
                    &context,
                    state,
                )?;
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Name(name) => {
                // The cost-produced name binds for later name-matching
                // queries; a name choice with no binding is still validated.
                if let Some(binding) = bind_outcome {
                    self.context.bind_name(binding, name);
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Players(players) => {
                if let Some(binding) = bind_outcome {
                    self.context.bind_players(binding, players);
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Mulligan(_) => {
                // The mulligan process applies the answer once the setup
                // stage lands; the choice itself validates legality.
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::BagAbility(effect_id) => {
                // The continuation is empty by construction: running it
                // would count as completed work and flush nested actions
                // ahead of the very resolution the player just chose.
                let player = continuation.context.controller;
                self.pending.push_front(ResolutionStep::BagResolution { player, effect_id });
                Ok(ChoiceFlow::Requeued)
            }
            ChoiceAnswer::Replacement(replacement_id) => {
                // The chosen replacement rewrites this node: its clause
                // executes in place of the proposed one, and it is consumed
                // for this node so duplicates cannot stack.
                self.apply_node_replacement(replacement_id, continuation, state)?;
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::CostBranch(_) => Err(ResolutionError::IllegalChoice {
                reason: "cost branches are submitted through submit_cost_branch",
            }),
            ChoiceAnswer::Mode(index) => {
                let Some(EffectFrame::Sequence { clauses, next, .. }) =
                    continuation.frames.last_mut()
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "no modes to choose from",
                    });
                };
                if *next != usize::MAX {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending choice already has an answer",
                    });
                }
                let mode = clauses
                    .get(index)
                    .cloned()
                    .ok_or(ResolutionError::IllegalChoice { reason: "mode index out of range" })?;
                *clauses = vec![mode];
                *next = 0;
                if let Some(name) = bind_outcome {
                    self.context.bind_value(name, i64::try_from(index).unwrap_or(0));
                }
                Ok(ChoiceFlow::Ran)
            }
            ChoiceAnswer::Modes(indices) => {
                let Some(EffectFrame::Sequence { clauses, next, .. }) =
                    continuation.frames.last_mut()
                else {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "no modes to choose from",
                    });
                };
                if *next != usize::MAX {
                    return Err(ResolutionError::IllegalChoice {
                        reason: "the pending choice already has an answer",
                    });
                }
                // Modes resolve in written order regardless of the order
                // they were picked in.
                let mut ordered = indices.clone();
                ordered.sort_unstable();
                let mut selected = Vec::new();
                for index in ordered {
                    let mode =
                        clauses.get(index).cloned().ok_or(ResolutionError::IllegalChoice {
                            reason: "mode index out of range",
                        })?;
                    selected.push(mode);
                }
                *clauses = selected;
                *next = 0;
                Ok(ChoiceFlow::Ran)
            }
        }
    }

    /// Applies an automatic selection's action without offering a subset
    /// choice. Deck moves still suspend for the required ordering decision.
    fn apply_immediate_selection_action(
        &mut self,
        cards: &[CardInstanceId],
        action: Option<SelectionAction>,
        cursor: &mut EffectCursor,
        chooser: PlayerId,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let Some(action) = action else { return Ok(None) };
        match action {
            SelectionAction::Discard => {
                let context = cursor.top_context();
                Self::discard_cards(cards, &context, state)?;
            }
            SelectionAction::Damage { amount, source, delivery } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(cards, state);
                Self::apply_damage(&objects, amount, source, delivery, &context, state)?;
            }
            SelectionAction::RemoveDamage { amount } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(cards, state);
                Self::remove_damage_up_to(&objects, amount, &context, state)?;
            }
            SelectionAction::Exert => {
                let context = cursor.top_context();
                Self::exert_selected_objects(cards, &context, state)?;
            }
            SelectionAction::Ready => {
                let context = cursor.top_context();
                Self::ready_selected_objects(cards, &context, state)?;
            }
            SelectionAction::Banish => {
                let _context = cursor.top_context();
                Self::banish_selected_objects(cards, state)?;
            }
            action @ SelectionAction::ApplyModifier { .. } => {
                self.run_apply_modifier_selection(cards, action, cursor, state)?;
            }
            SelectionAction::GrantKeyword { keyword, duration } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(cards, state);
                Self::grant_keyword_to_objects(objects, &keyword, &duration, &context, state)?;
            }
            SelectionAction::GrantAbility { ability, duration } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(cards, state);
                Self::grant_ability_to_objects(objects, &ability, &duration, &context, state)?;
            }
            SelectionAction::GrantPermission { grant, duration } => {
                let context = cursor.top_context();
                for object in Self::objects_of_cards(cards, state) {
                    if !state.objects.contains_key(&object) {
                        continue;
                    }
                    state.add_permission_modifier(
                        object,
                        grant,
                        None,
                        duration.clone(),
                        context.generation_event,
                        context.controller,
                    )?;
                }
            }
            SelectionAction::MoveToLocation { destination, free_move } => {
                let context = cursor.top_context();
                let objects = Self::objects_of_cards(cards, state);
                let outcome = Self::move_characters_to_location(
                    &objects,
                    destination,
                    free_move,
                    &context,
                    state,
                )?;
                self.record_move_outcome(&outcome, &context);
            }
            action @ SelectionAction::Move { .. } => {
                if let Some(step) =
                    Self::run_move_selection(cards, &action, cursor, chooser, state)?
                {
                    return Ok(Some(step));
                }
            }
        }
        Ok(None)
    }

    /// Applies the modifier a resolved selection's action carries, keeping
    /// [`apply_immediate_selection_action`](Self::apply_immediate_selection_action)
    /// within the line budget.
    fn run_apply_modifier_selection(
        &mut self,
        cards: &[CardInstanceId],
        action: SelectionAction,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<(), ResolutionError> {
        let SelectionAction::ApplyModifier { characteristic, amount, operation, duration, unless } =
            action
        else {
            return Err(ResolutionError::Unsupported("apply-modifier selection action expected"));
        };
        let context = cursor.top_context();
        let objects = Self::objects_of_cards(cards, state);
        self.apply_modifier_to_objects(
            objects,
            characteristic,
            &amount,
            operation,
            &duration,
            unless.as_ref(),
            &context,
            state,
        )
    }

    /// Applies the zone move a resolved selection's action carries, keeping
    /// [`apply_immediate_selection_action`](Self::apply_immediate_selection_action)
    /// within the line budget. A multi-card deck move returns the ordering
    /// choice that must resolve before the cards land.
    fn run_move_selection(
        cards: &[CardInstanceId],
        action: &SelectionAction,
        cursor: &mut EffectCursor,
        chooser: PlayerId,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let SelectionAction::Move {
            destination,
            placement,
            destination_owner,
            reveal,
            enter_exerted,
        } = action
        else {
            return Err(ResolutionError::Unsupported("move selection action expected"));
        };
        if *destination == Zone::Deck && cards.len() > 1 {
            let continuation = Self::sub_cursor(cursor, Vec::new());
            return Ok(Some(ResolutionStep::Choice {
                request: ChoiceRequest::Ordering { cards: cards.to_vec() },
                answer: None,
                continuation,
                bind_outcome: None,
                action: Some(action.clone()),
                chooser,
            }));
        }
        let context = cursor.top_context();
        Self::move_cards(
            cards,
            *destination,
            *placement,
            *destination_owner,
            *reveal,
            *enter_exerted,
            &context,
            state,
        )?;
        Ok(None)
    }

    /// Enumerates a selection's candidates and yields the choice step that
    /// resolves them, or resolves immediately when no choice is possible.
    ///
    /// A mandatory selection with no legal candidate records an
    /// unavailable-choice failure and binds nothing; an optional one with no
    /// candidates binds an empty group without suspending.
    ///
    /// Returns the choice step to yield when a decision is required; the
    /// caller must then stop the cursor so the parked continuation — which
    /// carries the sequence's remaining clauses — runs after the answer.
    pub(super) fn card_selection_step(
        &mut self,
        selection: &CardSelection,
        bind: Option<BindingId>,
        action: Option<SelectionAction>,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let context = cursor.top_context();
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context)
            .with_iterated(context.iterated_player);
        let chooser = self.resolve_chooser(selection.chooser.clone(), &context, state)?;
        // CR 8.15.1: an opponent can't choose a Ward character when
        // resolving an effect. The Ward character's controller choosing it
        // is not blocked, and effects that do not choose still affect it
        // (CR 8.15.2), so only this choice seam filters.
        let player_chooses = !matches!(selection.quantity, Quantity::AllMatching);
        let mut candidates = Vec::new();
        for card in state.matching_cards(&selection.query, &scope)? {
            let warded_against_chooser = player_chooses
                && match state.object_for_instance(card) {
                    Some(object_id) => {
                        let opponent_owns = state
                            .objects
                            .get(&object_id)
                            .is_some_and(|object| object.controller != chooser);
                        let prevented_against_chooser = opponent_owns
                            && state.prevention_applies(
                                object_id,
                                crate::expression::ability::Permission::Choose,
                            )?;
                        opponent_owns
                            && (state.has_keyword(object_id, KeywordKind::Ward)?
                                || prevented_against_chooser)
                    }
                    None => false,
                };
            if !warded_against_chooser {
                candidates.push(card);
            }
        }
        if candidates.is_empty() {
            if selection.quantity.allows_zero() {
                if let Some(name) = bind {
                    self.context.bind_cards(name, std::iter::empty());
                }
                return Ok(None);
            }
            self.failures.push(crate::resolution::step::RecordedFailure {
                kind: crate::resolution::step::FailureKind::UnavailableMandatoryChoice,
                controller: context.controller,
                reason: "the mandatory selection has no legal candidate",
            });
            if let Some(name) = bind {
                self.context.bind_cards(name, std::iter::empty());
            }
            return Ok(None);
        }
        // Fewer candidates than the quantity's minimum is a shortfall, not
        // a fizzle: the selection resolves with the available candidates
        // (CR 1.2.3, CR 6.1.2 "do as much as you can"), so the minimum is
        // clamped to what exists. Only a zero-candidate mandatory selection
        // has no legal choice at all and resolves with no effect (CR 1.7.7).
        let available = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
        let quantity = if selection.quantity.min_needed() > available {
            selection.quantity.with_clamped_min(available)
        } else {
            selection.quantity
        };
        if matches!(quantity, Quantity::AllMatching) {
            if let Some(name) = bind {
                self.context.bind_cards(name, candidates.iter().copied());
            }
            return self.apply_immediate_selection_action(
                &candidates,
                action,
                cursor,
                chooser,
                state,
            );
        }

        let continuation = Self::sub_cursor(cursor, Vec::new());
        Ok(Some(ResolutionStep::Choice {
            request: ChoiceRequest::Cards { candidates, quantity },
            answer: None,
            continuation,
            bind_outcome: bind,
            action,
            chooser,
        }))
    }

    /// Resolves a player selection. A selection with a ranking
    /// criterion (`SelectionExpr::Player` with `criterion`) has no
    /// scope, so its candidates are the players tied for the maximum
    /// count of cards matching the criterion's counted query.
    pub(super) fn player_selection_step(
        &mut self,
        selection: &SelectionExpr,
        bind: Option<BindingId>,
        action: Option<SelectionAction>,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<Option<ResolutionStep>, ResolutionError> {
        let SelectionExpr::Player { quantity, chooser, criterion } = selection else {
            return Err(ResolutionError::Unsupported(
                "only player selections can be resolved as player selections",
            ));
        };
        let context = cursor.top_context();
        let scope = EvalScope::state_only(context.source, context.source, context.controller)
            .with_resolution(&self.context)
            .with_iterated(context.iterated_player);
        let chooser = self.resolve_chooser(chooser.clone(), &context, state)?;
        let candidates = match criterion {
            Some(criterion) => Self::rank_players(criterion, &scope, state)?,
            // A plain player selection has no candidate set to offer.
            None => {
                return Err(ResolutionError::Unsupported(
                    "a player selection without a ranking criterion has no candidate set",
                ))
            }
        };
        let continuation = Self::sub_cursor(cursor, Vec::new());
        Ok(Some(ResolutionStep::Choice {
            request: ChoiceRequest::Players { candidates, quantity: *quantity },
            answer: None,
            continuation,
            bind_outcome: bind,
            action,
            chooser,
        }))
    }

    /// The players tied for the maximum count of cards matching the
    /// ranking criterion's counted query, in turn order.
    fn rank_players(
        criterion: &PlayerRanking,
        scope: &EvalScope,
        state: &GameState,
    ) -> Result<Vec<PlayerId>, ResolutionError> {
        if criterion.query.owner != PlayerRef::Any {
            return Err(ResolutionError::Unsupported(
                "a player-ranking counted query must be scoped to Any",
            ));
        }
        let cards = state.matching_cards(&criterion.query, scope)?;
        let mut counts: BTreeMap<PlayerId, i64> = BTreeMap::new();
        for card in cards {
            if let Some(instance) = state.instances.get(&card) {
                *counts.entry(instance.owner).or_insert(0) += 1;
            }
        }
        let max = counts.values().copied().max().unwrap_or(0);
        let mut winners = Vec::new();
        for player in state.players.all() {
            if counts.get(player).copied().unwrap_or(0) == max {
                winners.push(*player);
            }
        }
        Ok(winners)
    }

    /// Runs an inline single-target selection: the effect suspends for the
    /// choice and the answered cards receive the action. An empty legal
    /// selection (or an unsatisfiable mandatory one) completes with no
    /// effect, matching the bound-selection behaviour.
    pub(super) fn inline_selection_step(
        &mut self,
        selection: &CardSelection,
        bind: Option<BindingId>,
        action: SelectionAction,
        cursor: &mut EffectCursor,
        state: &mut GameState,
    ) -> Result<ClauseFlow, ResolutionError> {
        match self.card_selection_step(selection, bind, Some(action), cursor, state)? {
            Some(step) => Ok(ClauseFlow::Yield(Box::new(step))),
            None => Ok(ClauseFlow::Continue),
        }
    }

    /// Resolves who must answer a choice. Random selection needs the seeded
    /// RNG wired into resolution, which does not exist yet, so it fails
    /// loudly rather than silently falling back to the controller.
    pub(super) fn resolve_chooser(
        &self,
        chooser: Chooser,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<PlayerId, ResolutionError> {
        match chooser {
            Chooser::Controller => Ok(context.controller),
            Chooser::TriggeringPlayer => {
                context.triggering_player.ok_or(ResolutionError::Unsupported(
                    "a triggering-player choice requires a triggering player",
                ))
            }
            Chooser::Specific(player) => self.resolve_player(player, context, state),
            Chooser::Random => Err(ResolutionError::Unsupported(
                "random choices are not wired into the resolution machine yet",
            )),
        }
    }

    /// Resolves the players a per-player scope iterates, in turn order.
    pub(super) fn resolve_scope(
        &self,
        scope: PerPlayerScope,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<Vec<PlayerId>, ResolutionError> {
        match scope {
            PerPlayerScope::All => Ok(state.players.all().to_vec()),
            PerPlayerScope::AllOpponents => {
                state.players.opponents_of(context.controller).map_err(ResolutionError::from)
            }
            PerPlayerScope::BoundPlayers(binding) => {
                let bound = self
                    .context
                    .binding(&binding)
                    .ok_or(ResolutionError::UnknownBinding(binding))?;
                match bound {
                    Binding::Players(players) => Ok(players.iter().copied().collect()),
                    _ => Err(ResolutionError::Unsupported(
                        "a bound-players scope requires a players binding",
                    )),
                }
            }
        }
    }

    /// Resolves a player reference for single-player operations. Binding
    /// references read the resolver's typed context.
    pub(super) fn resolve_player(
        &self,
        player: PlayerRef,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<PlayerId, ResolutionError> {
        match player {
            PlayerRef::You => Ok(context.controller),
            PlayerRef::Opponent => state
                .players
                .opponents_of(context.controller)
                .map_err(ResolutionError::from)?
                .first()
                .copied()
                .ok_or(ResolutionError::Unsupported("the effect controller has no opponent")),
            PlayerRef::Iterated => context.iterated_player.ok_or(ResolutionError::Unsupported(
                "the iterated player reference is only valid inside per-player iteration",
            )),
            PlayerRef::OwnerOf(binding) => {
                // The owner of exactly one bound card: an ambiguous binding
                // would guess a player, so it fails loudly instead (CR 7.1
                // owner semantics).
                let Some(Binding::Cards(cards)) = self.context.binding(&binding) else {
                    return Err(ResolutionError::Unsupported(
                        "an owner-of-binding reference requires a bound card group",
                    ));
                };
                if cards.len() != 1 {
                    return Err(ResolutionError::Unsupported(
                        "an owner-of-binding reference requires the binding to hold exactly one card",
                    ));
                }
                let card = cards
                    .iter()
                    .next()
                    .copied()
                    .ok_or(ResolutionError::Unsupported("the binding lost its only card"))?;
                let instance = state.instances.get(&card).ok_or(ResolutionError::State(
                    crate::state::GameStateError::UnknownCard(card),
                ))?;
                Ok(instance.owner)
            }
            PlayerRef::Any => Err(ResolutionError::Unsupported(
                "player sets are not valid for single-player operations",
            )),
        }
    }

    /// Resolves a shuffle's scope to the decks to shuffle, in ascending
    /// player order so the shuffles apply deterministically.
    pub(super) fn resolve_shuffle_scope(
        &self,
        scope: &ShuffleScope,
        context: &EffectContext,
        state: &GameState,
    ) -> Result<BTreeSet<PlayerId>, ResolutionError> {
        match scope {
            ShuffleScope::Player(player) => {
                Ok(BTreeSet::from([self.resolve_player(player.clone(), context, state)?]))
            }
            ShuffleScope::BoundCardOwners(binding) => {
                let Binding::Cards(cards) = self
                    .context
                    .binding(binding)
                    .ok_or_else(|| ResolutionError::UnknownBinding(binding.clone()))?
                else {
                    return Err(ResolutionError::Unsupported(
                        "card-owner shuffles require a bound card group",
                    ));
                };
                let mut owners = BTreeSet::new();
                for card in cards {
                    let Some(instance) = state.instances.get(card) else {
                        return Err(ResolutionError::State(
                            crate::state::GameStateError::UnknownCard(*card),
                        ));
                    };
                    owners.insert(instance.owner);
                }
                Ok(owners)
            }
        }
    }
}

/// Whether selecting `chosen` objects satisfies `quantity`.
fn quantity_allows(quantity: Quantity, chosen: usize) -> bool {
    let chosen = u32::try_from(chosen).unwrap_or(u32::MAX);
    match quantity {
        Quantity::Exactly(n) => chosen == n,
        Quantity::UpTo(n) => chosen <= n,
        Quantity::AtLeast(n) => chosen >= n,
        Quantity::Between { min, max } => chosen >= min && chosen <= max,
        Quantity::AnyNumber | Quantity::AllMatching => true,
    }
}
