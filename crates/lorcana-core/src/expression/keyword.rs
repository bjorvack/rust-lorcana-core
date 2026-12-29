//! Typed keyword instances.
//!
//! Keywords are typed instances with parameters, never strings. Set 1
//! carries nine of these; Set 2 adds Resist; later keywords are additive
//! variants. Non-`+N` keywords do not stack: when a duplicate applies, the
//! longer-duration instance wins.

use serde::{Deserialize, Serialize};

use crate::expression::ability::{AbilityOrigin, ConditionTiming, TriggeredAbility};
use crate::expression::cost::{CostExpr, ShiftTargetRequirement};
use crate::expression::effects::{
    EffectExpr, ModifierCharacteristic, ModifierOperation, ObjectRef, ValueTiming,
};
use crate::expression::values::{
    BindingId, CardQuery, CardSelection, Characteristic, Chooser, Distinctness, Duration,
    InvalidBindingId, KindFilter, PlayerRef, Quantity, ReferenceExpr, SelectionVisibility,
    TriggerExpr, UsagePolicy, ValueExpr, Zone,
};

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
    /// Damage that would be dealt to this character is reduced by the
    /// valued amount (CR 8.8.1). Damage put or moved onto the character
    /// is unaffected (CR 8.8.3).
    Resist(i32),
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
    /// Your opponents can't choose this card when resolving an effect.
    Ward,
    /// Any number of your or your teammates' characters with total cost at
    /// least the valued amount may exert to sing this song for free. The
    /// engine does not yet implement the multi-character payment.
    SingTogether(u32),
    /// When an opponent chooses this character for an action effect, banish
    /// it. The engine does not yet implement the trigger.
    Vanish,
    /// This character can challenge as if it had Evasive. The engine does not
    /// yet implement the challenge-eligibility override.
    Alert,
    /// This character can't challenge and must quest each turn if able. The
    /// engine does not yet implement the restriction.
    Adventurous,
}

/// The keyword family of an instance, ignoring parameters.
///
/// Duplicate grants of a non-valued keyword deduplicate by this identity
/// (CR 8.1.2); valued keywords such as Challenger keep every instance.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum KeywordKind {
    /// See [`Keyword::Bodyguard`].
    Bodyguard,
    /// See [`Keyword::Challenger`].
    Challenger,
    /// See [`Keyword::Evasive`].
    Evasive,
    /// See [`Keyword::Reckless`].
    Reckless,
    /// See [`Keyword::Rush`].
    Rush,
    /// See [`Keyword::Resist`].
    Resist,
    /// See [`Keyword::Shift`].
    Shift,
    /// See [`Keyword::Singer`].
    Singer,
    /// See [`Keyword::Support`].
    Support,
    /// See [`Keyword::Ward`].
    Ward,
    /// See [`Keyword::SingTogether`].
    SingTogether,
    /// See [`Keyword::Vanish`].
    Vanish,
    /// See [`Keyword::Alert`].
    Alert,
    /// See [`Keyword::Adventurous`].
    Adventurous,
}

impl KeywordKind {
    /// Every keyword family, for snapshots that must preserve the complete
    /// effective keyword set before an object leaves play.
    pub const ALL: [Self; 14] = [
        Self::Bodyguard,
        Self::Challenger,
        Self::Evasive,
        Self::Reckless,
        Self::Rush,
        Self::Resist,
        Self::Shift,
        Self::Singer,
        Self::Support,
        Self::Ward,
        Self::SingTogether,
        Self::Vanish,
        Self::Alert,
        Self::Adventurous,
    ];
}

impl Keyword {
    /// The keyword's family, ignoring parameters such as Challenger's bonus
    /// or Shift's cost.
    #[must_use]
    pub const fn kind(&self) -> KeywordKind {
        match self {
            Self::Bodyguard => KeywordKind::Bodyguard,
            Self::Challenger(_) => KeywordKind::Challenger,
            Self::Evasive => KeywordKind::Evasive,
            Self::Reckless => KeywordKind::Reckless,
            Self::Rush => KeywordKind::Rush,
            Self::Resist(_) => KeywordKind::Resist,
            Self::Shift { .. } => KeywordKind::Shift,
            Self::Singer(_) => KeywordKind::Singer,
            Self::Support => KeywordKind::Support,
            Self::Ward => KeywordKind::Ward,
            Self::SingTogether(_) => KeywordKind::SingTogether,
            Self::Vanish => KeywordKind::Vanish,
            Self::Alert => KeywordKind::Alert,
            Self::Adventurous => KeywordKind::Adventurous,
        }
    }

    /// Whether duplicate instances each apply separately. Only `+N`-style
    /// keywords stack; every other duplicate grant is deduplicated (CR 8.1.2).
    #[must_use]
    pub const fn is_valued(&self) -> bool {
        matches!(self, Self::Challenger(_) | Self::Resist(_))
    }
}

/// The triggered ability [`Keyword::Support`] represents (CR 8.13.1):
/// whenever this character quests, its controller may add this character's
/// current strength to another chosen character's strength this turn.
///
/// # Errors
///
/// Returns [`InvalidBindingId`] when the internal binding name is invalid,
/// which cannot happen for the constant this builder uses; the fallible
/// constructor keeps the builder total without panicking.
pub fn support_triggered_ability() -> Result<TriggeredAbility, InvalidBindingId> {
    Ok(TriggeredAbility {
        id: None,
        name: None,
        text: None,
        trigger: TriggerExpr::CharacterQuested {
            card: Some(Box::new(ReferenceExpr::ThisCard)),
            player: None,
        },
        triggers: Vec::new(),
        origin: Some(AbilityOrigin::Keyword(KeywordKind::Support)),
        condition: None,
        condition_timing: ConditionTiming::AtTrigger,
        guard: None,
        resolution_condition: None,
        effect: support_quest_effect()?,
        usage_policy: UsagePolicy::Unlimited,
    })
}

/// Whether `triggered` is the engine-synthesized Support ability, used to
/// replace a still-live quest carrier so each quest queues exactly one
/// Support trigger (CR 8.13.1). Detection reads the explicit origin marker
/// so it survives any field the ability type gains or loses.
#[must_use]
pub fn is_support_trigger(triggered: &TriggeredAbility) -> bool {
    matches!(triggered.origin, Some(AbilityOrigin::Keyword(KeywordKind::Support)))
}

/// The Support resolution: optionally choose another character and add the
/// questing character's strength to it for the rest of the turn. The amount
/// is evaluated once at resolution and stored (CR 8.13.1).
fn support_quest_effect() -> Result<EffectExpr, InvalidBindingId> {
    let supported = BindingId::new("supported")?;
    Ok(EffectExpr::Optional {
        effect: Box::new(EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(CardSelection {
                    query: CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        // "another chosen character" (CR 8.13.1): the pool
                        // is every character in play, any controller.
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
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
                        exclude: Some(Box::new(ReferenceExpr::Source)),
                        at_location: None,
                        dynamic_cost: None,
                    },
                    quantity: Quantity::Exactly(1),
                    chooser: Chooser::Controller,
                    visibility: SelectionVisibility::Public,
                    distinct_by: Distinctness::CardInstance,
                }),
                bind: supported.clone(),
            },
            // Publishing the choice as a CardChosen event lets
            // "is chosen for Support" abilities watch it (CR 8.13.1);
            // the supporter object is the event's source.
            EffectExpr::RecordChosen { cards: supported.clone() },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(supported),
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Strength,
                    of: Box::new(ReferenceExpr::Source),
                })),
                operation: ModifierOperation::Add,
                duration: Duration::ThisTurn,
                unless: None,
            },
        ])),
        bind_outcome: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_set_keywords_have_kinds_and_do_not_stack() {
        assert_eq!(Keyword::SingTogether(6).kind(), KeywordKind::SingTogether);
        assert_eq!(Keyword::Vanish.kind(), KeywordKind::Vanish);
        assert!(!Keyword::SingTogether(6).is_valued());
        assert!(!Keyword::Vanish.is_valued());
        assert!(KeywordKind::ALL.contains(&KeywordKind::SingTogether));
        assert!(KeywordKind::ALL.contains(&KeywordKind::Vanish));
    }

    #[test]
    fn support_detection_reads_the_origin_marker_not_the_field_set() {
        let synthesized = support_triggered_ability().expect("support ability");
        assert!(is_support_trigger(&synthesized));

        // The marker survives any field the ability type gains: a Support
        // ability with a condition is still the synthesized Support
        // ability, unlike the old structural equality.
        let mut conditioned = support_triggered_ability().expect("support ability");
        conditioned.condition = Some(crate::expression::values::ConditionExpr::Predicate(
            crate::expression::values::Predicate::ControllerIsActive,
        ));
        assert!(is_support_trigger(&conditioned));

        // An authored quest trigger without the marker is never Support.
        let authored = TriggeredAbility { origin: None, ..synthesized };
        assert!(!is_support_trigger(&authored));
    }

    #[test]
    fn shift_keyword_carries_cost_and_target_requirement() {
        let shift = Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
            target_requirement: ShiftTargetRequirement::SameName,
        };
        assert!(matches!(shift, Keyword::Shift { .. }));
        assert_ne!(shift, Keyword::Rush);
    }

    #[test]
    fn keyword_kinds_identify_the_family_and_valued_keywords_stack() {
        let shift = Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
            target_requirement: ShiftTargetRequirement::SameName,
        };
        assert_eq!(Keyword::Bodyguard.kind(), KeywordKind::Bodyguard);
        assert_eq!(shift.kind(), KeywordKind::Shift);
        assert_eq!(Keyword::Challenger(2).kind(), KeywordKind::Challenger);
        assert_eq!(Keyword::Resist(2).kind(), KeywordKind::Resist);
        assert_ne!(Keyword::Evasive.kind(), KeywordKind::Ward);

        assert!(Keyword::Challenger(2).is_valued());
        assert!(Keyword::Resist(1).is_valued(), "Resist is a +N keyword (CR 8.8.1)");
        assert!(!shift.is_valued());
        assert!(!Keyword::Singer(3).is_valued());
    }
}
