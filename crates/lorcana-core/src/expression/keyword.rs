//! Typed keyword instances.
//!
//! Keywords are typed instances with parameters, never strings. Set 1
//! carries these nine; later keywords are additive variants. Non-`+N`
//! keywords do not stack: when a duplicate applies, the longer-duration
//! instance wins.

use serde::{Deserialize, Serialize};

use crate::expression::cost::{CostExpr, ShiftTargetRequirement};

/// A keyword instance as configured on a card definition.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Keyword {
    /// This character can be challenged while ready and exerted.
    Bodyguard,
    /// Gains the valued bonus strength while challenging.
    Challenger(i32),
    /// Only characters with Evasive can challenge this character.
    Evasive,
    /// This character cannot quest.
    Reckless,
    /// This character can challenge the turn it is played.
    Rush,
    /// Play this character onto an existing one; the cost and target
    /// requirement ride on the instance.
    Shift {
        /// The Shift cost, which need not be ink.
        cost: Box<CostExpr>,
        /// What the target must satisfy.
        target_requirement: ShiftTargetRequirement,
    },
    /// This character can sing songs costing up to the valued number.
    Singer(u32),
    /// When this character quests, add its strength to another character.
    Support,
    /// Opponents must pay an additional cost to target this character.
    Ward,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_keyword_carries_cost_and_target_requirement() {
        let shift = Keyword::Shift {
            cost: Box::new(CostExpr::Ink(crate::expression::values::ValueExpr::Fixed(2))),
            target_requirement: ShiftTargetRequirement::SameName,
        };
        assert!(matches!(shift, Keyword::Shift { .. }));
        assert_ne!(shift, Keyword::Rush);
    }
}
