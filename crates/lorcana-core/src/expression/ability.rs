//! Ability categories: triggered, activated, static, and replacement.
//!
//! Trigger guards, resolution conditions, usage receipts, and alternative
//! triggers are distinct concepts and are modeled as distinct fields.

#![expect(
    clippy::module_name_repetitions,
    reason = "domain types such as `AbilityExpr` intentionally repeat the `ability` module name"
)]

use serde::{Deserialize, Serialize};

use crate::expression::cost::CostExpr;
use crate::expression::effects::{EffectExpr, ModifierCharacteristic, ModifierOperation};
use crate::expression::keyword::KeywordKind;
use crate::expression::values::{
    CardQuery, ConditionExpr, Duration, KindFilter, PlayerRef, Quantity, TriggerExpr, UsagePolicy,
    ValueExpr, Zone,
};

/// A stable local ability ID used by grants and ability references.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AbilityId(String);

impl AbilityId {
    /// Builds an ability ID.
    ///
    /// # Errors
    ///
    /// Returns [`crate::expression::values::InvalidBindingId`] when the
    /// string is not a valid identifier shape.
    pub fn new(id: &str) -> Result<Self, crate::expression::values::InvalidBindingId> {
        crate::expression::values::BindingId::new(id).map(Self::from_binding)
    }

    /// Derives the ability ID from the printed ability name: lowercased,
    /// apostrophes dropped, each run of other non-alphanumeric characters
    /// becomes one underscore, and leading or trailing underscores are
    /// trimmed (`THAT'S NO BLIZZARD` -> `thats_no_blizzard`,
    /// `YOU GOT A PROBLEM?` -> `you_got_a_problem`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::expression::values::InvalidBindingId`] when the
    /// name yields an empty or otherwise invalid identifier.
    pub fn from_name(name: &str) -> Result<Self, crate::expression::values::InvalidBindingId> {
        let mut derived = String::with_capacity(name.len());
        for ch in name.chars() {
            match ch {
                'a'..='z' | '0'..='9' => derived.push(ch),
                'A'..='Z' => derived.push(ch.to_ascii_lowercase()),
                '\u{0027}' | '\u{2019}' => {}
                _ if !derived.ends_with('_') => derived.push('_'),
                _ => {}
            }
        }
        // Printed names end in punctuation (`CLANG!`, `TAKE A BITE...`);
        // a separator at either edge carries no meaning. A name without a
        // single alphanumeric character trims to nothing and is rejected.
        Self::new(derived.trim_matches('_'))
    }

    /// The ability ID as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn from_binding(binding: crate::expression::values::BindingId) -> Self {
        Self(String::from(binding))
    }
}

/// Where an ability came from. Engine-synthesized abilities (such as the
/// Support quest ability) carry their origin so detection never depends on
/// structural equality with a builder's current field set.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbilityOrigin {
    /// The ability is synthesized for a keyword instance.
    Keyword(KeywordKind),
}

/// The ID an ability is addressable by: the explicit `id` when set,
/// otherwise the ID derived from the printed name.
#[must_use]
pub fn effective_ability_id(id: Option<&AbilityId>, name: Option<&str>) -> Option<AbilityId> {
    match id {
        Some(id) => Some(id.clone()),
        None => name.and_then(|name| AbilityId::from_name(name).ok()),
    }
}

/// An ability that waits for its trigger and is queued according to trigger
/// timing.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggeredAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// The printed ability name (for example `LOVING HEART`). The ID is
    /// derived from it unless `id` is set explicitly. Required on every
    /// card-authored ability (validation rejects a missing name); only
    /// engine-synthesized abilities omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The printed rules text for this ability, for display and audit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What causes the ability to trigger.
    pub trigger: TriggerExpr,
    /// Additional independent trigger occurrences owned by the same
    /// ability, for wordings like "when you play this character and
    /// whenever he quests". Each occurrence is its own trigger
    /// opportunity; the usage policy still applies per ability.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<TriggerExpr>,
    /// The engine synthesis that produced this ability, when it was not
    /// authored on a card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<AbilityOrigin>,
    /// The single condition gating the ability, checked according to
    /// [`TriggeredAbility::condition_timing`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionExpr>,
    /// When `condition` is evaluated; irrelevant without a condition.
    #[serde(default)]
    pub condition_timing: ConditionTiming,
    /// Legacy version-1 queue-time condition, superseded by `condition`.
    /// Only `lorcana-cli migrate` reads it; validation rejects it in
    /// version-2 files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<ConditionExpr>,
    /// Legacy version-1 resolution-time condition, superseded by
    /// `condition`; rejected in version-2 files like `guard`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_condition: Option<ConditionExpr>,
    /// What the ability resolves.
    pub effect: EffectExpr,
    /// How often the ability may resolve.
    #[serde(default)]
    pub usage_policy: UsagePolicy,
}

/// When a triggered ability's condition is evaluated.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConditionTiming {
    /// Checked only when the trigger is queued; later changes do not
    /// affect an already-queued ability.
    #[default]
    AtTrigger,
    /// Checked only when the ability resolves; queueing ignores it.
    AtResolution,
    /// Checked at queue time and again at resolution (the CR
    /// intervening-if reading).
    Intervening,
}

impl TriggeredAbility {
    /// Every trigger occurrence: the `trigger` field plus each additional
    /// `triggers` entry.
    #[must_use]
    pub fn trigger_occurrences(&self) -> Vec<&TriggerExpr> {
        let mut all = vec![&self.trigger];
        all.extend(self.triggers.iter());
        all
    }

    /// The condition to evaluate when the trigger is queued, honoring the
    /// timing mode; the legacy `guard` field maps to a trigger-time check.
    #[must_use]
    pub fn queue_condition(&self) -> Option<&ConditionExpr> {
        if let Some(condition) = &self.condition {
            return match self.condition_timing {
                ConditionTiming::AtTrigger | ConditionTiming::Intervening => Some(condition),
                ConditionTiming::AtResolution => None,
            };
        }
        self.guard.as_ref()
    }

    /// The condition to evaluate when the ability resolves; the legacy
    /// `resolution_condition` field maps to a resolution-time check.
    #[must_use]
    pub fn resolve_condition(&self) -> Option<&ConditionExpr> {
        if let Some(condition) = &self.condition {
            return match self.condition_timing {
                ConditionTiming::AtResolution | ConditionTiming::Intervening => Some(condition),
                ConditionTiming::AtTrigger => None,
            };
        }
        self.resolution_condition.as_ref()
    }
}

/// An ability a player activates by paying its cost.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivatedAbility {
    /// Stable local ID for references.
    pub id: AbilityId,
    /// The printed ability name, required on every card-authored ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The printed rules text for this ability, for display and audit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The cost paid before the effect resolves.
    pub cost: CostExpr,
    /// How often the ability may be used.
    #[serde(default)]
    pub usage_policy: UsagePolicy,
    /// What the ability resolves.
    pub effect: EffectExpr,
}

/// What a static modifier applies to. Source-aware targeting is typed so
/// "this character" never degrades into a name query that would match
/// duplicate copies of the source card.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum StaticTarget {
    /// A zone-scanning query, re-evaluated continuously; combined with an
    /// `exclude` reference it encodes wordings such as "your other
    /// characters".
    Query(Box<CardQuery>),
    /// The source object itself, encoding "this character". Two copies of
    /// the same card in play never affect each other through this target.
    Source,
    /// Matches when at least one listed query matches, encoding
    /// disjunctions such as "Prince, Princess, King, or Queen characters"
    /// in a single named static instead of several same-named ones. Each
    /// sub-query stays AND-composed internally — ink, name, and other
    /// filters never OR across the list. An empty list can never match.
    AnyOf(Vec<CardQuery>),
}

/// A game action a prevention static denies. Prevention supersedes rules
/// and effects that allow the action (CR 1.2.2), so the denial is a typed
/// primitive rather than a numeric permission value: any active prevention
/// matching the action and target makes the action illegal.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum Permission {
    /// Questing as a turn action; checked with the other quest limiters at
    /// declaration (CR 4.5.1.2).
    Quest,
    /// Challenging as a turn action; checked with the other challenge
    /// requirements and limiters at declaration (CR 4.6.4.3).
    Challenge,
    /// Readying during the start-of-turn ready step (CR 3.2.1.1).
    Ready,
    /// Exerting to sing a song as the song's alternate cost (CR 5.4.4.2);
    /// distinct from questing because the Singer keyword frames it as the
    /// character's own capability (CR 8.11.1).
    SingSongs,
    /// Choosing a card for an ability or effect (CR 8.15.1); prevents
    /// opponents from selecting your items/cards as choices.
    Choose,
    /// Removing damage from a character (CR 5.2.4); prevents damage
    /// removal from targets.
    RemoveDamage,
    /// Taking challenge damage (CR 4.6.6.1); prevents characters from
    /// taking challenge damage this turn.
    ChallengeDamage,
}

/// A normally-illegal action a generated permission effect makes legal.
/// Prevention denies actions and supersedes other effects (CR 1.2.2);
/// grants relax a specific illegality while they are active, and never
/// flow through the prevention checks.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum PermissionGrant {
    /// The bearer may challenge ready characters, waiving the
    /// exerted-defender requirement (CR 4.6.4.2) for its challenges.
    ChallengeReadyCharacters,
}

/// Which cards a continuous payment reduction applies to.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PaymentReductionTarget {
    /// Cards matching a query, evaluated at cost-quotation time.
    Cards(Box<CardQuery>),
    /// Only the card carrying the static ability.
    ThisCard,
}

/// The continuous modifier a static ability applies.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum StaticModifier {
    /// A numeric characteristic modification, continuously recalculated.
    Characteristic {
        /// Which cards the modifier applies to.
        target: StaticTarget,
        /// Which characteristic or rule changes.
        characteristic: ModifierCharacteristic,
        /// How the amount combines with the current value.
        operation: ModifierOperation,
        /// The continuously recalculated amount.
        amount: Box<ValueExpr>,
    },
    /// A continuous keyword grant. Unlike effect-created
    /// [`crate::expression::effects::EffectExpr::GrantKeyword`] instances it
    /// carries no runtime identity: it exists exactly while its source is in
    /// play and its condition holds, and duplicate copies deduplicate by
    /// keyword kind or stack for valued keywords (CR 8.1.2) at query time.
    GrantKeyword {
        /// Which cards receive the keyword.
        target: StaticTarget,
        /// The granted keyword instance.
        keyword: crate::expression::keyword::Keyword,
    },
    /// A continuous grant of several keywords from one printed ability,
    /// for wordings such as "gains Resist +1 and Ward" that are one
    /// ability, not two. Each listed keyword applies exactly like a
    /// separate [`StaticModifier::GrantKeyword`].
    GrantKeywords {
        /// Which cards receive the keywords.
        target: StaticTarget,
        /// The granted keyword instances, in printed order.
        keywords: Vec<crate::expression::keyword::Keyword>,
    },
    /// A continuous grant of a complete activated ability: bearers may
    /// activate the named ability while the source is in play, its
    /// condition holds, and they match the target. The payload resolves
    /// from the granting card's definition at activation time, so the
    /// bearer set re-evaluates as the board changes without instances.
    /// The referenced ability is a grant payload: an activated ability
    /// with an explicit id and an empty printed name.
    GrantAbility {
        /// Which cards receive the ability.
        target: StaticTarget,
        /// The stable local ability ID of the granted activated ability.
        ability: AbilityId,
    },
    /// A continuous prevention: while the ability applies, matching cards
    /// cannot take the denied action. Like a keyword grant this carries no
    /// runtime identity of its own; it exists exactly while the source is in
    /// play and the condition holds (CR 6.4.2.3).
    Prevent {
        /// Which cards are prevented.
        target: StaticTarget,
        /// The denied action.
        permission: Permission,
    },
    /// A continuous prevention of playing cards: while the ability applies,
    /// the scoped players cannot play cards of the denied kind (CR 1.2.2's
    /// supersession example: "opponents can't play actions"). The static's
    /// own condition carries the "while this character is exerted" part; the
    /// prevention exists exactly while the source is in play and that
    /// condition holds.
    PreventPlay {
        /// Which players cannot play. `You` and `Opponent` resolve from the
        /// static source's controller; the iterated player and binding
        /// owners have no meaning on a static and are rejected.
        players: PlayerRef,
        /// The card kind that cannot be played.
        kind: KindFilter,
    },
    /// A continuous permission grant: matching cards may take the granted
    /// normally-illegal action while the static applies ("while you have no
    /// cards in your hand, this character can challenge ready characters").
    /// Like a continuous prevention this carries no runtime identity: it
    /// exists exactly while the source is in play and the condition holds,
    /// and grants never flow through the prevention checks (CR 1.2.2).
    GrantPermission {
        /// Which cards receive the permission.
        target: StaticTarget,
        /// The granted normally-illegal action.
        grant: PermissionGrant,
    },
    /// Reduces the amount paid to play matching cards. Continuous
    /// non-self-referential reductions evaluate while their source is in
    /// play; `ThisCard` reductions are self-referential and can apply while
    /// the card carrying them is in the non-Play zone from which it is
    /// played (CR 4.3.6). Printed cost never changes.
    PaymentReduction {
        /// Which played cards receive the reduction.
        target: PaymentReductionTarget,
        /// The continuously evaluated reduction amount.
        amount: Box<ValueExpr>,
    },
    /// A continuous singing-cost modification: matching characters count as
    /// having their singing cost changed by the amount, on top of the
    /// Singer keyword or printed ink cost the singing cost otherwise reads
    /// ("characters count as having +2 cost to sing songs while here", CR
    /// 5.4.4.2). The total never drops below zero. Like every continuous
    /// static this carries no runtime identity: it exists exactly while the
    /// source is in play and the condition holds.
    SingingCost {
        /// Which characters the modification applies to. Singing is a
        /// character action, so the target is character-shaped.
        target: StaticTarget,
        /// The continuously evaluated cost modification; signed, so a
        /// reduction encodes as a negative amount.
        amount: Box<ValueExpr>,
    },
    /// Permits additional normal ink actions each turn. Direct effect
    /// movement into the inkwell is separate and never consumes this
    /// allowance (CR 4.2, CR 7.5.2).
    AdditionalInk {
        /// Which player receives the additional allowance.
        player: PlayerRef,
        /// How many additional normal ink actions are permitted each turn.
        amount: u32,
    },
    /// A continuous hand-wide inkable grant: every card in the scoped
    /// player's hand counts as having the inkable property ("all cards in
    /// your hand count as having ◉"), so the ink turn action accepts cards
    /// whose printed definition is not inkable (CR 4.2.2). Only the ink
    /// action consults it; effect-driven inkwell placement has no inkable
    /// requirement, and a card that is already inkable is unchanged.
    HandInkable {
        /// Which player's hand counts as inkable. `You` and `Opponent`
        /// resolve from the static source's controller; the iterated player
        /// and binding owners have no meaning on a static and are rejected.
        player: PlayerRef,
    },
    /// A continuous challenge restriction evaluated against the declared
    /// challenger/defender pair (CR 4.6.4.3). This is relational rather
    /// than a property of either object alone: “cost 3 or less can't
    /// challenge this character” depends on both the challenger and the
    /// protected defender.
    PreventChallenge {
        /// Which challengers are prevented.
        challenger: Box<CardQuery>,
        /// Which defenders are protected.
        protected: StaticTarget,
    },
    /// Marks the character to enter play exerted. This is an entry state
    /// the play paths apply when the marked card enters play (CR 4.3.3,
    /// the same enter-play state as Bodyguard's optional exerted entry),
    /// not a continuous modifier: while the card is in play the marker
    /// reads as nothing. Only characters can carry it.
    EntersPlayExerted,
}

/// An ability that applies while its condition holds, recalculated from
/// current state.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// The printed ability name, required on every card-authored ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The printed rules text for this ability, for display and audit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// When the ability applies; always when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ConditionExpr>,
    /// How long the ability applies.
    pub duration: Duration,
    /// The continuous modifier it applies.
    pub modifier: StaticModifier,
}

/// An ability that rewrites proposed events before they occur; it can never
/// be implemented as a post-event undo.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementAbility {
    /// Stable local ID for grants and references, when the ability is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<AbilityId>,
    /// The printed ability name, required on every card-authored ability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The printed rules text for this ability, for display and audit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The proposed events this replacement may rewrite.
    pub applies_to: ConditionExpr,
    /// The rewriting clause.
    pub effect: EffectExpr,
    /// How long the replacement exists.
    pub duration: Duration,
}

/// One of the four ability categories, each with its own timing and
/// application behavior.
/// The kind of ability an unencoded placeholder stands in for.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum UnencodedAbilityKind {
    /// A triggered ability.
    Triggered,
    /// An activated ability.
    Activated,
    /// A static ability.
    Static,
    /// A replacement ability.
    Replacement,
}

/// The printed rules text for one ability, for display and audit.
///
/// Reminder text for keywords is generated from the typed keyword data
/// instead of being stored.
pub trait AbilityText {
    /// The stored per-ability text, if any.
    fn stored_text(&self) -> Option<&str>;
}

impl AbilityText for TriggeredAbility {
    fn stored_text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

impl AbilityText for ActivatedAbility {
    fn stored_text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

impl AbilityText for StaticAbility {
    fn stored_text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

impl AbilityText for ReplacementAbility {
    fn stored_text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

/// Generates the reminder sentence for a keyword instance from its typed
/// parameters, matching the current official template wording. The card
/// name completes same-name Shift wording ("one of your characters named
/// Aladdin").
#[must_use]
pub fn keyword_reminder_text(keyword: &crate::expression::Keyword, card_name: &str) -> String {
    use crate::expression::Keyword;
    match keyword {
        Keyword::Evasive => {
            "Evasive (Only characters with Evasive can challenge this character.)".to_owned()
        }
        Keyword::Rush => {
            "Rush (This character can challenge the turn they're played.)".to_owned()
        }
        Keyword::Bodyguard => {
            "Bodyguard (This character may enter play exerted. An opposing character who challenges one of your characters must choose one with Bodyguard if able.)".to_owned()
        }
        Keyword::Reckless => {
            "Reckless (This character can't quest and must challenge each turn if able.)"
                .to_owned()
        }
        Keyword::Support => {
            "Support (Whenever this character quests, you may add their {S} to another chosen character's {S} this turn.)".to_owned()
        }
        Keyword::Ward => {
            "Ward (Opponents can't choose this character except to challenge.)".to_owned()
        }
        Keyword::SingTogether(amount) => format!("Sing Together {amount} (Any number of your or your teammates' characters with total cost {amount} or more may {{E}} to sing this song for free.)"),
        Keyword::Vanish => {
            "Vanish (When an opponent chooses this character for an action effect, banish them.)".to_owned()
        }
        Keyword::Alert => "Alert (This character can challenge as if they had Evasive.)".to_owned(),
        Keyword::Adventurous => {
            "Adventurous (This character can't challenge and must quest each turn if able.)"
                .to_owned()
        }
        Keyword::Challenger(amount) => {
            format!("Challenger +{amount} (While challenging, this character gets +{amount} {{S}}.)")
        }
        Keyword::Resist(amount) => {
            format!("Resist +{amount} (Damage dealt to this character is reduced by {amount}.)")
        }
        Keyword::Singer(amount) => {
            format!("Singer {amount} (This character counts as cost {amount} to sing songs.)")
        }
        Keyword::Shift { cost, target_requirement } => {
            let target = match target_requirement {
                crate::expression::cost::ShiftTargetRequirement::SameName => {
                    format!(" named {card_name}")
                }
                crate::expression::cost::ShiftTargetRequirement::Named(names) => {
                    format!(" named {}", names.join(" or "))
                }
                crate::expression::cost::ShiftTargetRequirement::Classification(
                    classification,
                ) => {
                    format!(" that has the {} classification", classification.as_str())
                }
                crate::expression::cost::ShiftTargetRequirement::Any => String::new(),
            };
            let Some((label, payment)) = shift_cost_phrases(cost) else {
                return format!("Shift <unsupported cost {cost:?}>");
            };
            format!(
                "{label} ({payment} to play this on top of one of your characters{target}.)"
            )
        }
    }
}

/// The printed keyword label and payment clause of a typed Shift cost, or
/// `None` when the cost carries wording this generator cannot reproduce.
/// Returning `None` makes the generated reminder visibly unsupported rather
/// than silently printing a wrong cost.
fn shift_cost_phrases(cost: &CostExpr) -> Option<(String, String)> {
    match cost {
        CostExpr::Ink(ValueExpr::Fixed(amount)) => {
            Some((format!("Shift {amount}"), format!("You may pay {amount} {{I}}")))
        }
        CostExpr::Discard(selection) | CostExpr::DiscardBound { selection, .. } => {
            let expected = CardQuery::new(Zone::Hand, PlayerRef::You, selection.query.card_type);
            if selection.query != expected {
                return None;
            }
            let Quantity::Exactly(count) = selection.quantity else { return None };
            if count == 0 {
                return None;
            }
            let phrase = discard_phrase(count, selection.query.card_type);
            Some((format!("Shift: Discard {phrase}"), format!("You may discard {phrase}")))
        }
        CostExpr::RemoveCounters(counters) if counters.counter.as_str() == "ink_drop" => {
            let Quantity::Exactly(count) = counters.quantity else { return None };
            if count == 0 {
                return None;
            }
            Some((
                format!("Shift Remove {count} ink drops"),
                format!("You may remove {count} ink drops"),
            ))
        }
        _ => None,
    }
}

/// The printed noun phrase of a discard cost: `"a song card"`,
/// `"an action card"`, `"2 cards"`, and so on.
fn discard_phrase(count: u32, card_type: KindFilter) -> String {
    let kind = match card_type {
        KindFilter::Any => None,
        KindFilter::Character => Some("character"),
        KindFilter::Action => Some("action"),
        KindFilter::Song => Some("song"),
        KindFilter::Item => Some("item"),
        KindFilter::Location => Some("location"),
    };
    if count == 1 {
        return match kind {
            None => "a card".to_owned(),
            Some(kind @ ("action" | "item")) => format!("an {kind} card"),
            Some(kind) => format!("a {kind} card"),
        };
    }
    match kind {
        None => format!("{count} cards"),
        Some(kind) => format!("{count} {kind} cards"),
    }
}

/// Generates the singing reminder sentence printed on every song, from the
/// song's cost.
#[must_use]
pub fn song_reminder_text(cost: u8) -> String {
    format!("(A character with cost {cost} or more can {{E}} to sing this song for free.)")
}

#[cfg(test)]
mod ability_text_tests {
    use super::keyword_reminder_text;
    use crate::expression::cost::{CostExpr, ShiftTargetRequirement};
    use crate::expression::keyword::Keyword;
    use crate::expression::values::ValueExpr;
    use crate::schema::Classification;

    #[test]
    fn reminder_text_follows_the_typed_keyword() {
        assert!(keyword_reminder_text(&Keyword::Evasive, "Goofy").contains("Evasive"));
        assert!(keyword_reminder_text(&Keyword::Ward, "Goofy").contains("Opponents"));
        assert_eq!(
            keyword_reminder_text(&Keyword::Challenger(2), "Goofy"),
            "Challenger +2 (While challenging, this character gets +2 {S}.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::Resist(1), "Kronk"),
            "Resist +1 (Damage dealt to this character is reduced by 1.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::Singer(5), "Goofy"),
            "Singer 5 (This character counts as cost 5 to sing songs.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::SingTogether(9), "Song"),
            "Sing Together 9 (Any number of your or your teammates' characters with total cost 9 or more may {E} to sing this song for free.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::Vanish, "Mouse"),
            "Vanish (When an opponent chooses this character for an action effect, banish them.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::Alert, "Mouse"),
            "Alert (This character can challenge as if they had Evasive.)"
        );
        assert_eq!(
            keyword_reminder_text(&Keyword::Adventurous, "Mouse"),
            "Adventurous (This character can't challenge and must quest each turn if able.)"
        );
        let shift = keyword_reminder_text(
            &Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(3))),
                target_requirement: ShiftTargetRequirement::SameName,
            },
            "Jasmine",
        );
        assert_eq!(
            shift,
            "Shift 3 (You may pay 3 {I} to play this on top of one of your characters named Jasmine.)"
        );
        let classification_shift = keyword_reminder_text(
            &Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(3))),
                target_requirement: ShiftTargetRequirement::Classification(
                    Classification::from_unchecked("Fairy".to_owned()),
                ),
            },
            "Tinker Bell",
        );
        assert_eq!(
            classification_shift,
            "Shift 3 (You may pay 3 {I} to play this on top of one of your characters that has \
             the Fairy classification.)"
        );
    }

    #[test]
    fn shift_reminder_text_renders_alternative_costs_and_named_targets() {
        use crate::expression::values::{
            CardQuery, CardSelection, Chooser, Distinctness, KindFilter, PlayerRef, Quantity,
            SelectionVisibility, Zone,
        };

        let discard = |kind: KindFilter, count: u32| {
            CostExpr::Discard(Box::new(CardSelection {
                query: CardQuery::new(Zone::Hand, PlayerRef::You, kind),
                quantity: Quantity::Exactly(count),
                chooser: Chooser::Controller,
                visibility: SelectionVisibility::Public,
                distinct_by: Distinctness::CardInstance,
            }))
        };
        let ink_drop = CostExpr::RemoveCounters(crate::expression::cost::CounterSelection {
            counter: crate::expression::cost::CounterId::new("ink_drop").expect("valid id"),
            quantity: Quantity::Exactly(2),
        });
        let cases = [
            (
                KindFilter::Song,
                1,
                "Shift: Discard a song card (You may discard a song card to play this on top of \
                 one of your characters named Ursula.)",
            ),
            (
                KindFilter::Action,
                1,
                "Shift: Discard an action card (You may discard an action card to play this on \
                 top of one of your characters named Diablo.)",
            ),
            (
                KindFilter::Item,
                1,
                "Shift: Discard an item card (You may discard an item card to play this on top \
                 of one of your characters named Olaf.)",
            ),
            (
                KindFilter::Character,
                1,
                "Shift: Discard a character card (You may discard a character card to play this \
                 on top of one of your characters named Li Shang.)",
            ),
            (
                KindFilter::Location,
                1,
                "Shift: Discard a location card (You may discard a location card to play this \
                 on top of one of your characters named Aladdin.)",
            ),
            (
                KindFilter::Any,
                2,
                "Shift: Discard 2 cards (You may discard 2 cards to play this on top of one of \
                 your characters named Flotsam or Jetsam.)",
            ),
        ];
        for (kind, count, expected) in cases {
            let target = if count == 2 {
                ShiftTargetRequirement::Named(vec!["Flotsam".to_owned(), "Jetsam".to_owned()])
            } else {
                ShiftTargetRequirement::SameName
            };
            let name = match kind {
                KindFilter::Song => "Ursula",
                KindFilter::Action => "Diablo",
                KindFilter::Item => "Olaf",
                KindFilter::Character => "Li Shang",
                KindFilter::Location => "Aladdin",
                KindFilter::Any => "Flotsam & Jetsam",
            };
            let actual = keyword_reminder_text(
                &Keyword::Shift {
                    cost: Box::new(discard(kind, count)),
                    target_requirement: target,
                },
                name,
            );
            assert_eq!(actual, expected);
        }
        assert_eq!(
            keyword_reminder_text(
                &Keyword::Shift {
                    cost: Box::new(ink_drop),
                    target_requirement: ShiftTargetRequirement::SameName,
                },
                "Baymax",
            ),
            "Shift Remove 2 ink drops (You may remove 2 ink drops to play this on top of one \
             of your characters named Baymax.)"
        );
        assert!(keyword_reminder_text(
            &Keyword::Shift {
                cost: Box::new(CostExpr::None),
                target_requirement: ShiftTargetRequirement::SameName,
            },
            "Baymax",
        )
        .contains("unsupported cost"));
    }

    #[test]
    fn song_reminder_text_follows_the_cost() {
        assert_eq!(
            super::song_reminder_text(7),
            "(A character with cost 7 or more can {E} to sing this song for free.)"
        );
    }
}

/// The ability categories a card can carry.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum AbilityExpr {
    /// Waits for its trigger.
    Triggered(Box<TriggeredAbility>),
    /// Activated by paying its cost.
    Activated(Box<ActivatedAbility>),
    /// Applies continuously while its condition holds.
    Static(Box<StaticAbility>),
    /// Rewrites proposed events before they occur.
    Replacement(Box<ReplacementAbility>),
    /// A placeholder for an ability the research source names but whose
    /// behavior is not encoded yet. A missing ability is data the loader,
    /// validator, and engine can all see instead of an absence.
    Unencoded {
        /// The printed ability name.
        name: String,
        /// Which kind of ability the source declares.
        kind: UnencodedAbilityKind,
        /// The printed rules text, for review.
        text: String,
    },
}

impl AbilityExpr {
    /// The printed name, for every ability kind including placeholders.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Triggered(ability) => ability.name.as_deref(),
            Self::Activated(ability) => ability.name.as_deref(),
            Self::Static(ability) => ability.name.as_deref(),
            Self::Replacement(ability) => ability.name.as_deref(),
            Self::Unencoded { name, .. } => Some(name),
        }
    }

    /// The stored printed rules text, for every ability kind.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Triggered(ability) => ability.stored_text(),
            Self::Activated(ability) => ability.stored_text(),
            Self::Static(ability) => ability.stored_text(),
            Self::Replacement(ability) => ability.stored_text(),
            Self::Unencoded { text, .. } => Some(text),
        }
    }

    /// The ability's printed line: its name followed by its rules text.
    #[must_use]
    pub fn printed_line(&self) -> Option<String> {
        match (self.name(), self.text()) {
            (Some(name), Some(text)) if !text.is_empty() => Some(format!("{name} {text}")),
            (Some(name), _) => Some(name.to_owned()),
            (None, Some(text)) => Some(text.to_owned()),
            (None, None) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ability_ids_derive_from_names_dropping_apostrophes() {
        // The six explicit ids the corpus already carries keep deriving to
        // themselves, so the migration can drop them.
        let cases = [
            ("Adoring Fans", "adoring_fans"),
            ("Rousing Speech", "rousing_speech"),
            ("Lead by Example", "lead_by_example"),
            ("Durable", "durable"),
            ("Here Comes the Smolder", "here_comes_the_smolder"),
            ("That's No Blizzard", "thats_no_blizzard"),
            ("You Got a Problem", "you_got_a_problem"),
            ("YOU GOT A PROBLEM?", "you_got_a_problem"),
            ("TAKE A BITE...", "take_a_bite"),
            ("SKIP THE DRAMA, STAY WITH MAMA", "skip_the_drama_stay_with_mama"),
            ("I'M LATE!", "im_late"),
        ];
        for (name, expected) in cases {
            assert_eq!(
                AbilityId::from_name(name).expect("derives").as_str(),
                expected,
                "for {name:?}"
            );
        }
        assert!(AbilityId::from_name("???").is_err(), "no usable characters");
    }

    #[test]
    fn usage_policy_defaults_to_unlimited() {
        assert_eq!(UsagePolicy::default(), UsagePolicy::Unlimited);
    }

    #[test]
    fn ability_ids_share_identifier_validation() {
        assert!(AbilityId::new("gleam_and_glow").is_ok());
        assert!(AbilityId::new("Gleam").is_err());
    }
}
