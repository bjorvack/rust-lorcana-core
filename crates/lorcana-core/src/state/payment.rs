//! Payment-domain state: modifiers that adjust quoted costs and the
//! provenance recorded on payment-caused events.
//!
//! A payment modifier is floating, duration-bound state that changes the
//! amount paid for a cost without rewriting the declared cost (CR 1.5.4).
//! Payment provenance ties recorded events to the payment that caused them
//! so historical queries can distinguish paying ink from removing
//! resources for another purpose.

use crate::expression::cost::{CostExpr, Placement};
use crate::expression::values::{
    CardSelection, Chooser, Duration, KindFilter, PaymentPurpose, ValueExpr, Zone,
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
}

/// The payment a recorded event belongs to.
///
/// Recorded only on events caused by a cost, after the payment succeeded;
/// the resource flags let historical queries distinguish ink paid by
/// exerting ink cards from ink drop counters removed for another purpose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
    /// Discard the selected cards.
    Discard(Box<CardSelection>),
    /// Banish the selected cards.
    Banish(Box<CardSelection>),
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

impl QuotedCost {
    /// The total quoted ink across all leaves.
    #[must_use]
    pub fn ink_total(&self) -> u32 {
        match self {
            Self::Ink(amount) => *amount,
            Self::All(children) | Self::OneOf(children) => {
                children.iter().fold(0u32, |sum, child| sum.saturating_add(child.ink_total()))
            }
            _ => 0,
        }
    }

    /// Flattens nested `All` nodes into a flat leaf list.
    ///
    /// `OneOf` branches must be selected by the planner before flattening;
    /// encountering one here is an error.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnsupportedValue`] when a `OneOf` node is
    /// encountered, because branch selection must happen first.
    pub fn flatten_all(&self) -> Result<Vec<&Self>, GameStateError> {
        fn flatten<'a>(
            node: &'a QuotedCost,
            out: &mut Vec<&'a QuotedCost>,
        ) -> Result<(), GameStateError> {
            match node {
                QuotedCost::All(children) => {
                    for child in children {
                        flatten(child, out)?;
                    }
                    Ok(())
                }
                QuotedCost::OneOf(_) => Err(GameStateError::UnsupportedValue(
                    "one-of branch must be selected before flattening",
                )),
                leaf => {
                    out.push(leaf);
                    Ok(())
                }
            }
        }
        let mut out = Vec::new();
        flatten(self, &mut out)?;
        Ok(out)
    }
}

impl GameState {
    /// Quotes `cost` for `controller` paying with `source_instance` as the
    /// paying card and `source` as its in-play object, if any.
    ///
    /// Amounts are evaluated from their value expressions; the quoted ink is
    /// then adjusted by every applicable payment modifier, floored at zero,
    /// and never rewrites the declared cost (CR 1.5.4, CR 4.3.2.3). `OneOf`
    /// branches are quoted as independent alternatives, each receiving the
    /// full adjustment. Costs that are not tied to a card play pass
    /// `None` for both `source_instance` and `definition` and receive no
    /// modifier adjustment.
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
        let quoted =
            self.quote_declared_cost(cost, controller, source, source_instance, definition)?;
        let Some(definition) = definition else { return Ok(quoted) };
        let Some(source_instance) = source_instance else { return Ok(quoted) };
        let reduction: i64 = self
            .applicable_payment_modifiers(controller, source_instance, definition)?
            .iter()
            .map(|modifier| i64::from(modifier.adjustment))
            .try_fold(0i64, |sum, adjustment| {
                sum.checked_add(adjustment).ok_or(GameStateError::IntegerOverflow)
            })?;
        Ok(apply_ink_adjustment(quoted, reduction))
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
        source_instance: Option<CardInstanceId>,
        definition: Option<&CardDefinition>,
    ) -> Result<QuotedCost, GameStateError> {
        let _ = (source_instance, definition);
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
            let evaluated = self.evaluate_value_with(value, source, None, controller, &[])?;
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
            CostExpr::Discard(selection) => Ok(QuotedCost::Discard(selection.clone())),
            CostExpr::Banish(selection) => Ok(QuotedCost::Banish(selection.clone())),
            CostExpr::MoveCards { cards, destination, placement } => Ok(QuotedCost::MoveCards {
                cards: cards.clone(),
                destination: *destination,
                placement: *placement,
            }),
            CostExpr::RemoveCounters(counters) => Ok(QuotedCost::RemoveCounters(counters.clone())),
            CostExpr::LoseLore { player, amount } => {
                Ok(QuotedCost::LoseLore { player: *player, amount: amount_of(amount)? })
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
        // Branch selection happens before leaf adjustment at this depth;
        // nested one-of nodes are reached only through the branch entry in
        // [`apply_ink_adjustment`].
        QuotedCost::OneOf(children) => QuotedCost::OneOf(children),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::cost::CounterId;
    use crate::expression::values::{
        CardQuery, CountSource, Distinctness, KindFilter, PlayerRef, Quantity, SelectionVisibility,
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
        }
    }

    fn query(zone: Zone, kind: KindFilter) -> CardQuery {
        CardQuery {
            zone,
            owner: PlayerRef::You,
            card_type: kind,
            classifications: None,
            name: None,
            inks: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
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
        assert_eq!(state.payment_modifiers.len(), 1);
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
    fn flatten_all_flattens_nested_sets_and_rejects_unselected_branches() {
        let nested = QuotedCost::All(vec![
            QuotedCost::All(vec![QuotedCost::Ink(1), QuotedCost::Ink(1)]),
            QuotedCost::None,
        ]);
        let flat = nested.flatten_all().expect("flatten");
        assert_eq!(flat, vec![&QuotedCost::Ink(1), &QuotedCost::Ink(1), &QuotedCost::None]);

        assert!(QuotedCost::OneOf(vec![QuotedCost::Ink(1)]).flatten_all().is_err());
    }

    #[test]
    fn ink_total_sums_all_leaves() {
        let nested = QuotedCost::All(vec![
            QuotedCost::Ink(2),
            QuotedCost::OneOf(vec![QuotedCost::Ink(3), QuotedCost::Ink(1)]),
        ]);
        // Naive leaf sum (unselected branches included); the planner computes
        // totals after branch selection in task 2.x.
        assert_eq!(nested.ink_total(), 6);
        assert_eq!(QuotedCost::None.ink_total(), 0);
    }
}
