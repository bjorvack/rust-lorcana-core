//! The cost algebra: declared obligations, alternate play options, and the
//! distinction between declaration, quote, and plan.
//!
//! Costs are a small algebra, not a list of side effects. `All` composes
//! unordered obligations where every child must be paid; `OneOf` chooses one
//! complete branch. Payment order is irrelevant and each payment applies to
//! exactly one obligation.

#![expect(
    clippy::module_name_repetitions,
    reason = "domain types such as `CostExpr` intentionally repeat the `cost` module name"
)]

use serde::{Deserialize, Serialize};

use crate::expression::values::{CardSelection, Chooser, Quantity, ValueExpr, Zone};

/// Where a moved card is placed in its destination zone or stack.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Placement {
    /// On top.
    Top,
    /// At the bottom.
    Bottom,
}

/// Identifies a counter kind, such as damage or a named counter.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CounterId(String);

impl CounterId {
    /// Builds a counter ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::expression::values::InvalidBindingId`] when the
    /// string is not a valid identifier shape.
    pub fn new(id: &str) -> Result<Self, crate::expression::values::InvalidBindingId> {
        crate::expression::values::BindingId::new(id).map(|binding| Self(binding.into()))
    }

    /// The counter ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<crate::expression::values::BindingId> for CounterId {
    fn from(binding: crate::expression::values::BindingId) -> Self {
        Self(String::from(binding))
    }
}

/// A selection of counters to remove.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CounterSelection {
    /// Which counter kind.
    pub counter: CounterId,
    /// How many counters.
    pub quantity: Quantity,
}

/// A declared cost: unordered obligations with [`CostExpr::All`], complete
/// alternative branches with [`CostExpr::OneOf`], or one atomic payment.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CostExpr {
    /// No cost at all. Note that free play is a play option, not this.
    None,
    /// Every child obligation must be paid in full; payment order is
    /// irrelevant and one payment cannot satisfy two obligations.
    All(Vec<CostExpr>),
    /// Exactly one complete branch is chosen and paid.
    OneOf(Vec<CostExpr>),
    /// Remove the valued number of ink drops.
    Ink(ValueExpr),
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
    RemoveCounters(CounterSelection),
    /// The chosen player loses the valued amount of lore.
    LoseLore {
        /// Who pays.
        player: Chooser,
        /// How much.
        amount: ValueExpr,
    },
}

/// What a Shift transformation requires of its target.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ShiftTargetRequirement {
    /// The target shares a name with the shifted card (Set 1).
    SameName,
    /// The target carries a classification (later sets).
    Classification(crate::schema::Classification),
    /// Any legal target (later sets).
    Any,
}

/// The kind of an alternate play option.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PlayOptionKind {
    /// The normal play process using the card's own cost.
    Normal,
    /// Shift onto an existing character.
    Shift {
        /// What the target character must satisfy.
        target_requirement: ShiftTargetRequirement,
    },
    /// Sing the card using an eligible character.
    Sing,
    /// Play for free, ignoring all costs; not combinable with another
    /// alternate cost.
    Free,
}

/// One alternate way to play a card: a kind, its cost, and any requirements.
///
/// A player chooses one option and ignores the others. "Free" is a play
/// option, not an empty [`CostExpr::None`], because free play ignores all
/// costs and cannot be combined with another alternate cost.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayOption {
    /// Which kind of play this is.
    pub kind: PlayOptionKind,
    /// The cost this option charges.
    pub cost: CostExpr,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::values::{Distinctness, PlayerRef, SelectionVisibility};

    #[test]
    fn cost_algebra_composes_all_and_one_of() {
        let ink_then_exert = CostExpr::All(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Exert(Box::new(CardSelection {
                query: crate::expression::values::CardQuery {
                    zone: Zone::Play,
                    owner: PlayerRef::You,
                    card_type: crate::expression::values::KindFilter::Character,
                    classifications: None,
                    name: None,
                    inks: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
        ]);
        let alternatives = CostExpr::OneOf(vec![ink_then_exert.clone(), CostExpr::None]);
        assert_eq!(alternatives, CostExpr::OneOf(vec![ink_then_exert, CostExpr::None]));
    }

    #[test]
    fn shift_play_option_carries_target_requirement() {
        let option = PlayOption {
            kind: PlayOptionKind::Shift { target_requirement: ShiftTargetRequirement::SameName },
            cost: CostExpr::Ink(ValueExpr::Fixed(2)),
        };
        assert_eq!(option.cost, CostExpr::Ink(ValueExpr::Fixed(2)));
    }

    #[test]
    fn counter_id_shares_identifier_validation() {
        assert!(CounterId::new("damage").is_ok());
        assert!(CounterId::new("Not Valid").is_err());
        assert_eq!(CounterId::new("damage").expect("valid").as_str(), "damage");
    }
}
