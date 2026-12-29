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

use crate::expression::values::{BindingId, CardSelection, Chooser, Quantity, ValueExpr, Zone};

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
        BindingId::new(id).map(|binding| Self(binding.into()))
    }

    /// The counter ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<BindingId> for CounterId {
    fn from(binding: BindingId) -> Self {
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
    /// Exert the object whose ability or effect is being paid for.
    ///
    /// Activated abilities print this as the exert symbol before the dash;
    /// unlike a selection, it can only ever refer to the source object and
    /// therefore cannot be satisfied by another copy of the same card.
    ExertSource,
    /// Discard the selected cards.
    Discard(Box<CardSelection>),
    /// Discard the selected cards, recording them as a named payment
    /// binding the paying ability's effect reads with
    /// [`crate::expression::values::ReferenceExpr::PaidWith`] — "gain lore
    /// equal to the discarded character's {L}". The payment binds at plan
    /// time, before the effect resolves.
    DiscardBound {
        /// Which cards.
        selection: Box<CardSelection>,
        /// The payment binding the discarded cards are recorded under.
        bind: BindingId,
    },
    /// Banish the selected cards.
    Banish(Box<CardSelection>),
    /// Banish the selected cards, recording them as a named payment binding
    /// the paying ability's effect reads with
    /// [`crate::expression::values::ReferenceExpr::PaidWith`] — "Banish one
    /// of your characters with Reckless to banish chosen character with
    /// less {S} than that character." The payment binds at plan time, before
    /// the effect resolves, and records each paid card's last-known
    /// characteristics: what they were just before the card left play
    /// (CR 6.7.7), so a dependent comparison never answers from a live read
    /// of a card no longer in play.
    BanishBound {
        /// Which cards.
        selection: Box<CardSelection>,
        /// The payment binding the banished cards are recorded under.
        bind: BindingId,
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
    /// The target shares one of the listed names: "named A or B" (CR 8.10.1).
    /// A dual-named target matches through any of its names.
    Named(Vec<String>),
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

impl PlayOptionKind {
    /// The option's filter family, used by play-provenance matching: any
    /// Shift target requirement or cost matches `PlayOptionFilter::Shift`.
    #[must_use]
    pub const fn family(&self) -> crate::expression::values::PlayOptionFilter {
        match self {
            Self::Normal => crate::expression::values::PlayOptionFilter::Normal,
            Self::Shift { .. } => crate::expression::values::PlayOptionFilter::Shift,
            Self::Sing => crate::expression::values::PlayOptionFilter::Sing,
            Self::Free => crate::expression::values::PlayOptionFilter::Free,
        }
    }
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

/// Why a declared cost is structurally invalid.
///
/// Static, declaration-level checks only: dynamic amounts, selection
/// candidates, and resource availability are runtime concerns.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CostShapeError {
    /// An `All` or `OneOf` set has no branches.
    EmptySet,
    /// A fixed ink or lore amount is negative.
    NegativeAmount,
    /// A selection draws from a zone its payment action cannot pay from.
    InvalidSelectionZone,
    /// Two obligations in one unordered set claim the same payment action.
    DuplicateObligation,
    /// A counter cost does not use an exact quantity.
    NonExactCounterQuantity,
}

impl CostShapeError {
    /// A stable message describing the shape violation.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::EmptySet => "cost set has no branches",
            Self::NegativeAmount => "cost amount is negative",
            Self::InvalidSelectionZone => {
                "cost selection draws from a zone the payment cannot act on"
            }
            Self::DuplicateObligation => "one unordered set claims the same payment action twice",
            Self::NonExactCounterQuantity => "counter cost requires an exact quantity",
        }
    }
}

impl CostExpr {
    /// Validates the declared cost's structure before runtime use.
    ///
    /// Dynamic amounts are not evaluated here; only fixed literals and the
    /// tree shape are checked. Nested `All` nodes are flattened before the
    /// duplicate check, matching the planner's flattening step, while
    /// `OneOf` branches are validated as independent alternatives.
    ///
    /// # Errors
    ///
    /// Returns the first [`CostShapeError`] found, in depth-first order.
    pub fn validate_shape(&self) -> Result<(), CostShapeError> {
        match self {
            CostExpr::None
            | CostExpr::ExertSource
            | CostExpr::Banish(_)
            | CostExpr::BanishSource
            | CostExpr::MoveCards { .. } => Ok(()),
            CostExpr::All(children) | CostExpr::OneOf(children) => {
                if children.is_empty() {
                    return Err(CostShapeError::EmptySet);
                }
                for child in children {
                    child.validate_shape()?;
                }
                if matches!(self, CostExpr::All(_)) {
                    check_duplicate_leaves(children)?;
                }
                Ok(())
            }
            CostExpr::Ink(value) => {
                check_non_negative(value)?;
                // Exerting ink happens to the inkwell, not to cards in play;
                // ink amounts carry no selection to validate.
                Ok(())
            }
            CostExpr::Exert(selection) => check_exert_selection(selection),
            CostExpr::Discard(selection) | CostExpr::DiscardBound { selection, .. } => {
                if selection.query.zone != Zone::Hand {
                    return Err(CostShapeError::InvalidSelectionZone);
                }
                Ok(())
            }
            // A bound banish records last-known characteristics, which only
            // exist for cards that were in play (CR 6.7.7); the plain
            // `Banish` leaf keeps no binding and stays zone-agnostic.
            CostExpr::BanishBound { selection, .. } => check_banish_bound_selection(selection),
            CostExpr::RemoveCounters(counters) => {
                if !matches!(counters.quantity, Quantity::Exactly(_)) {
                    return Err(CostShapeError::NonExactCounterQuantity);
                }
                Ok(())
            }
            CostExpr::LoseLore { amount, .. } => check_non_negative(amount),
        }
    }
}

/// Two obligations claim the same payment action when they are the same
/// identity-claiming leaf. Ink and lore losses are additive quantities, so
/// repeating them is a larger total, not a double-claim.
fn is_identity_claiming(leaf: &CostExpr) -> bool {
    matches!(
        leaf,
        CostExpr::Exert(_)
            | CostExpr::ExertSource
            | CostExpr::Discard(_)
            | CostExpr::DiscardBound { .. }
            | CostExpr::Banish(_)
            | CostExpr::BanishBound { .. }
            | CostExpr::BanishSource
            | CostExpr::MoveCards { .. }
            | CostExpr::RemoveCounters(_)
    )
}

/// Depth-first flattening of nested `All` nodes into `flat`.
fn flatten_all_leaves<'a>(child: &'a CostExpr, flat: &mut Vec<&'a CostExpr>) {
    if let CostExpr::All(nested) = child {
        for inner in nested {
            flatten_all_leaves(inner, flat);
        }
    } else {
        flat.push(child);
    }
}

/// Flattens nested `All` nodes and reports when two flattened leaves claim
/// the same payment action.
fn check_duplicate_leaves(children: &[CostExpr]) -> Result<(), CostShapeError> {
    let mut flat: Vec<&CostExpr> = Vec::new();
    for child in children {
        flatten_all_leaves(child, &mut flat);
    }
    for (index, leaf) in flat.iter().enumerate() {
        if is_identity_claiming(leaf) && flat[..index].contains(leaf) {
            return Err(CostShapeError::DuplicateObligation);
        }
    }
    Ok(())
}

fn check_non_negative(value: &ValueExpr) -> Result<(), CostShapeError> {
    if matches!(value, ValueExpr::Fixed(negative) if *negative < 0) {
        return Err(CostShapeError::NegativeAmount);
    }
    Ok(())
}

fn check_exert_selection(selection: &CardSelection) -> Result<(), CostShapeError> {
    // Exerting as a payment acts on cards in play (CR 1.7.5).
    if selection.query.zone != Zone::Play {
        return Err(CostShapeError::InvalidSelectionZone);
    }
    Ok(())
}

fn check_banish_bound_selection(selection: &CardSelection) -> Result<(), CostShapeError> {
    // The payment records what the cards were just before they left play
    // (CR 6.7.7); only cards banished from play have such a record.
    if selection.query.zone != Zone::Play {
        return Err(CostShapeError::InvalidSelectionZone);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expression::values::{
        CardSelection, Chooser, Distinctness, KindFilter, PlayerRef, Quantity, SelectionVisibility,
    };

    fn selection(zone: Zone) -> CardSelection {
        CardSelection {
            query: crate::expression::values::CardQuery {
                keyword: None,
                zone,
                owner: PlayerRef::You,
                card_type: KindFilter::Any,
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
            },
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }
    }

    #[test]
    fn cost_algebra_composes_all_and_one_of() {
        let ink_then_exert = CostExpr::All(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Exert(Box::new(selection(Zone::Play))),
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

    #[test]
    fn documented_combined_cost_validates() {
        // docs example: ink plus exert plus banish on the same card is legal.
        let cost = CostExpr::All(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Exert(Box::new(selection(Zone::Play))),
            CostExpr::Banish(Box::new(selection(Zone::Play))),
        ]);
        assert_eq!(cost.validate_shape(), Ok(()));
    }

    #[test]
    fn repeated_exert_of_the_same_selection_is_a_duplicate() {
        let cost = CostExpr::All(vec![
            CostExpr::Exert(Box::new(selection(Zone::Play))),
            CostExpr::Exert(Box::new(selection(Zone::Play))),
        ]);
        assert_eq!(cost.validate_shape(), Err(CostShapeError::DuplicateObligation));
    }

    #[test]
    fn repeated_source_exert_is_a_duplicate() {
        assert_eq!(CostExpr::ExertSource.validate_shape(), Ok(()));
        assert_eq!(CostExpr::BanishSource.validate_shape(), Ok(()));
        let cost = CostExpr::All(vec![CostExpr::ExertSource, CostExpr::ExertSource]);
        assert_eq!(cost.validate_shape(), Err(CostShapeError::DuplicateObligation));
        let cost = CostExpr::All(vec![CostExpr::BanishSource, CostExpr::BanishSource]);
        assert_eq!(cost.validate_shape(), Err(CostShapeError::DuplicateObligation));
    }

    #[test]
    fn nested_all_flattens_before_the_duplicate_check() {
        let cost = CostExpr::All(vec![
            CostExpr::All(vec![CostExpr::Exert(Box::new(selection(Zone::Play)))]),
            CostExpr::Exert(Box::new(selection(Zone::Play))),
        ]);
        assert_eq!(cost.validate_shape(), Err(CostShapeError::DuplicateObligation));
    }

    #[test]
    fn additive_quantities_and_distinct_actions_are_not_duplicates() {
        let twice_ink = CostExpr::All(vec![
            CostExpr::Ink(ValueExpr::Fixed(1)),
            CostExpr::Ink(ValueExpr::Fixed(1)),
        ]);
        assert_eq!(twice_ink.validate_shape(), Ok(()));

        // Exert then banish the same card: two actions, one payment each
        // (CR 4.3.2.4).
        let exert_then_banish = CostExpr::All(vec![
            CostExpr::Exert(Box::new(selection(Zone::Play))),
            CostExpr::Banish(Box::new(selection(Zone::Play))),
        ]);
        assert_eq!(exert_then_banish.validate_shape(), Ok(()));
    }

    #[test]
    fn one_of_branches_are_independent_alternatives() {
        let cost = CostExpr::OneOf(vec![
            CostExpr::All(vec![
                CostExpr::Exert(Box::new(selection(Zone::Play))),
                CostExpr::Exert(Box::new(selection(Zone::Play))),
            ]),
            CostExpr::Discard(Box::new(selection(Zone::Hand))),
        ]);
        // The duplicate lives inside one branch; the other branch is a
        // separate alternative and stays legal.
        assert_eq!(
            cost.validate_shape(),
            Err(CostShapeError::DuplicateObligation),
            "duplicates within a branch still fail"
        );

        let same_selection_across_branches = CostExpr::OneOf(vec![
            CostExpr::Exert(Box::new(selection(Zone::Play))),
            CostExpr::Exert(Box::new(selection(Zone::Play))),
        ]);
        assert_eq!(same_selection_across_branches.validate_shape(), Ok(()));
    }

    #[test]
    fn empty_sets_are_rejected() {
        assert_eq!(CostExpr::All(vec![]).validate_shape(), Err(CostShapeError::EmptySet));
        assert_eq!(CostExpr::OneOf(vec![]).validate_shape(), Err(CostShapeError::EmptySet));
    }

    #[test]
    fn negative_fixed_amounts_are_rejected() {
        assert_eq!(
            CostExpr::Ink(ValueExpr::Fixed(-1)).validate_shape(),
            Err(CostShapeError::NegativeAmount)
        );
        assert_eq!(
            CostExpr::LoseLore { player: Chooser::default(), amount: ValueExpr::Fixed(-2) }
                .validate_shape(),
            Err(CostShapeError::NegativeAmount)
        );
    }

    #[test]
    fn exert_and_discard_selections_validate_their_source_zone() {
        assert_eq!(
            CostExpr::Exert(Box::new(selection(Zone::Hand))).validate_shape(),
            Err(CostShapeError::InvalidSelectionZone)
        );
        assert_eq!(
            CostExpr::Discard(Box::new(selection(Zone::Play))).validate_shape(),
            Err(CostShapeError::InvalidSelectionZone)
        );
        assert_eq!(CostExpr::Discard(Box::new(selection(Zone::Hand))).validate_shape(), Ok(()));
    }

    #[test]
    fn banish_bound_selections_validate_their_source_zone() {
        // The binding records last-known characteristics, which only cards
        // banished from play have (CR 6.7.7).
        assert_eq!(
            CostExpr::BanishBound {
                selection: Box::new(selection(Zone::Play)),
                bind: BindingId::new("paid_reckless").expect("valid"),
            }
            .validate_shape(),
            Ok(())
        );
        assert_eq!(
            CostExpr::BanishBound {
                selection: Box::new(selection(Zone::Hand)),
                bind: BindingId::new("paid_reckless").expect("valid"),
            }
            .validate_shape(),
            Err(CostShapeError::InvalidSelectionZone)
        );
    }

    #[test]
    fn repeated_banish_bound_of_the_same_selection_is_a_duplicate() {
        let cost = CostExpr::All(vec![
            CostExpr::BanishBound {
                selection: Box::new(selection(Zone::Play)),
                bind: BindingId::new("paid_reckless").expect("valid"),
            },
            CostExpr::BanishBound {
                selection: Box::new(selection(Zone::Play)),
                bind: BindingId::new("paid_reckless").expect("valid"),
            },
        ]);
        assert_eq!(cost.validate_shape(), Err(CostShapeError::DuplicateObligation));
    }

    #[test]
    fn counter_costs_require_exact_quantities() {
        let up_to = CounterSelection {
            counter: CounterId::new("damage").expect("valid"),
            quantity: Quantity::UpTo(1),
        };
        assert_eq!(
            CostExpr::RemoveCounters(up_to).validate_shape(),
            Err(CostShapeError::NonExactCounterQuantity)
        );
        let exactly = CounterSelection {
            counter: CounterId::new("damage").expect("valid"),
            quantity: Quantity::Exactly(2),
        };
        assert_eq!(CostExpr::RemoveCounters(exactly).validate_shape(), Ok(()));
    }
}
