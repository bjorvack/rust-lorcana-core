//! Payment-domain state: modifiers that adjust quoted costs and the
//! provenance recorded on payment-caused events.
//!
//! A payment modifier is floating, duration-bound state that changes the
//! amount paid for a cost without rewriting the declared cost (CR 1.5.4).
//! Payment provenance ties recorded events to the payment that caused them
//! so historical queries can distinguish paying ink from removing
//! resources for another purpose.

use serde::{Deserialize, Serialize};

use crate::expression::ability::{AbilityExpr, PaymentReductionTarget, StaticModifier};
use crate::expression::cost::{CostExpr, Placement};
use crate::expression::values::{
    CardSelection, Chooser, ConditionExpr, Duration, KindFilter, PaymentPurpose, ValueExpr, Zone,
};
use crate::schema::CardDefinition;

use super::game::{GameState, GameStateError};
use super::id::{
    CardInstanceId, EffectInstanceId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId,
};

/// What a payment modifier applies to.
///
/// Scopes mirror the official payment-modifier shapes: reductions for "the
/// next [card type] you play" and self-referential reductions for playing a
/// specific card (CR 4.3.6).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaymentModifierScope {
    /// The next card the controller plays that matches the filter.
    NextCardPlayed {
        /// Restricts which card kinds the modifier applies to; `None`
        /// matches every card.
        filter: Option<KindFilter>,
    },
    /// Playing one specific card instance, such as a self-referential
    /// reduction on the card carrying the ability.
    SpecificCard {
        /// The card the modifier applies to.
        instance: CardInstanceId,
    },
}

/// A stored adjustment to the amount paid for a cost.
///
/// The adjustment is summed into the quoted total; negative values reduce
/// the amount paid. The declared cost on the card definition is never
/// rewritten.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentModifier {
    /// The modifier identifier.
    pub id: PaymentModifierId,
    /// The signed adjustment applied to the quoted total.
    pub adjustment: i32,
    /// What the modifier applies to.
    pub scope: PaymentModifierScope,
    /// The controller whose payments the modifier adjusts.
    pub controller: PlayerId,
    /// The generated effect that created the modifier, if any.
    pub source: Option<EffectInstanceId>,
    /// How long the modifier lasts.
    pub duration: Duration,
    /// The turn in which the modifier was created.
    pub created_turn: u32,
    /// The event sequence position when the modifier was created; with
    /// [`PaymentModifier::created_turn`] it forms the creation watermark used
    /// by `UntilEvent` durations.
    pub created_sequence: u32,
    /// The activation condition re-evaluated while the modifier is pending:
    /// the modifier applies only while the condition holds. `None` applies
    /// unconditionally.
    pub condition: Option<ConditionExpr>,
    /// The in-play object that created the modifier, when one exists. The
    /// condition's source-scoped reads ("here", source state) resolve
    /// against it while the modifier is pending.
    pub source_object: Option<ObjectInstanceId>,
}

/// The payment a recorded event belongs to.
///
/// Recorded only on events caused by a cost, after the payment succeeded;
/// the resource flags let historical queries distinguish ink paid by
/// exerting ink cards from ink drop counters removed for another purpose.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaymentProvenance {
    /// The payment this event belongs to.
    pub id: PaymentId,
    /// Why the payment was made.
    pub purpose: PaymentPurpose,
    /// Whether the payment exerted ready ink cards.
    pub used_ink_cards: bool,
    /// Whether the payment removed ink drop counters.
    pub used_ink_drop_counters: bool,
}

/// A quoted cost: the declared structure with amounts resolved to concrete
/// numbers and payment modifiers applied to the ink leaves.
///
/// The structure mirrors [`CostExpr`]; only ink amounts are concrete and
/// adjusted. Selections stay symbolic until the planner resolves candidates.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuotedCost {
    /// No cost at all.
    None,
    /// Every child obligation must be paid in full.
    All(Vec<QuotedCost>),
    /// Exactly one complete branch is chosen and paid.
    OneOf(Vec<QuotedCost>),
    /// Pay the quoted number of ink.
    Ink(u32),
    /// Exert the selected cards.
    Exert(Box<CardSelection>),
    /// Exert the object whose ability or effect is being paid for.
    ExertSource,
    /// Discard the selected cards.
    Discard(Box<CardSelection>),
    /// Discard the selected cards and record them under the payment
    /// binding, mirroring [`crate::expression::cost::CostExpr::DiscardBound`].
    DiscardBound {
        /// Which cards.
        selection: Box<CardSelection>,
        /// The payment binding the discarded cards are recorded under.
        bind: crate::expression::values::BindingId,
    },
    /// Banish the selected cards.
    Banish(Box<CardSelection>),
    /// Banish the selected cards and record them, with their last-known
    /// characteristics, under the payment binding — mirroring
    /// [`crate::expression::cost::CostExpr::BanishBound`].
    BanishBound {
        /// Which cards.
        selection: Box<CardSelection>,
        /// The payment binding the banished cards are recorded under.
        bind: crate::expression::values::BindingId,
    },
    /// Banish the object whose ability or effect is being paid for.
    BanishSource,
    /// Move the selected cards to a destination zone.
    MoveCards {
        /// Which cards.
        cards: Box<CardSelection>,
        /// Where they go.
        destination: Zone,
        /// Where in the destination they land.
        placement: Placement,
    },
    /// Remove counters.
    RemoveCounters(crate::expression::cost::CounterSelection),
    /// The chosen player loses the quoted amount of lore.
    LoseLore {
        /// Who pays.
        player: Chooser,
        /// How much.
        amount: u32,
    },
}

impl QuotedCost {}

impl GameState {
    /// Quotes `cost` for `controller` paying with `source_instance` as the
    /// paying card and `source` as its in-play object, if any.
    ///
    /// Amounts are evaluated from their value expressions; the quoted ink is
    /// then adjusted by every applicable payment modifier, floored at zero,
    /// and never rewrites the declared cost (CR 1.5.4, CR 4.3.2.3). `OneOf`
    /// branches — at any depth — are quoted as independent alternatives,
    /// each receiving the adjustment that remains at that depth after
    /// earlier leaves consumed their share, because only one branch is ever
    /// paid. Costs that are not tied to a card
    /// play pass `None` for both `source_instance` and `definition` and
    /// receive no modifier adjustment.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::InvalidMove`] when the declared cost fails
    /// [`CostExpr::validate_shape`], [`GameStateError::UnsupportedValue`]
    /// when an amount evaluates outside the non-negative `u32` range or an
    /// increase has no ink leaf to apply to, or any evaluation error from
    /// the value expressions.
    pub fn quote_cost(
        &self,
        cost: &CostExpr,
        controller: PlayerId,
        source: Option<ObjectInstanceId>,
        source_instance: Option<CardInstanceId>,
        definition: Option<&CardDefinition>,
    ) -> Result<QuotedCost, GameStateError> {
        let quoted = self.quote_declared_cost(cost, controller, source)?;
        let Some(definition) = definition else { return Ok(quoted) };
        let Some(source_instance) = source_instance else { return Ok(quoted) };
        let stored: i64 = self
            .applicable_payment_modifiers(controller, source_instance, definition)?
            .iter()
            .map(|modifier| i64::from(modifier.adjustment))
            .try_fold(0i64, |sum, adjustment| {
                sum.checked_add(adjustment).ok_or(GameStateError::IntegerOverflow)
            })?;
        let reduction = stored
            .checked_add(self.static_payment_adjustment(controller, source_instance, definition)?)
            .ok_or(GameStateError::IntegerOverflow)?;
        Ok(apply_ink_adjustment(quoted, reduction))
    }

    /// The quotation-time adjustment from continuous and self-referential
    /// static payment reductions. Unlike stored `next play` modifiers these
    /// are not consumed: they exist exactly while their source/condition
    /// qualifies.
    pub(crate) fn static_payment_adjustment(
        &self,
        controller: PlayerId,
        source_instance: CardInstanceId,
        definition: &CardDefinition,
    ) -> Result<i64, GameStateError> {
        let mut adjustment = 0_i64;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::PaymentReduction {
                target: PaymentReductionTarget::Cards(query),
                amount,
            } = &static_ability.modifier
            else {
                continue;
            };
            if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
                return Err(GameStateError::UnsupportedValue(
                    "card static payment reductions with durations other than while-source-in-play",
                ));
            }
            let scope = super::eval::EvalScope::state_only(
                Some(source_object.id),
                None,
                source_object.controller,
            );
            if let Some(condition) = &static_ability.condition {
                if !self.evaluate_condition_with(condition, &scope)? {
                    continue;
                }
            }
            if !self.payment_candidate_matches(
                source_instance,
                query,
                source_object.controller,
                &scope,
            )? {
                continue;
            }
            adjustment = adjustment
                .checked_sub(self.nonnegative_payment_amount(amount, &scope)?)
                .ok_or(GameStateError::IntegerOverflow)?;
        }

        // Self-referential reductions are printed on the candidate itself
        // and function while that card is in the non-Play zone it is played
        // from. The candidate is already the card being quoted, so no name
        // or definition matching is involved.
        for ability in &definition.abilities {
            let AbilityExpr::Static(static_ability) = ability else { continue };
            let StaticModifier::PaymentReduction {
                target: PaymentReductionTarget::ThisCard,
                amount,
            } = &static_ability.modifier
            else {
                continue;
            };
            if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
                return Err(GameStateError::UnsupportedValue(
                    "self-referential payment reductions with durations other than while-source-in-play",
                ));
            }
            let scope = super::eval::EvalScope::state_only(None, None, controller);
            if let Some(condition) = &static_ability.condition {
                if !self.evaluate_condition_with(condition, &scope)? {
                    continue;
                }
            }
            adjustment = adjustment
                .checked_sub(self.nonnegative_payment_amount(amount, &scope)?)
                .ok_or(GameStateError::IntegerOverflow)?;
        }
        Ok(adjustment)
    }

    fn nonnegative_payment_amount(
        &self,
        amount: &ValueExpr,
        scope: &super::eval::EvalScope<'_>,
    ) -> Result<i64, GameStateError> {
        let value = self.evaluate_value_with(amount, scope)?;
        if value < 0 {
            return Err(GameStateError::UnsupportedValue(
                "payment reduction amounts must be nonnegative",
            ));
        }
        Ok(value)
    }

    fn payment_candidate_matches(
        &self,
        card: CardInstanceId,
        query: &crate::expression::values::CardQuery,
        source_controller: PlayerId,
        scope: &super::eval::EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        if query.stack_position.is_some() || query.filter_group.is_some() {
            return Err(GameStateError::UnsupportedValue(
                "payment reduction card queries cannot use stack positions or bound groups",
            ));
        }
        let instance = self.instances.get(&card).ok_or(GameStateError::UnknownCard(card))?;
        let Some(location) = instance.location else { return Ok(false) };
        if location.zone != query.zone {
            return Ok(false);
        }
        let owner_matches = match &query.owner {
            crate::expression::values::PlayerRef::You => location.owner == source_controller,
            crate::expression::values::PlayerRef::Opponent => {
                self.players.opponents_of(source_controller)?.contains(&location.owner)
            }
            crate::expression::values::PlayerRef::Any => true,
            crate::expression::values::PlayerRef::Iterated
            | crate::expression::values::PlayerRef::OwnerOf(_) => {
                return Err(GameStateError::UnsupportedValue(
                    "binding and iterated players are not valid in a payment reduction query",
                ));
            }
        };
        if !owner_matches {
            return Ok(false);
        }
        self.card_matches_query(card, None, query, scope)
    }

    /// Quotes `cost` without applying payment modifiers: the declared
    /// structure with amounts resolved to concrete numbers.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`GameState::quote_cost`].
    pub fn quote_declared_cost(
        &self,
        cost: &CostExpr,
        controller: PlayerId,
        source: Option<ObjectInstanceId>,
    ) -> Result<QuotedCost, GameStateError> {
        if let Err(shape) = cost.validate_shape() {
            return Err(GameStateError::InvalidMove(shape.message()));
        }
        self.quote_node(cost, controller, source)
    }

    fn quote_node(
        &self,
        cost: &CostExpr,
        controller: PlayerId,
        source: Option<ObjectInstanceId>,
    ) -> Result<QuotedCost, GameStateError> {
        let amount_of = |value: &ValueExpr| -> Result<u32, GameStateError> {
            let evaluated = self.evaluate_value_with(
                value,
                &super::eval::EvalScope::state_only(source, None, controller),
            )?;
            u32::try_from(evaluated).map_err(|_| {
                GameStateError::UnsupportedValue("cost amount is not a non-negative u32")
            })
        };
        match cost {
            CostExpr::None => Ok(QuotedCost::None),
            CostExpr::All(children) => Ok(QuotedCost::All(
                children
                    .iter()
                    .map(|child| self.quote_node(child, controller, source))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            CostExpr::OneOf(children) => Ok(QuotedCost::OneOf(
                children
                    .iter()
                    .map(|child| self.quote_node(child, controller, source))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            CostExpr::Ink(value) => Ok(QuotedCost::Ink(amount_of(value)?)),
            CostExpr::Exert(selection) => Ok(QuotedCost::Exert(selection.clone())),
            CostExpr::ExertSource => Ok(QuotedCost::ExertSource),
            CostExpr::Discard(selection) => Ok(QuotedCost::Discard(selection.clone())),
            CostExpr::DiscardBound { selection, bind } => {
                Ok(QuotedCost::DiscardBound { selection: selection.clone(), bind: bind.clone() })
            }
            CostExpr::Banish(selection) => Ok(QuotedCost::Banish(selection.clone())),
            CostExpr::BanishBound { selection, bind } => {
                Ok(QuotedCost::BanishBound { selection: selection.clone(), bind: bind.clone() })
            }
            CostExpr::BanishSource => Ok(QuotedCost::BanishSource),
            CostExpr::MoveCards { cards, destination, placement } => Ok(QuotedCost::MoveCards {
                cards: cards.clone(),
                destination: *destination,
                placement: *placement,
            }),
            CostExpr::RemoveCounters(counters) => Ok(QuotedCost::RemoveCounters(counters.clone())),
            CostExpr::LoseLore { player, amount } => {
                Ok(QuotedCost::LoseLore { player: player.clone(), amount: amount_of(amount)? })
            }
        }
    }
}

/// Applies the signed ink adjustment to the quoted tree.
///
/// Reductions are distributed depth-first across ink leaves and floor the
/// total at zero. Increases land on the first ink leaf; a cost without an
/// ink leaf cannot absorb an increase. `OneOf` branches are independent
/// alternatives and each receive the full adjustment.
fn apply_ink_adjustment(node: QuotedCost, adjustment: i64) -> QuotedCost {
    match node {
        QuotedCost::OneOf(children) => QuotedCost::OneOf(
            children.into_iter().map(|child| apply_ink_adjustment(child, adjustment)).collect(),
        ),
        other => {
            let mut remaining = adjustment;
            adjust_ink_leaves(other, &mut remaining)
        }
    }
}

fn adjust_ink_leaves(node: QuotedCost, remaining: &mut i64) -> QuotedCost {
    match node {
        QuotedCost::Ink(amount) => match *remaining {
            // Reduce this leaf by as much of the reduction as it covers.
            n if n < 0 => {
                let reduction = (-n).min(i64::from(amount));
                *remaining += reduction;
                QuotedCost::Ink(amount - u32::try_from(reduction).unwrap_or(0))
            }
            // Increases land on the first leaf encountered.
            n if n > 0 => {
                let increase = u32::try_from(n).unwrap_or(u32::MAX);
                *remaining -= i64::from(increase);
                QuotedCost::Ink(amount.saturating_add(increase))
            }
            _ => QuotedCost::Ink(amount),
        },
        QuotedCost::All(children) => QuotedCost::All(
            children.into_iter().map(|child| adjust_ink_leaves(child, remaining)).collect(),
        ),
        // Nested branches are independent alternatives and each receives the
        // full adjustment reached at this depth; none of them consumes from
        // `remaining`, because only one branch will ever be paid.
        QuotedCost::OneOf(children) => QuotedCost::OneOf(
            children.into_iter().map(|child| apply_ink_adjustment(child, *remaining)).collect(),
        ),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::ability::StaticAbility;
    use crate::expression::cost::CounterId;
    use crate::expression::values::{
        AtLocationFilter, CardQuery, ConditionExpr, CountSource, Distinctness, KindFilter,
        PlayerRef, Predicate, Quantity, SelectionVisibility,
    };
    use crate::schema::{CardDefinitionId, CardKind, CardName, Ink, InkSet};
    use crate::state::player::Player;
    use crate::state::Visibility;

    fn definition(id: &str) -> CardDefinition {
        CardDefinition {
            id: id.parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: id.to_string(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character {
                version: "1".to_string(),
                strength: 3,
                willpower: 4,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn query(zone: Zone, kind: KindFilter) -> CardQuery {
        CardQuery {
            keyword: None,
            zone,
            owner: PlayerRef::You,
            card_type: kind,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        }
    }

    fn selection(zone: Zone, kind: KindFilter) -> CardSelection {
        CardSelection {
            query: query(zone, kind),
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    /// A state with one card in hand, its definition loaded.
    fn hand_state() -> (GameState, CardInstanceId, CardDefinition) {
        let def = definition("test-bear");
        let mut state = GameState::new(0, &[Player::new(PlayerId::new(1))]).expect("valid state");
        state.add_definition(def.clone());
        let card = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");
        (state, card, def)
    }

    #[test]
    fn fixed_ink_quotes_to_itself() {
        let (state, card, def) = hand_state();
        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(2)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(2));
    }

    #[test]
    fn dynamic_ink_counts_the_current_zones() {
        let (mut state, card, def) = hand_state();
        let second = state.create_instance(def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(second, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let dynamic = ValueExpr::Count(Box::new(CountSource::Query(Box::new(query(
            Zone::Hand,
            KindFilter::Any,
        )))));
        let quoted = state
            .quote_cost(&CostExpr::Ink(dynamic), PlayerId::new(1), None, Some(card), Some(&def))
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(2));
    }

    #[test]
    fn modifier_reduces_quoted_ink_without_rewriting_the_declared_cost() {
        let (mut state, card, def) = hand_state();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: Some(KindFilter::Character) },
                PlayerId::new(1),
                None,
                Duration::ThisTurn,
                None,
                None,
            )
            .expect("add modifier");

        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(2)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(1));
        // The declared cost is untouched (CR 1.5.4).
        assert_eq!(def.cost, 3);
        assert_eq!(state.payments.modifiers.len(), 1);
    }

    #[test]
    fn reductions_floor_at_zero_and_structure_is_preserved() {
        let (mut state, card, def) = hand_state();
        state
            .add_payment_modifier(
                -5,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            )
            .expect("add modifier");

        let cost = CostExpr::All(vec![
            CostExpr::Ink(ValueExpr::Fixed(2)),
            CostExpr::Exert(Box::new(selection(Zone::Play, KindFilter::Character))),
        ]);
        let quoted =
            state.quote_cost(&cost, PlayerId::new(1), None, Some(card), Some(&def)).expect("quote");
        match quoted {
            QuotedCost::All(leaves) => {
                assert_eq!(leaves[0], QuotedCost::Ink(0));
                assert!(matches!(leaves[1], QuotedCost::Exert(_)));
            }
            other => panic!("expected All, got {other:?}"),
        }
    }

    #[test]
    fn one_of_branches_each_receive_the_full_adjustment() {
        let (mut state, card, def) = hand_state();
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: None },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                None,
                None,
            )
            .expect("add modifier");

        let cost = CostExpr::OneOf(vec![
            CostExpr::Ink(ValueExpr::Fixed(3)),
            CostExpr::Ink(ValueExpr::Fixed(1)),
        ]);
        let quoted =
            state.quote_cost(&cost, PlayerId::new(1), None, Some(card), Some(&def)).expect("quote");
        assert_eq!(quoted, QuotedCost::OneOf(vec![QuotedCost::Ink(2), QuotedCost::Ink(0)]));
    }

    #[test]
    fn increases_land_on_the_first_ink_leaf() {
        let (state, card, def) = hand_state();
        // A synthetic +1 modifier proves the increase path; negative
        // adjustments are the official shape (CR 1.5.4).
        let quoted = apply_ink_adjustment(QuotedCost::Ink(0), 1);
        assert_eq!(quoted, QuotedCost::Ink(1));
        let _ = (&state, &card, &def);
    }

    #[test]
    fn quoting_rejects_malformed_shapes() {
        let (state, card, def) = hand_state();
        assert!(matches!(
            state.quote_cost(
                &CostExpr::All(vec![]),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def)
            ),
            Err(GameStateError::InvalidMove("cost set has no branches"))
        ));
        assert!(matches!(
            state.quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(-1)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def)
            ),
            Err(GameStateError::InvalidMove("cost amount is negative"))
        ));
    }

    #[test]
    fn counter_costs_quote_only_exact_quantities() {
        let (state, card, def) = hand_state();
        let counters = crate::expression::cost::CounterSelection {
            counter: CounterId::new("damage").expect("valid"),
            quantity: Quantity::UpTo(1),
        };
        assert!(matches!(
            state.quote_cost(
                &CostExpr::RemoveCounters(counters),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def)
            ),
            Err(GameStateError::InvalidMove("counter cost requires an exact quantity"))
        ));
    }

    #[test]
    fn nested_one_of_branches_receive_the_remaining_adjustment() {
        // A OneOf nested inside All is reached by the leaf walker. Earlier
        // leaves consume the adjustment first; each branch is an independent
        // alternative receiving whatever remains at that depth, because only
        // one branch is ever paid (CR 1.5.4).
        let nested = QuotedCost::All(vec![
            QuotedCost::Ink(1),
            QuotedCost::OneOf(vec![QuotedCost::Ink(3), QuotedCost::Ink(1)]),
        ]);
        let quoted = apply_ink_adjustment(nested, -2);
        assert_eq!(
            quoted,
            QuotedCost::All(vec![
                QuotedCost::Ink(0),
                QuotedCost::OneOf(vec![QuotedCost::Ink(2), QuotedCost::Ink(0)])
            ])
        );

        // A reduction larger than everything floors at zero without going
        // negative.
        let nested = QuotedCost::All(vec![
            QuotedCost::Ink(2),
            QuotedCost::OneOf(vec![QuotedCost::Ink(3), QuotedCost::Ink(1)]),
        ]);
        let quoted = apply_ink_adjustment(nested, -5);
        assert_eq!(
            quoted,
            QuotedCost::All(vec![
                QuotedCost::Ink(0),
                QuotedCost::OneOf(vec![QuotedCost::Ink(0), QuotedCost::Ink(0)])
            ])
        );
    }

    /// A character definition carrying one static payment reduction.
    fn reduction_definition(
        id: &str,
        target: PaymentReductionTarget,
        condition: Option<ConditionExpr>,
        duration: Duration,
    ) -> CardDefinition {
        let mut def = definition(id);
        def.abilities.push(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: None,
            text: None,
            condition,
            duration,
            modifier: StaticModifier::PaymentReduction {
                target,
                amount: Box::new(ValueExpr::Fixed(1)),
            },
        })));
        def
    }

    #[test]
    fn static_payment_reductions_apply_while_their_source_is_in_play() {
        let (mut state, card, def) = hand_state();
        // The source in play reduces the next character played from your
        // hand: the candidate is quoted from its own zone (CR 4.3.6).
        let source_def = reduction_definition(
            "test-patron",
            PaymentReductionTarget::Cards(Box::new(query(Zone::Hand, KindFilter::Character))),
            None,
            Duration::IndefiniteWhileSourceInPlay,
        );
        state.add_definition(source_def.clone());
        let source_card =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");

        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(2));

        // A reduction scoped to the source's own zone does not reach a hand
        // candidate, so the total keeps its single reduction.
        let play_source_def = reduction_definition(
            "test-patron-two",
            PaymentReductionTarget::Cards(Box::new(query(Zone::Play, KindFilter::Character))),
            None,
            Duration::IndefiniteWhileSourceInPlay,
        );
        state.add_definition(play_source_def.clone());
        let play_source_card =
            state.create_instance(play_source_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                play_source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");

        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(2));
    }

    #[test]
    fn static_payment_reductions_respect_their_condition() {
        let (mut state, card, def) = hand_state();
        // An empty Any is vacuously false, so the reduction never qualifies.
        let source_def = reduction_definition(
            "test-patron",
            PaymentReductionTarget::Cards(Box::new(query(Zone::Hand, KindFilter::Character))),
            Some(ConditionExpr::Any(Vec::new())),
            Duration::IndefiniteWhileSourceInPlay,
        );
        state.add_definition(source_def.clone());
        let source_card =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");

        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(3));
    }

    #[test]
    fn self_referential_payment_reductions_apply_to_their_own_card() {
        let (mut state, plain_card, plain_def) = hand_state();
        let self_def = reduction_definition(
            "test-cheap-self",
            PaymentReductionTarget::ThisCard,
            None,
            Duration::IndefiniteWhileSourceInPlay,
        );
        state.add_definition(self_def.clone());
        let self_card =
            state.create_instance(self_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(self_card, Zone::Hand, PlayerId::new(1), Visibility::FaceDown, None)
            .expect("deal");

        let self_quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(self_card),
                Some(&self_def),
            )
            .expect("quote");
        assert_eq!(self_quoted, QuotedCost::Ink(2));
        let plain_quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(plain_card),
                Some(&plain_def),
            )
            .expect("quote");
        assert_eq!(plain_quoted, QuotedCost::Ink(3));
    }

    #[test]
    fn static_payment_reductions_reject_durations_other_than_while_source_in_play() {
        let (mut state, card, def) = hand_state();
        let source_def = reduction_definition(
            "test-patron",
            PaymentReductionTarget::Cards(Box::new(query(Zone::Hand, KindFilter::Character))),
            None,
            Duration::ThisTurn,
        );
        state.add_definition(source_def.clone());
        let source_card =
            state.create_instance(source_def.id.clone(), PlayerId::new(1)).expect("create");
        state
            .place_card(
                source_card,
                Zone::Play,
                PlayerId::new(1),
                Visibility::FaceUp,
                Some(PlayerId::new(1)),
            )
            .expect("enter play");
        assert!(matches!(
            state.quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));

        // The same holds for a self-referential reduction.
        let self_def = reduction_definition(
            "test-cheap-self",
            PaymentReductionTarget::ThisCard,
            None,
            Duration::ThisTurn,
        );
        assert!(matches!(
            state.quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&self_def),
            ),
            Err(GameStateError::UnsupportedValue(_))
        ));
    }

    /// A definition of `id` with the given kind, for the location arrangement.
    fn definition_with_kind(id: &str, kind: CardKind) -> CardDefinition {
        let mut def = definition(id);
        def.kind = kind;
        def
    }

    /// A state with a hand character, a location in play, and a visitor
    /// character at that location: the "a character here" arrangement.
    /// Returns the state, the hand candidate and its definition, the
    /// location object, and the visitor card.
    fn here_state() -> (GameState, CardInstanceId, CardDefinition, ObjectInstanceId, CardInstanceId)
    {
        let (mut state, card, def) = hand_state();
        let haven = definition_with_kind(
            "test-haven",
            CardKind::Location { version: "1".to_string(), move_cost: 2, willpower: 3, lore: 1 },
        );
        let visitor = definition_with_kind(
            "test-visitor",
            CardKind::Character { version: "1".to_string(), strength: 2, willpower: 3, lore: 1 },
        );
        state.add_definition(haven.clone());
        state.add_definition(visitor.clone());
        let haven_card =
            state.create_instance(haven.id.clone(), PlayerId::new(1)).expect("create haven");
        let visitor_card =
            state.create_instance(visitor.id.clone(), PlayerId::new(1)).expect("create visitor");
        for instance in [haven_card, visitor_card] {
            state
                .place_card(
                    instance,
                    Zone::Play,
                    PlayerId::new(1),
                    Visibility::FaceUp,
                    Some(PlayerId::new(1)),
                )
                .expect("enter play");
        }
        let haven_object = state.object_for_instance(haven_card).expect("haven object");
        let visitor_object = state.object_for_instance(visitor_card).expect("visitor object");
        state.set_character_location(visitor_object, haven_object).expect("arrange");
        (state, card, def, haven_object, visitor_card)
    }

    #[test]
    fn conditional_payment_reduction_applies_only_while_its_condition_holds() {
        let (mut state, card, def, haven_object, visitor_card) = here_state();
        // "If you have a character here": the condition reads the creating
        // object's location relation through the at-location source filter.
        let mut here = query(Zone::Play, KindFilter::Character);
        here.at_location = Some(AtLocationFilter::Source);
        let condition = ConditionExpr::Predicate(Predicate::CardExists(Box::new(here)));
        state
            .add_payment_modifier(
                -1,
                PaymentModifierScope::NextCardPlayed { filter: Some(KindFilter::Character) },
                PlayerId::new(1),
                None,
                Duration::UntilConsumed,
                Some(condition),
                Some(haven_object),
            )
            .expect("add modifier");

        // The condition holds: the character at the source location earns
        // the reduction on the matching play.
        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(2));

        // The character leaves: the condition stops holding, the reduction
        // applies no discount, and the pending modifier survives the failed
        // quote unconsumed.
        state
            .move_card(visitor_card, Zone::Discard, PlayerId::new(1), Visibility::FaceUp, None)
            .expect("leave play");
        let quoted = state
            .quote_cost(
                &CostExpr::Ink(ValueExpr::Fixed(3)),
                PlayerId::new(1),
                None,
                Some(card),
                Some(&def),
            )
            .expect("quote");
        assert_eq!(quoted, QuotedCost::Ink(3));
        assert_eq!(
            state.payments.modifiers.len(),
            1,
            "the pending reduction survives its failed quote"
        );
    }
}
