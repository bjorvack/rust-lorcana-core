//! Exact template matching for unencoded ability placeholders.
//!
//! The applier-grade half of [`crate::draft`]: a placeholder's printed text
//! either decomposes completely into a trigger prefix plus effect or static
//! clauses that all match a pattern, or the template refuses. Refusal is the
//! default outcome — a partial match never produces an ability, because a
//! written partial encoding would silently drop printed behavior. Every
//! shape here is pinned to the committed set 1 and 2 hand encodings by the
//! oracle tests in [`crate::draft_apply`]; wordings the committed corpus
//! encodes with bindings or recorded interpretations simply refuse and stay
//! placeholders for hand rounds.

use lorcana_core::expression::{
    AbilityExpr, AbilityId, ActivatedAbility, AtLocationFilter, BanishedCardFilter,
    BanishedCardSource, CardQuery, ChallengeDeclarationParticipation, ChallengeParticipation,
    ChallengeRole, Characteristic, ComparisonOp, ConditionExpr, ConditionTiming, CostExpr,
    CountSource, Duration, EffectExpr, EventQuery, HereSubject, KindFilter, NameFilter,
    NameMatchMode, PaymentAmountBound, PaymentKind, PaymentReductionTarget, PlayOptionFilter,
    PlayedCardFilter, PlayedCardSource, PlayerRef, Predicate, PrintedCostFilter, ReferenceExpr,
    StateFilter, StaticAbility, StaticModifier, StaticTarget, TriggerExpr, TriggeredAbility,
    UnencodedAbilityKind, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::Classification;

use crate::draft::{
    after_any_word, classification_at, clauses, find_ci, is_reminder_clause, keyword_at_with_rest,
    signed_stat, strip_ci, strip_prefix_word, strip_suffix_ci, strip_word,
};

/// A fully parsed trigger prefix: the typed trigger occurrences, their
/// condition, when it is evaluated, and the effect text after the prefix.
struct ParsedTrigger {
    trigger: TriggerExpr,
    extra: Vec<TriggerExpr>,
    condition: Option<ConditionExpr>,
    condition_timing: ConditionTiming,
    usage_policy: UsagePolicy,
    rest: String,
}

/// The exact typed ability a placeholder drafts as, when its whole printed
/// text matches the templates: a complete triggered or static ability.
/// Activated and replacement placeholders refuse — an activation cost or a
/// replacement scope is never inferable from printed text alone.
pub(crate) fn exact_ability(
    name: &str,
    kind: UnencodedAbilityKind,
    text: &str,
) -> Option<AbilityExpr> {
    // A placeholder without a printed name is a grant payload the corpus
    // references by explicit id — never templated.
    if name.trim().is_empty() {
        return None;
    }
    match kind {
        UnencodedAbilityKind::Triggered => exact_triggered(name, text),
        UnencodedAbilityKind::Static => exact_static(name, text),
        UnencodedAbilityKind::Activated => exact_activated(name, text),
        UnencodedAbilityKind::Replacement => None,
    }
}

/// The activated ability a placeholder drafts as: the printed activation
/// cost prefix plus an effect whose every clause matches. The ability id
/// derives from the printed name, mirroring the hand encodings.
fn exact_activated(name: &str, text: &str) -> Option<AbilityExpr> {
    if name.trim().is_empty() {
        return None;
    }
    let collapsed = collapse(text);
    let (cost, effect_text) = parse_activation_cost(&collapsed)?;
    let effect = strict_effect(effect_text)?;
    let id = AbilityId::from_name(name).ok()?;
    Some(AbilityExpr::Activated(Box::new(ActivatedAbility {
        id,
        name: Some(name.to_owned()),
        text: Some(text.to_owned()),
        cost,
        usage_policy: UsagePolicy::default(),
        effect,
    })))
}

/// The printed activation cost: `{E} —`, `{E}, N {I} —`, `N {I} —`, or a
/// source banishment ("Banish this item"), in any of those combinations,
/// followed by the effect text. A single obligation stays bare
/// (`ExertSource`, `Ink`, `BanishSource`); two or more compose under `All`,
/// the committed corpus's shape.
fn parse_activation_cost(text: &str) -> Option<(CostExpr, &str)> {
    let dash = text.find('—')?;
    let (prefix, rest) = (&text[..dash], &text[dash + '—'.len_utf8()..]);
    let mut parts: Vec<CostExpr> = Vec::new();
    let mut cursor = prefix.trim();
    if let Some(after) = strip_ci(cursor, "{e}") {
        parts.push(CostExpr::ExertSource);
        cursor = after.trim_start();
        cursor = strip_ci(cursor, ",").map_or(cursor, str::trim_start);
    }
    let digits_end = cursor.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(cursor.len());
    if digits_end > 0 {
        let count: u32 = cursor[..digits_end].parse().ok()?;
        let after = cursor[digits_end..].trim_start();
        if strip_ci(after, "{i}").is_some() {
            parts.push(CostExpr::Ink(ValueExpr::Fixed(i32::try_from(count).ok()?)));
            cursor = strip_ci(after, "{i}").map_or(after, str::trim_start);
        }
    }
    // "Banish this item"/"Banish this character": the source banishes
    // itself as part of the activation cost (the committed
    // cleansing-rainwater/the-plank shape), an obligation beside the ink
    // or exert parts above. A comma-separated obligation may still carry
    // its separator, which the arm's match must look past.
    let cursor_trimmed = cursor.trim_start();
    let cursor_uncomma = strip_ci(cursor_trimmed, ",").map_or(cursor_trimmed, str::trim_start);
    if let Some(after) = strip_ci(cursor_uncomma, "banish this item")
        .or_else(|| strip_ci(cursor_uncomma, "banish this character"))
    {
        parts.push(CostExpr::BanishSource);
        cursor = after.trim_start();
        cursor = strip_ci(cursor, ",").map_or(cursor, str::trim_start);
    }
    if cursor.trim().is_empty() && !parts.is_empty() {
        let cost = match parts.as_slice() {
            [one] => one.clone(),
            _ => CostExpr::All(parts),
        };
        let rest = rest.trim_start();
        return Some((cost, rest));
    }
    None
}

/// The exact effect an action-effect placeholder drafts as, when every
/// clause of its printed text matches a pattern.
pub(crate) fn exact_effect(text: &str) -> Option<EffectExpr> {
    strict_effect(text)
}

/// The collected result for one placeholder: the typed encoding the consumed
/// clauses composed into, the non-reminder clauses no pattern consumed, and
/// the reminder clauses the collector ignored.
///
/// The propose tier emits a proposal when an encoding exists and states the
/// remainder for review (design D2): a reminder-only remainder is safe to
/// ignore — the apply tier's reminder rule — and a non-reminder remainder is
/// the assisted tier's near-miss qualifier the reviewer weighs at approval.
/// A placeholder no clause composed carries no encoding and refuses: there
/// is nothing to review.
pub(crate) struct Collected<T> {
    /// The typed encoding the consumed clauses composed into; `None` when no
    /// clause composed (every non-reminder clause is in `remainder`).
    pub encoding: Option<T>,
    /// The non-reminder clauses no pattern consumed, in printed order.
    pub remainder: Vec<String>,
    /// The reminder clauses ignored: generated from typed data, never
    /// encoded (the apply tier's reminder rule).
    pub reminders: Vec<String>,
}

/// Why the collecting mode refused a placeholder before any clauses were
/// collected: the grammar itself, not a leftover clause, is outside the
/// vocabulary. The payload is the printed text (or clause) the refusal names.
pub(crate) enum CollectRefusal {
    /// The text's head carries no trigger prefix the vocabulary knows, or
    /// the opening trigger shape is outside the trigger parser's families.
    Trigger(String),
    /// A replacement scope: no vocabulary composes one (the exact tier
    /// refuses replacements outright).
    Replacement(String),
    /// The activation-cost prefix is outside the cost vocabulary.
    Cost(String),
    /// The static grammar (condition, subject, or modifier) did not compose.
    Static(String),
    /// A modal choice ("Choose one:", "Choose up to 3:"): the vocabulary
    /// synthesizes no choice, and composing the modes as a sequence would
    /// silently resolve all of them (the strict mode's refusal, which the
    /// collecting mode carries as a typed refusal rather than a remainder).
    Modal(String),
    /// Optional clauses sat beside mandatory ones: the outcome binding no
    /// template synthesizes refuses the composition (the strict mode's
    /// mixing rule, which the collecting mode refuses too rather than
    /// silently dropping the optionality).
    MixedOptional(String),
    /// The printed name yields no ability id to derive.
    NoAbilityId(String),
    /// No non-reminder clause carries behavior to encode.
    NoBehavior(String),
}

impl CollectRefusal {
    /// The one-line reason the propose report prints.
    pub(crate) fn reason(&self) -> &'static str {
        match self {
            Self::Trigger(_) => "the opening trigger is outside the trigger vocabulary",
            Self::Replacement(_) => "replacement scopes have no vocabulary",
            Self::Cost(_) => "the activation cost is outside the cost vocabulary",
            Self::Static(_) => {
                "the static grammar (condition, subject, or modifier) does not compose"
            }
            Self::Modal(_) => "a modal choice (\"Choose one:/up to:\") has no template shape",
            Self::MixedOptional(_) => {
                "optional clauses beside mandatory ones have no template shape"
            }
            Self::NoAbilityId(_) => "the printed name yields no ability id",
            Self::NoBehavior(_) => "no non-reminder clause carries behavior",
        }
    }

    /// The printed text (or clause) the refusal names.
    pub(crate) fn clause(&self) -> &str {
        match self {
            Self::Trigger(text)
            | Self::Replacement(text)
            | Self::Cost(text)
            | Self::Static(text)
            | Self::Modal(text)
            | Self::MixedOptional(text)
            | Self::NoAbilityId(text)
            | Self::NoBehavior(text) => text,
        }
    }
}

/// The near-miss collection of one ability placeholder: the typed ability
/// the owning family's grammar composes from the consumed clauses, plus the
/// unconsumed remainder. Mirrors [`exact_ability`]'s routing; where the
/// exact tier answers `None` on any unconsumed text, this answers with the
/// partial composition and the clauses it could not consume.
///
/// # Panics
///
/// Never; every grammar refusal is an `Err`.
pub(crate) fn collect_ability(
    name: &str,
    kind: UnencodedAbilityKind,
    text: &str,
) -> Result<Collected<AbilityExpr>, CollectRefusal> {
    // A placeholder without a printed name is a grant payload the corpus
    // references by explicit id — never templated, never proposed.
    if name.trim().is_empty() {
        return Err(CollectRefusal::NoBehavior(collapse(text)));
    }
    match kind {
        UnencodedAbilityKind::Triggered => collect_triggered(name, text),
        UnencodedAbilityKind::Static => collect_static(name, text),
        UnencodedAbilityKind::Activated => collect_activated(name, text),
        UnencodedAbilityKind::Replacement => Err(CollectRefusal::Replacement(collapse(text))),
    }
}

/// The near-miss collection of one action-effect placeholder: the typed
/// effect the clause vocabulary composes, plus the unconsumed remainder.
pub(crate) fn collect_effect(text: &str) -> Result<Collected<EffectExpr>, CollectRefusal> {
    collect_clauses(text)
}

/// The triggered ability's collection: the parsed trigger prefix plus the
/// clause-level collection of the text after it. The banishment retargeting
/// the exact tier applies travels with the collected effect.
fn collect_triggered(name: &str, text: &str) -> Result<Collected<AbilityExpr>, CollectRefusal> {
    let collapsed = collapse(text);
    let parsed =
        parse_trigger(&collapsed).ok_or_else(|| CollectRefusal::Trigger(collapsed.clone()))?;
    let collected = collect_clauses(&parsed.rest)?;
    let Some(effect) = collected.encoding else {
        // No clause composed: the remainder names them and the caller
        // refuses the proposal.
        return Ok(Collected {
            encoding: None,
            remainder: collected.remainder,
            reminders: collected.reminders,
        });
    };
    let effect = if matches!(
        parsed.trigger,
        TriggerExpr::CharacterBanished { .. } | TriggerExpr::CharacterBanishedInChallenge { .. }
    ) {
        retarget_this_card_to_triggering(effect)
    } else {
        effect
    };
    Ok(Collected {
        encoding: Some(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some(name.to_owned()),
            text: Some(text.to_owned()),
            trigger: parsed.trigger,
            triggers: parsed.extra,
            origin: None,
            condition: parsed.condition,
            condition_timing: parsed.condition_timing,
            guard: None,
            resolution_condition: None,
            effect,
            usage_policy: parsed.usage_policy,
        }))),
        remainder: collected.remainder,
        reminders: collected.reminders,
    })
}

/// The static ability's collection: the first non-reminder clause through
/// the exact tier's static grammar; any further non-reminder clause is a
/// second behavior the one static ability cannot carry, so it lands in the
/// remainder.
fn collect_static(name: &str, text: &str) -> Result<Collected<AbilityExpr>, CollectRefusal> {
    let collapsed = collapse(text);
    let mut body: Option<String> = None;
    let mut remainder = Vec::new();
    let mut reminders = Vec::new();
    for clause in clauses(&collapsed) {
        if is_reminder_clause(&clause) {
            reminders.push(clause);
            continue;
        }
        if body.is_none() {
            body = Some(clause);
        } else {
            remainder.push(clause);
        }
    }
    let Some(body) = body else {
        return Err(CollectRefusal::NoBehavior(collapsed));
    };
    let Some(ability) = static_ability(name, text, &body) else {
        return Err(CollectRefusal::Static(body));
    };
    Ok(Collected { encoding: Some(ability), remainder, reminders })
}

/// The activated ability's collection: the parsed activation cost plus the
/// clause-level collection of the effect text after it.
fn collect_activated(name: &str, text: &str) -> Result<Collected<AbilityExpr>, CollectRefusal> {
    let collapsed = collapse(text);
    let (cost, effect_text) =
        parse_activation_cost(&collapsed).ok_or_else(|| CollectRefusal::Cost(collapsed.clone()))?;
    let collected = collect_clauses(effect_text)?;
    let Some(effect) = collected.encoding else {
        return Ok(Collected {
            encoding: None,
            remainder: collected.remainder,
            reminders: collected.reminders,
        });
    };
    let id =
        AbilityId::from_name(name).map_err(|_| CollectRefusal::NoAbilityId(collapsed.clone()))?;
    Ok(Collected {
        encoding: Some(AbilityExpr::Activated(Box::new(ActivatedAbility {
            id,
            name: Some(name.to_owned()),
            text: Some(text.to_owned()),
            cost,
            usage_policy: UsagePolicy::default(),
            effect,
        }))),
        remainder: collected.remainder,
        reminders: collected.reminders,
    })
}

/// The clause-level collection every effect-bearing placeholder shares: the
/// composer's collecting mode plus the rules the strict mode's refusals
/// encode. `Ok` carries the composed encoding (when any clause composed) and
/// the remainder; the caller refuses a proposal with no encoding and states
/// a non-empty remainder for review.
fn collect_clauses(text: &str) -> Result<Collected<EffectExpr>, CollectRefusal> {
    if crate::draft::modal_choice_header(text).is_some() {
        // A claimed modal header: the choice composes whole or the ability
        // refuses — a partial mode match would silently narrow the printed
        // options (task 2.2's all-or-nothing rule). The proposal carries the
        // complete choice, never its parts.
        let (choice, reminders) = crate::draft::modal_choice(text)
            .ok_or_else(|| CollectRefusal::Modal(collapse(text)))?;
        return Ok(Collected { encoding: Some(choice), remainder: Vec::new(), reminders });
    }
    if let Some(header) = crate::draft::modal_header(text) {
        return Err(CollectRefusal::Modal(header.to_owned()));
    }
    let Some(composed) = crate::draft::compose(text, false) else {
        return Err(CollectRefusal::NoBehavior(collapse(text)));
    };
    if composed.steps.is_empty() && composed.unconsumed.is_empty() {
        return Err(CollectRefusal::NoBehavior(collapse(text)));
    }
    if composed.unconsumed.is_empty()
        && composed.optional_clauses > 0
        && composed.optional_clauses != composed.total_clauses
    {
        // Every clause composed, yet optional ones sit beside mandatory
        // ones: no template shape wraps the optionality, so composing
        // would silently drop it.
        return Err(CollectRefusal::MixedOptional(collapse(text)));
    }
    Ok(Collected {
        encoding: encode_steps(composed.steps),
        remainder: composed.unconsumed,
        reminders: composed.reminders,
    })
}

/// The triggered ability a placeholder drafts as: a recognized trigger
/// prefix (or two, joined by "and") plus an effect whose every clause
/// matches. Under a banishment trigger, "this card" references the
/// triggering card: the source object dissolved with the banishment
/// (CR 7.1.6).
fn exact_triggered(name: &str, text: &str) -> Option<AbilityExpr> {
    let collapsed = collapse(text);
    let parsed = parse_trigger(&collapsed)?;
    let effect = strict_effect(&parsed.rest)?;
    let effect = if matches!(
        parsed.trigger,
        TriggerExpr::CharacterBanished { .. } | TriggerExpr::CharacterBanishedInChallenge { .. }
    ) {
        retarget_this_card_to_triggering(effect)
    } else {
        effect
    };
    Some(AbilityExpr::Triggered(Box::new(TriggeredAbility {
        id: None,
        name: Some(name.to_owned()),
        text: Some(text.to_owned()),
        trigger: parsed.trigger,
        triggers: parsed.extra,
        origin: None,
        condition: parsed.condition,
        condition_timing: parsed.condition_timing,
        guard: None,
        resolution_condition: None,
        effect,
        usage_policy: parsed.usage_policy,
    })))
}

/// Rewrites every `return this card` reference in a banishment trigger's
/// effect to the triggering card, which the event provenance still names.
fn retarget_this_card_to_triggering(effect: EffectExpr) -> EffectExpr {
    match effect {
        EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::ThisCard,
            expected_zone,
            destination,
            placement,
            destination_owner,
            reveal,
            enter_exerted,
            bind,
        } => EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::TriggeringCard,
            expected_zone,
            destination,
            placement,
            destination_owner,
            reveal,
            enter_exerted,
            bind,
        },
        EffectExpr::Sequence(steps) => {
            EffectExpr::Sequence(steps.into_iter().map(retarget_this_card_to_triggering).collect())
        }
        EffectExpr::Optional { effect: inner, bind_outcome } => EffectExpr::Optional {
            effect: Box::new(retarget_this_card_to_triggering(*inner)),
            bind_outcome,
        },
        other => other,
    }
}

/// The static ability a placeholder drafts as: one non-reminder clause with
/// a known subject, verb, and value, an optional leading condition, and an
/// optional printed duration.
fn exact_static(name: &str, text: &str) -> Option<AbilityExpr> {
    let collapsed = collapse(text);
    // Reminder clauses are generated from typed data and never encoded; a
    // second non-reminder clause would be a second behavior, which one
    // static ability cannot carry.
    let mut body: Option<String> = None;
    for clause in clauses(&collapsed) {
        if is_reminder_clause(&clause) {
            continue;
        }
        if body.replace(clause).is_some() {
            return None;
        }
    }
    static_ability(name, text, &body?)
}

/// The static ability one non-reminder clause composes into: its optional
/// leading condition, then the subjectless or subject-targeted modifier.
/// Shared by the exact tier and the collecting mode, so a collected static
/// with an empty remainder is exactly the exact-tier static.
fn static_ability(name: &str, text: &str, body: &str) -> Option<AbilityExpr> {
    let (condition, body) = static_condition(body)?;
    // The subjectless families first: a printed "you pay N {I} less" states
    // no target because the reduction reads its own card's play cost.
    if let Some((duration, modifier)) = subjectless_modifier(&body) {
        return Some(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some(name.to_owned()),
            text: Some(text.to_owned()),
            condition,
            duration,
            modifier,
        })));
    }
    let (subject, rest) = static_subject(&body)?;
    let (duration, modifier) = static_modifier_parts(&rest, subject)?;
    Some(AbilityExpr::Static(Box::new(StaticAbility {
        id: None,
        name: Some(name.to_owned()),
        text: Some(text.to_owned()),
        condition,
        duration,
        modifier,
    })))
}

/// The static's subject: the typed target its wording names.
#[derive(Clone)]
enum Subject {
    /// "this character" (or a pronoun for it).
    Source,
    /// A continuous query: an owner scope, optional "other" exclusion, and
    /// optional classification.
    Query { owner: PlayerRef, other: bool, classification: Option<Classification> },
    /// A printed-name query over one owner's characters ("your characters
    /// named Jetsam").
    Named { owner: PlayerRef, name: String },
}

/// The condition a static's leading clause states, refusing unknown
/// conditional shapes instead of dropping them.
fn static_condition(body: &str) -> Option<(Option<ConditionExpr>, String)> {
    let conditional_prefixes: [(&str, ConditionExpr); 5] = [
        ("during your turn, ", ConditionExpr::Predicate(Predicate::ControllerIsActive)),
        (
            "while being challenged, ",
            ConditionExpr::Predicate(Predicate::InChallenge(ChallengeRole::Defender)),
        ),
        (
            "while challenging, ",
            ConditionExpr::Predicate(Predicate::InChallenge(ChallengeRole::Challenger)),
        ),
        (
            "while this character is exerted, ",
            ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted)),
        ),
        // A character's "while at a location" reads the any-location
        // relation (the location change's sanctioned form).
        (
            "while this character is at a location, ",
            ConditionExpr::Predicate(Predicate::SourceAtLocation(AtLocationFilter::Any)),
        ),
    ];
    for (prefix, condition) in conditional_prefixes {
        if let Some(rest) = strip_ci(body, prefix) {
            return Some((Some(condition), rest.trim_start().to_owned()));
        }
    }
    // The hole-bearing condition families, each pinned to committed set 1/2
    // encodings the oracle verifies: the strength threshold, the undamaged
    // state, and the play-zone existence conditions.
    for parse in [
        stat_threshold_condition as fn(&str) -> Option<(ConditionExpr, String)>,
        undamaged_condition,
        existence_condition,
    ] {
        if let Some((condition, rest)) = parse(body) {
            return Some((Some(condition), rest));
        }
    }
    // Any other conditional shape is not templated: refuse rather than
    // encode an unconditional modifier for a conditional wording. Only a
    // leading conditional counts — a trailing "while here" is target
    // scoping, not a condition.
    let trimmed = body.trim_start();
    if strip_ci(trimmed, "while ").is_some() || strip_ci(trimmed, "as long as ").is_some() {
        return None;
    }
    Some((None, body.to_owned()))
}

/// The strength-threshold condition: "while this character has N {S} or
/// more, ". The committed corpus states the threshold over strength only
/// (pain-underworld-imp, pete-bad-guy, alice-growing-girl), so another
/// characteristic's threshold, a weaker-than comparison, or a missing
/// comma refuses rather than generalizing without precedent.
fn stat_threshold_condition(body: &str) -> Option<(ConditionExpr, String)> {
    let rest = strip_ci(body, "while this character has ")?.trim_start();
    let digits_end = rest.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = rest[..digits_end].parse::<i32>().ok()?;
    let rest = strength_symbol(rest[digits_end..].trim_start())?;
    let rest = strip_ci(rest.trim_start(), "or more")?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(',')?.trim_start();
    Some((
        ConditionExpr::Predicate(Predicate::ValueComparison {
            left: Box::new(ValueExpr::Stat {
                characteristic: Characteristic::Strength,
                of: Box::new(ReferenceExpr::Source),
            }),
            op: ComparisonOp::GreaterOrEqual,
            right: Box::new(ValueExpr::Fixed(amount)),
        }),
        rest.to_owned(),
    ))
}

/// The printed strength symbol: the braced notation or the research
/// sources' glyph, with the text after it.
fn strength_symbol(text: &str) -> Option<&str> {
    strip_ci(text, "{s}").or_else(|| strip_ci(text, "¤"))
}

/// The undamaged condition: "while this character has no damage, " (the
/// committed chi-fu/lawrence shape). The positive "has damage" form has no
/// committed instance and refuses.
fn undamaged_condition(body: &str) -> Option<(ConditionExpr, String)> {
    let rest = strip_ci(body, "while this character has no damage, ")?;
    Some((
        ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Undamaged)),
        rest.trim_start().to_owned(),
    ))
}

/// The play-zone existence condition: "while/if you have \[another\] \[a\]
/// \[&lt;class&gt;\] character \[named &lt;name&gt;\] in play, " or the location form
/// "... \[&lt;class1&gt; or &lt;class2&gt;\] character here, ". The committed shapes are
/// a named character (rapunzel-appreciative-artist, flounder-collectors-
/// companion), a classified character (starkey-hooks-henchman), another
/// character (luisa-madrigal), and another classified character
/// (anna-braving-the-storm); the "here" boundary and the classified
/// disjunction are the Set 3/4 location wordings (belles-house,
/// pride-lands). Counted forms ("2 or more"), items, and locations as the
/// counted subject have no committed character-static instance and refuse.
fn existence_condition(body: &str) -> Option<(ConditionExpr, String)> {
    let rest =
        strip_ci(body, "while you have ").or_else(|| strip_ci(body, "if you have "))?.trim_start();
    let (exclude, rest) = match strip_ci(rest, "another ") {
        Some(rest) => (true, rest.trim_start()),
        None => (false, rest),
    };
    // "another character" carries no article; "a character named X" and
    // "a <class> character" do.
    let rest =
        if exclude { rest } else { strip_any_word_local(rest, &["a ", "an "])?.trim_start() };
    // A named character first: the name runs to the "in play" boundary.
    let named = strip_ci(rest, "character named ")
        .and_then(|tail| named_existence_tail(tail.trim_start()))
        .map(|(candidate, rest)| (Some(candidate), rest));
    // "a <class1> or <class2> character here/in play": the disjunction of
    // two classified existentials (the pride-lands "a Prince or King
    // character here" shape). CardQuery.classifications is conjunctive, so
    // Any of two CardExists queries is the only correct composition.
    if named.is_none() && !exclude {
        if let Some((condition, rest)) = or_classification_existence(rest) {
            return Some((condition, rest));
        }
    }
    let (name, classification, rest) = if let Some((name, rest)) = named {
        (name, None, rest)
    } else if let Some((classification, rest)) = classification_at(rest) {
        // "a <class> character in play".
        let rest = strip_word(rest.trim_start(), "character")?;
        (None, Some(classification), rest.to_owned())
    } else {
        // "another character in play": the bare character.
        let rest = strip_word(rest, "character")?;
        (None, None, rest.to_owned())
    };
    let (at_location, rest) = existence_tail(&rest)?;
    let query = CardQuery {
        zone: Zone::Play,
        owner: PlayerRef::You,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: classification.map(|value| vec![value]),
        name: name.map(|value| NameFilter { name: value, mode: NameMatchMode::PrintedName }),
        inks: None,
        cost: None,
        keyword: None,
        state: None,
        stack_position: None,
        stat: None,
        group: None,
        filter_group: None,
        exclude: exclude.then(|| Box::new(ReferenceExpr::Source)),
        at_location,
        dynamic_cost: None,
    };
    Some((ConditionExpr::Predicate(Predicate::CardExists(Box::new(query))), rest))
}

/// The disjunctive classified existence: "a `<class1>` or `<class2>`
/// character `<boundary>`". Each disjunct is its own classified
/// `CardExists`; one query carrying both classifications would read "a
/// character that is both", which the printed disjunction never means.
fn or_classification_existence(rest: &str) -> Option<(ConditionExpr, String)> {
    let (first, after_first) = classification_at(rest)?;
    let after_or = strip_word(after_first.trim_start(), "or")?.trim_start();
    let (second, after_second) = classification_at(after_or)?;
    let after_character = strip_word(after_second.trim_start(), "character")?;
    let (at_location, rest) = existence_tail(after_character)?;
    Some((
        ConditionExpr::Any(vec![
            ConditionExpr::Predicate(Predicate::CardExists(Box::new(classified_existence(
                first,
                at_location.clone(),
            )))),
            ConditionExpr::Predicate(Predicate::CardExists(Box::new(classified_existence(
                second,
                at_location,
            )))),
        ]),
        rest,
    ))
}

/// The classified existence query: one of the controller's characters
/// carrying the classification, optionally scoped to the source location.
fn classified_existence(
    classification: Classification,
    at_location: Option<AtLocationFilter>,
) -> CardQuery {
    CardQuery {
        zone: Zone::Play,
        owner: PlayerRef::You,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: Some(vec![classification]),
        name: None,
        inks: None,
        cost: None,
        keyword: None,
        state: None,
        stack_position: None,
        stat: None,
        group: None,
        filter_group: None,
        exclude: None,
        at_location,
        dynamic_cost: None,
    }
}

/// The named form's tail: the character's printed name runs to the
/// "in play" boundary, with the same character-set rule as the subject
/// names. An empty or off-charset candidate refuses.
fn named_existence_tail(tail: &str) -> Option<(String, String)> {
    let end = find_ci(tail, " in play")?;
    let candidate = tail[..end].trim();
    if candidate.is_empty()
        || !candidate.chars().all(|ch: char| {
            ch.is_alphanumeric() || ch == ' ' || ch == '\'' || ch == '\u{2019}' || ch == '-'
        })
    {
        return None;
    }
    Some((candidate.to_owned(), tail[end..].to_owned()))
}

/// The existence condition's "in play" boundary: the condition ends at its
/// comma. Returns the text after the boundary; any other continuation
/// refuses.
fn play_zone_tail(rest: &str) -> Option<String> {
    let rest = strip_ci(rest.trim_start(), "in play")?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(',')?;
    Some(rest.trim_start().to_owned())
}

/// The existence condition's boundary: "in play, " (the committed play-zone
/// form, no location scoping) or "here, " (the location form, scoping the
/// query onto the source location — the Set 3/4 location wordings). Any
/// other continuation refuses.
fn existence_tail(rest: &str) -> Option<(Option<AtLocationFilter>, String)> {
    if let Some(rest) = play_zone_tail(rest) {
        return Some((None, rest));
    }
    let rest = strip_ci(rest.trim_start(), "here")?.trim_start();
    let rest = rest.strip_prefix(',')?;
    Some((Some(AtLocationFilter::Source), rest.trim_start().to_owned()))
}

/// The named-pair quest condition: ", if you have characters named X and Y
/// in play" (huey-savvy-nephew). Exactly two printed names, "and"-joined,
/// each on the subject-name character set; the condition ends at its comma,
/// and the returned remainder keeps that comma (the trigger boundary's
/// shape). A counted form ("4 or more other characters"), an "or"-joined
/// pair, a three-name list, or a kind-less form declines rather than
/// widening the condition.
fn named_pair_condition(rest: &str) -> Option<(ConditionExpr, String)> {
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(',')?.trim_start();
    let rest = strip_ci(rest, "if you have characters named ")?;
    // The first name runs to the " and " join; the second runs to " in play".
    let join = find_ci(rest, " and ")?;
    let first = rest[..join].trim();
    let tail = &rest[join + " and ".len()..];
    let boundary = find_ci(tail, " in play")?;
    let second = tail[..boundary].trim();
    if !is_name_candidate(first) || !is_name_candidate(second) {
        return None;
    }
    // A third "and"-joined name ("named A and B and C") is not the committed
    // two-name pair shape: the second name running into another "and" declines
    // rather than silently widening the condition into a three-way gate.
    if find_ci(second, " and ").is_some() {
        return None;
    }
    // The boundary must be the condition's comma; the effect follows it.
    let after = tail[boundary + " in play".len()..].trim_start();
    if !after.starts_with(',') {
        return None;
    }
    Some((
        ConditionExpr::All(vec![
            ConditionExpr::Predicate(Predicate::CardExists(Box::new(named_character_query(first)))),
            ConditionExpr::Predicate(Predicate::CardExists(Box::new(named_character_query(
                second,
            )))),
        ]),
        after.to_owned(),
    ))
}

/// Whether a printed name candidate is non-empty and on the subject-name
/// character set: letters, spaces, apostrophes (straight or curly), and
/// hyphens — the same rule the static named conditions carry.
fn is_name_candidate(candidate: &str) -> bool {
    !candidate.is_empty()
        && candidate.chars().all(|ch: char| {
            ch.is_alphanumeric() || ch == ' ' || ch == '\'' || ch == '\u{2019}' || ch == '-'
        })
}

/// The play-zone character-existence query a printed name narrows (the
/// committed huey-savvy-nephew condition shape).
fn named_character_query(name: &str) -> CardQuery {
    CardQuery {
        zone: Zone::Play,
        owner: PlayerRef::You,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: None,
        name: Some(NameFilter { name: name.to_owned(), mode: NameMatchMode::PrintedName }),
        inks: None,
        cost: None,
        keyword: None,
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

/// The subject a static's text opens with, and the text after it.
fn static_subject(body: &str) -> Option<(Subject, String)> {
    // Named-character subjects first: "your characters named Jetsam" would
    // otherwise strip "characters" into a bare query subject and strand the
    // name as unmatched tail text. The possessive is required — the
    // committed named statics all read "your characters named" — so a bare
    // "characters named X" subject refuses instead of guessing the owner.
    if let Some((subject, rest)) = named_subject(body) {
        return Some((subject, rest));
    }
    // The possessive prefixes carry their trailing space, so plain prefix
    // stripping is the boundary check.
    for (prefix, other) in [("your other ", true), ("your ", false)] {
        if let Some(rest) = strip_ci(body, prefix) {
            let rest = rest.trim_start();
            // "your other Puppy characters" — a classified subject.
            if let Some((classification, rest)) = classification_at(rest) {
                let rest = strip_word(rest.trim_start(), "characters")?;
                return Some((
                    Subject::Query {
                        owner: PlayerRef::You,
                        other,
                        classification: Some(classification),
                    },
                    rest.to_owned(),
                ));
            }
            let rest = strip_word(rest, "characters")?;
            return Some((
                Subject::Query { owner: PlayerRef::You, other, classification: None },
                rest.to_owned(),
            ));
        }
    }
    if let Some(rest) = strip_word(body, "characters") {
        return Some((
            Subject::Query { owner: PlayerRef::Any, other: false, classification: None },
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_any_word_local(body, &["this character", "he", "she", "they", "it"]) {
        return Some((Subject::Source, rest.to_owned()));
    }
    None
}

/// A named-character static subject: "your characters named `<name>`
/// get/gain ..." (the committed hera-queen-of-the-gods and
/// tinker-bell-peter-pans-ally shape). The possessive is required — every
/// committed named static carries it — so a bare "characters named X"
/// subject refuses instead of guessing the owner.
fn named_subject(rest: &str) -> Option<(Subject, String)> {
    let trimmed = strip_ci(rest.trim_start(), "your ")?;
    let after_named = strip_prefix_word(trimmed.trim_start(), "characters named")
        .or_else(|| strip_prefix_word(trimmed.trim_start(), "character named"))?;
    let tail = after_named.trim_start();
    let end = find_ci(tail, " get")
        .into_iter()
        .chain(find_ci(tail, " gains"))
        .chain(find_ci(tail, " gain"))
        .min()?;
    let candidate = tail[..end].trim();
    if candidate.is_empty()
        || !candidate.chars().all(|ch: char| {
            ch.is_alphanumeric() || ch == ' ' || ch == '\'' || ch == '\u{2019}' || ch == '-'
        })
    {
        return None;
    }
    Some((
        Subject::Named { owner: PlayerRef::You, name: candidate.to_owned() },
        tail[end..].to_owned(),
    ))
}

/// The verb, value, and duration a static's remaining text states: a stat
/// modifier, a keyword grant (single or "and"-joined pair), or a challenge
/// prevention. A "while here" tail scopes a query target onto the source
/// location instead of becoming a condition.
fn static_modifier_parts(rest: &str, subject: Subject) -> Option<(Duration, StaticModifier)> {
    let rest = rest.trim();
    let rest = rest.strip_suffix('.').unwrap_or(rest).trim_end();
    if let Some(after_verb) = strip_any_word_local(rest, &["gets", "get"]) {
        let (amount, characteristic, operation, remainder) = signed_stat(after_verb)?;
        let (remainder, at_location) = while_here_tail(remainder);
        let (remainder, counted) = for_each_tail(&remainder)?;
        let (duration, remainder) = duration_tail(&remainder)?;
        if !remainder.trim().is_empty() {
            return None;
        }
        return Some((
            duration,
            StaticModifier::Characteristic {
                target: static_target(subject, at_location)?,
                characteristic,
                operation,
                amount: Box::new(counted.unwrap_or(ValueExpr::Fixed(amount))),
            },
        ));
    }
    if let Some(after_verb) = strip_any_word_local(rest, &["gains", "gain"]) {
        let (first, remainder) = keyword_at_with_rest(after_verb)?;
        let mut keywords = vec![first];
        // "gains Ward and Evasive while here": the keyword chain comes
        // first; the tail scopes the whole grant.
        let mut remainder = remainder.to_owned();
        while let Some(after_and) =
            strip_word(remainder.trim_start(), "and").map(str::trim_start).map(str::to_owned)
        {
            let (next, tail) = keyword_at_with_rest(&after_and)?;
            keywords.push(next);
            remainder.clone_from(&tail.trim_start().to_owned());
        }
        let (remainder, at_location) = while_here_tail(&remainder);
        let (duration, remainder) = duration_tail(&remainder)?;
        if !remainder.trim().is_empty() {
            return None;
        }
        let target = static_target(subject, at_location)?;
        let modifier = if keywords.len() == 1 {
            StaticModifier::GrantKeyword { target, keyword: keywords[0].clone() }
        } else {
            StaticModifier::GrantKeywords { target, keywords }
        };
        return Some((duration, modifier));
    }
    if let Some(rest) = strip_word(rest, "can't be challenged") {
        let (remainder, at_location) = while_here_tail(rest);
        let (duration, remainder) = duration_tail(&remainder)?;
        if !remainder.trim().is_empty() {
            return None;
        }
        return Some((
            duration,
            StaticModifier::PreventChallenge {
                challenger: Box::new(any_characters_query()),
                protected: static_target(subject, at_location)?,
            },
        ));
    }
    None
}

/// The static target the subject names, with the optional source-location
/// scoping a "while here" tail produced. A source subject cannot be
/// location-scoped: the source is the location.
fn static_target(subject: Subject, at_location: bool) -> Option<StaticTarget> {
    match subject {
        Subject::Source => {
            if at_location {
                None
            } else {
                Some(StaticTarget::Source)
            }
        }
        Subject::Query { owner, other, classification } => {
            Some(StaticTarget::Query(Box::new(CardQuery {
                zone: Zone::Play,
                owner,
                card_type: KindFilter::Character,
                not_card_type: None,
                classifications: classification.map(|value| vec![value]),
                name: None,
                inks: None,
                cost: None,
                keyword: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: None,
                exclude: other.then(|| Box::new(ReferenceExpr::Source)),
                at_location: at_location.then_some(AtLocationFilter::Source),
                dynamic_cost: None,
            })))
        }
        Subject::Named { owner, name } => Some(StaticTarget::Query(Box::new(CardQuery {
            zone: Zone::Play,
            owner,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: Some(NameFilter { name, mode: NameMatchMode::PrintedName }),
            inks: None,
            cost: None,
            keyword: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: at_location.then_some(AtLocationFilter::Source),
            dynamic_cost: None,
        }))),
    }
}

/// A "while here" tail: consumed as source-location target scoping. The
/// leading space may have been consumed by upstream trimming. Returns the
/// remaining text and whether the tail was present.
fn while_here_tail(text: &str) -> (String, bool) {
    let trimmed = text.trim_end();
    if let Some(head) = strip_suffix_ci(trimmed, " while here") {
        return ((head.trim_end()).to_owned(), true);
    }
    if strip_suffix_ci(trimmed, "while here").is_some() {
        return (String::new(), true);
    }
    (trimmed.to_owned(), false)
}

/// A trailing "for each &lt;kind&gt; you have in play" tail: the stat amount
/// becomes the continuous count of the named kind instead of a fixed value
/// (the committed tamatoa-so-shiny shape, "gets +1 {L} for each item you
/// have in play"). The committed kinds are items and locations; any other
/// counted source ("for each card in your hand") refuses. Returns the
/// remaining text and, when the tail was present, the counted amount.
fn for_each_tail(text: &str) -> Option<(String, Option<ValueExpr>)> {
    let Some(rest) = strip_ci(text.trim_start(), "for each ") else {
        return Some((text.to_owned(), None));
    };
    let rest = rest.trim_start();
    // The kinds the committed corpus counts: items (tamatoa-so-shiny) and
    // locations (the pending LET'S TAKE A LOOK wording's kind hole).
    let counted_kinds = [("item", KindFilter::Item), ("location", KindFilter::Location)];
    let Some((kind, rest)) = counted_kinds
        .iter()
        .find_map(|(word, kind)| strip_word(rest, word).map(|rest| (*kind, rest)))
    else {
        // A counted source outside the committed kinds refuses loudly.
        return None;
    };
    let rest = strip_ci(rest.trim_start(), "you have in play")?;
    Some((
        rest.trim_start().to_owned(),
        Some(ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: kind,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            keyword: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        }))))),
    ))
}

/// The subjectless payment-reduction family: "you pay N {I} less to play
/// this character" reduces the static's own play cost (the committed
/// flounder-collectors-companion shape). The reduction targets `ThisCard`,
/// which applies from the non-Play zone the card is played from (CR 4.3.6);
/// the location wordings name a played kind instead — "to play items" /
/// "to play characters" (belles-house, pride-lands) — which reduces the
/// cost of the controller's hand cards of that kind, mirroring the
/// committed wayward-sorcerer `Cards` target. Reductions naming a
/// classified kind ("to play Broom characters") have no bare-form instance
/// here and refuse.
fn subjectless_modifier(body: &str) -> Option<(Duration, StaticModifier)> {
    let body = body.trim();
    let body = body.strip_suffix('.').unwrap_or(body).trim_end();
    let rest = strip_ci(body, "you pay ")?.trim_start();
    let digits_end = rest.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = rest[..digits_end].parse::<i32>().ok()?;
    let rest = rest[digits_end..].trim_start();
    let rest = strip_ci(rest, "{i}")?.trim_start();
    let rest = strip_ci(rest, "less to play ")?;
    let target = if let Some(rest) = strip_ci(rest, "this character") {
        if !rest.trim().is_empty() {
            return None;
        }
        PaymentReductionTarget::ThisCard
    } else if let Some(rest) = strip_ci(rest, "items") {
        if !rest.trim().is_empty() {
            return None;
        }
        PaymentReductionTarget::Cards(Box::new(CardQuery::new(
            Zone::Hand,
            PlayerRef::You,
            KindFilter::Item,
        )))
    } else {
        let rest = strip_ci(rest, "characters")?;
        if !rest.trim().is_empty() {
            return None;
        }
        PaymentReductionTarget::Cards(Box::new(CardQuery::new(
            Zone::Hand,
            PlayerRef::You,
            KindFilter::Character,
        )))
    };
    Some((
        Duration::IndefiniteWhileSourceInPlay,
        StaticModifier::PaymentReduction { target, amount: Box::new(ValueExpr::Fixed(amount)) },
    ))
}

/// The printed duration a static's tail states, returning the remaining
/// text. An empty tail is an indefinite static.
fn duration_tail(text: &str) -> Option<(Duration, String)> {
    let text = text.trim();
    if text.is_empty() {
        return Some((Duration::IndefiniteWhileSourceInPlay, String::new()));
    }
    if let Some(head) = strip_ci(text, "this turn") {
        if head.trim().is_empty() {
            return Some((Duration::ThisTurn, String::new()));
        }
    }
    if let Some(head) = strip_ci(text, "until the start of your next turn") {
        if head.trim().is_empty() {
            return Some((Duration::UntilStartOfNextTurn(PlayerRef::You), String::new()));
        }
    }
    None
}

/// One trigger occurrence at the text's start, with any prefix-internal
/// condition and the timing the banish wording carries.
#[allow(clippy::too_many_lines)] // one arm per trigger prefix family
fn one_trigger_prefix(
    text: &str,
) -> Option<(Vec<TriggerExpr>, Option<ConditionExpr>, ConditionTiming, String)> {
    // "this character or another <class> character": the watcher's own play
    // or a classified one (Sneezy - Very Allergic). Before the plain
    // play-this-character prefix, which would strand the qualifier.
    if let Some(rest) = strip_prefix_word(text, "whenever you play this character or another")
        .or_else(|| strip_prefix_word(text, "when you play this character or another"))
    {
        let (classification, rest) = classification_at(rest.trim_start())?;
        let rest = strip_prefix_word(rest.trim_start(), "character")?;
        return Some((
            vec![TriggerExpr::CardPlayed {
                kind: KindFilter::Character,
                player: PlayerRef::You,
                filter: Some(PlayedCardFilter {
                    source: PlayedCardSource::Any,
                    classifications: Some(vec![classification]),
                    name: None,
                    cost: None,
                    stat: None,
                    play: None,
                }),
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    // Longest prefixes first so a shorter one cannot strand a tail.
    // The "while here" location triggers (CR 5.6.6): the event's source
    // character must be at the watching location, and the inner trigger
    // reads the event through that character. The EventAtLocation wrapper
    // is the location-family spelling; validation pairs each inner event
    // with the EventSource subject.
    if let Some(rest) =
        strip_prefix_word(text, "whenever a character is challenged and banished while here")
    {
        return Some((
            vec![TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::DefenderVictim,
                    filter: None,
                }),
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever a character is banished while here") {
        return Some((
            vec![TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterBanished {
                    filter: BanishedCardFilter {
                        source: BanishedCardSource::Any,
                        owner: None,
                        keyword: None,
                        classifications: None,
                        name: None,
                    },
                }),
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever a character quests while here") {
        return Some((
            vec![TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterQuested { card: None, player: None }),
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) =
        strip_prefix_word(text, "whenever this character banishes another character in a challenge")
    {
        return Some((
            vec![TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::Banisher,
                filter: None,
            }],
            None,
            ConditionTiming::Intervening,
            rest.to_owned(),
        ));
    }
    // The pronoun form of the challenge-banish trigger (the committed
    // simba-fighting-prince's "whenever he banishes another character in a
    // challenge during your turn"): the printed "during your turn" scopes
    // the banishment to the controller's turn, the same ControllerIsActive
    // condition the leading turn-scoped prefix states.
    for subject in ["he", "she"] {
        let needle = format!("whenever {subject} banishes another character in a challenge");
        if let Some(after) = strip_prefix_word(text, &needle) {
            let after = after.trim_start();
            let (condition, timing, after) =
                if let Some(after) = strip_ci(after, "during your turn") {
                    (
                        Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
                        ConditionTiming::Intervening,
                        after.trim_start(),
                    )
                } else {
                    (None, ConditionTiming::Intervening, after)
                };
            return Some((
                vec![TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::Banisher,
                    filter: None,
                }],
                condition,
                timing,
                after.to_owned(),
            ));
        }
    }
    if let Some(rest) =
        strip_prefix_word(text, "whenever one of your other characters is banished in a challenge")
    {
        return Some((
            vec![TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::AnotherControlledVictim,
                filter: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "when this character is banished in a challenge") {
        return Some((
            vec![TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::Victim,
                filter: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "when this character is challenged and banished") {
        return Some((
            vec![TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::DefenderVictim,
                filter: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "when this character challenges and is banished") {
        return Some((
            vec![TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::ChallengerVictim,
                filter: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "when this character is banished") {
        return Some((
            vec![TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    source: BanishedCardSource::Source,
                    owner: None,
                    keyword: None,
                    classifications: None,
                    name: None,
                },
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word_any(
        text,
        &[
            "when this character leaves play",
            "whenever this character leaves play",
            "when he leaves play",
            "when she leaves play",
            "when it leaves play",
            "whenever he leaves play",
            "whenever she leaves play",
        ],
    ) {
        // The corpus encodes "leaves play" as two independent occurrences —
        // banishment plus the departure — so both spellings of the event
        // queue the ability (CR 7.1.6; the merlin-crab shape).
        return Some((
            vec![
                TriggerExpr::CharacterBanished {
                    filter: BanishedCardFilter {
                        source: BanishedCardSource::Source,
                        owner: None,
                        keyword: None,
                        classifications: None,
                        name: None,
                    },
                },
                TriggerExpr::CardLeftPlay {
                    card: Some(Box::new(ReferenceExpr::Source)),
                    player: None,
                },
            ],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever this character is challenged") {
        return Some((
            vec![TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Defender,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever this character challenges") {
        return Some((
            vec![TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Challenger,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, " deals damage to another character in a challenge")
    {
        return Some((
            vec![TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(
        text,
        " whenever this character deals damage to another character in a challenge",
    ) {
        return Some((
            vec![TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) =
        strip_prefix_word(text, " whenever this character deals damage to another character")
    {
        return Some((
            vec![TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, " damage dealt to another character in a challenge")
    {
        return Some((
            vec![TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, " damage dealt to another character") {
        return Some((
            vec![TriggerExpr::ChallengeDamageDealt { victim: Some(PlayerRef::Opponent) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) =
        strip_prefix_word(text, "whenever this character quests while at a location")
    {
        return Some((
            vec![TriggerExpr::CharacterQuested {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            }],
            Some(ConditionExpr::Predicate(Predicate::SourceAtLocation(AtLocationFilter::Any))),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever this character quests") {
        // The named-pair condition (huey-savvy-nephew): ", if you have
        // characters named X and Y in play" gates the quest trigger on two
        // existence predicates, evaluated when the effect resolves.
        if let Some((condition, rest)) = named_pair_condition(rest) {
            return Some((
                vec![TriggerExpr::CharacterQuested {
                    card: Some(Box::new(ReferenceExpr::Source)),
                    player: None,
                }],
                Some(condition),
                ConditionTiming::Intervening,
                rest,
            ));
        }
        return Some((
            vec![TriggerExpr::CharacterQuested {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word_any(
        text,
        &["whenever he quests", "whenever she quests", "when he quests", "when she quests"],
    ) {
        return Some((
            vec![TriggerExpr::CharacterQuested {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "at the start of your turn") {
        return Some((
            vec![TriggerExpr::StartOfTurn],
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "at the end of your turn") {
        return Some((
            vec![TriggerExpr::EndOfTurn],
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    // "Each opponent's turn" scopes through the documented negation of the
    // controller-active predicate (the change's canonical composition, the
    // one the turn-boundary engine tests pin); both apostrophe spellings
    // the research sources print are accepted.
    if let Some(rest) = strip_prefix_word_any(
        text,
        &["at the start of each opponent's turn", "at the start of each opponent\u{2019}s turn"],
    ) {
        return Some((
            vec![TriggerExpr::StartOfTurn],
            Some(opponents_turn_scope()),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word_any(
        text,
        &["at the end of each opponent's turn", "at the end of each opponent\u{2019}s turn"],
    ) {
        return Some((
            vec![TriggerExpr::EndOfTurn],
            Some(opponents_turn_scope()),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever you play a second action in a turn") {
        return Some((
            vec![TriggerExpr::CardPlayed {
                kind: KindFilter::Action,
                player: PlayerRef::You,
                filter: None,
            }],
            Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left: Box::new(ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn {
                    kind: KindFilter::Action,
                })),
                op: ComparisonOp::GreaterOrEqual,
                right: Box::new(ValueExpr::Fixed(2)),
            })),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = after_any_word(text, &["whenever you remove "]) {
        let digits_end = rest.find(|ch: char| !ch.is_ascii_digit())?;
        // The event only records actual removals, so "1 or more" is implied;
        // a higher threshold has no typed amount filter and refuses.
        if &rest[..digits_end] != "1" {
            return None;
        }
        let rest = strip_prefix_word(
            rest[digits_end..].trim_start(),
            "or more damage from one of your characters",
        )?;
        return Some((
            // The healed card query stays unset: the committed corpus reads
            // any removal by this player's characters through the player
            // scope alone.
            vec![TriggerExpr::DamageRemoved { card: None, player: Some(PlayerRef::You) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_any_word_local(
        text,
        &["when you play this character", "whenever you play this character"],
    ) {
        return Some((
            vec![TriggerExpr::ThisCardPlayed],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "if you used shift to play this character") {
        return Some((
            vec![TriggerExpr::ThisCardPlayed],
            Some(ConditionExpr::Predicate(Predicate::PlayedVia(PlayOptionFilter::Shift))),
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever this character sings a song") {
        return Some((
            vec![TriggerExpr::CharacterSangSong { card: Some(Box::new(ReferenceExpr::Source)) }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_prefix_word(text, "whenever a card is put into your inkwell") {
        return Some((
            vec![TriggerExpr::CardInked { inkwell: Some(PlayerRef::You), card: None }],
            None,
            ConditionTiming::AtTrigger,
            rest.to_owned(),
        ));
    }
    if let Some(rest) = strip_ci(text, "whenever you pay ") {
        let digits_end = rest.find(|ch: char| !ch.is_ascii_digit())?;
        if digits_end == 0 {
            return None;
        }
        let amount = rest[..digits_end].parse::<u32>().ok()?;
        let rest = rest[digits_end..].trim_start();
        let rest = strip_ci(rest, "{i}")?.trim_start();
        let (amount, rest) = if let Some(after) = strip_prefix_word(rest, "or less") {
            (PaymentAmountBound::AtMost(amount), after.to_owned())
        } else {
            (PaymentAmountBound::Exactly(amount), rest.to_owned())
        };
        return Some((
            vec![TriggerExpr::PaymentApplied {
                player: Some(PlayerRef::You),
                kind: PaymentKind::Ink,
                amount,
            }],
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(&rest)?,
        ));
    }
    play_trigger_prefix(text)
}

/// A trigger prefix's remainder must end at its comma: the effect follows
/// the boundary, so anything else is a qualifier the trigger vocabulary
/// cannot express ("a character with Bodyguard") and refuses rather than
/// widening the trigger.
fn at_trigger_boundary(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    if rest.is_empty() || rest.starts_with(',') {
        Some(rest.to_owned())
    } else {
        None
    }
}

/// The trigger prefix's remainder across the whole prefix loop: the comma
/// boundary, or an "and"-joined second trigger. Anything else is a
/// qualifier no trigger prefix consumed and refuses rather than letting an
/// effect matcher find its verb later in the clause.
fn trigger_boundary(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    if rest.is_empty() || rest.starts_with(',') || strip_prefix_word(rest, "and").is_some() {
        Some(rest.to_owned())
    } else {
        None
    }
}

/// The opponent-turn scoping condition: the documented negation of the
/// controller-active predicate, the composition the change's engine tests
/// pin for "each opponent's turn" boundaries.
fn opponents_turn_scope() -> ConditionExpr {
    ConditionExpr::Not(Box::new(ConditionExpr::Predicate(Predicate::ControllerIsActive)))
}

/// The printed condition clause a turn-boundary wording states between the
/// boundary prefix and the effect: `if <condition>, `. The condition text
/// must be one of the pinned families (or their "and" conjunction); the
/// effect text follows the condition's comma.
fn boundary_condition_clause(rest: &str) -> Option<(ConditionExpr, String)> {
    let rest = strip_ci(rest.trim_start(), "if ")?.trim_start();
    let end = find_ci(rest, ",")?;
    // The research sources print typographic apostrophes; the card files
    // store the straight form the family matchers compare on.
    let condition_text = rest[..end].trim().replace('\u{2019}', "'");
    let effect_text = rest[end..].trim_start().strip_prefix(',')?.trim_start();
    let condition = boundary_condition(&condition_text)?;
    Some((condition, effect_text.to_owned()))
}

/// The condition families a turn-boundary wording states, in the exact
/// forms the change pins or the committed corpus encodes. A two-family
/// conjunction composes flat (the committed Tiana condition shape); a
/// third conjunct, an "or" join, or an unknown family refuses — the
/// condition is the gate the whole ability queues behind.
fn boundary_condition(text: &str) -> Option<ConditionExpr> {
    if let Some(condition) = single_boundary_condition(text) {
        return Some(condition);
    }
    let position = find_ci(text, " and ")?;
    let left = single_boundary_condition(text[..position].trim())?;
    let right = single_boundary_condition(text[position + " and ".len()..].trim())?;
    Some(ConditionExpr::All(vec![left, right]))
}

/// One condition family, exact-match: each parser must consume the whole
/// condition text, so a qualifier the vocabulary cannot express strands
/// and refuses.
fn single_boundary_condition(text: &str) -> Option<ConditionExpr> {
    for parse in [
        exerted_state_condition as fn(&str) -> Option<ConditionExpr>,
        played_this_turn_condition,
        no_play_this_turn_condition,
        opposing_damaged_condition,
        missing_classification_condition,
        other_characters_threshold_condition,
    ] {
        if let Some(condition) = parse(text) {
            return Some(condition);
        }
    }
    None
}

/// "this character is exerted" — the source-state predicate the change's
/// engine tests pin on a boundary trigger (the Simba – Pride Protector
/// family's wording).
fn exerted_state_condition(text: &str) -> Option<ConditionExpr> {
    if !whole_phrase(text, "this character is exerted") {
        return None;
    }
    Some(ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted)))
}

/// "you played &lt;n&gt; or more &lt;kind&gt;s this turn" — the per-turn play count
/// the committed Minnie Mouse – Wide-Eyed Diver trigger condition carries,
/// read from the play events the log already records.
fn played_this_turn_condition(text: &str) -> Option<ConditionExpr> {
    let rest = strip_ci(text.trim(), "you played ")?.trim_start();
    let (count, rest) = count_prefix(rest)?;
    let rest = strip_prefix_word(rest.trim_start(), "or more")?.trim_start();
    let (kind, rest) = played_kind_plural(rest)?;
    let rest = strip_prefix_word(rest.trim_start(), "this turn")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(event_count_comparison(
        EventQuery::CountKindPlayedThisTurn { kind },
        ComparisonOp::GreaterOrEqual,
        count,
    ))
}

/// "you didn't play a &lt;kind&gt; this turn" — the negated per-turn count, read
/// as the count-equals-zero comparison the committed zero shapes spell
/// (Beast's Mirror, Belle – Bookworm, Rajah).
fn no_play_this_turn_condition(text: &str) -> Option<ConditionExpr> {
    let rest = strip_ci(text.trim(), "you didn't play ")?.trim_start();
    let rest = strip_any_word_local(rest, &["a ", "an "])?.trim_start();
    let (kind, rest) = played_kind_singular(rest)?;
    let rest = strip_prefix_word(rest.trim_start(), "this turn")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(event_count_comparison(
        EventQuery::CountKindPlayedThisTurn { kind },
        ComparisonOp::Equal,
        0,
    ))
}

/// "an opposing character has damage" — the damaged-opponent existence,
/// over the state-filtered query shapes the committed corpus carries (the
/// Wall's exerted-here existence, Pack Tactics' damaged-opponent count).
fn opposing_damaged_condition(text: &str) -> Option<ConditionExpr> {
    if !whole_phrase(text, "an opposing character has damage") {
        return None;
    }
    Some(ConditionExpr::Predicate(Predicate::CardExists(Box::new(CardQuery {
        zone: Zone::Play,
        owner: PlayerRef::Opponent,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: None,
        name: None,
        inks: None,
        cost: None,
        keyword: None,
        state: Some(StateFilter::Damaged),
        stack_position: None,
        stat: None,
        group: None,
        filter_group: None,
        exclude: None,
        at_location: None,
        dynamic_cost: None,
    }))))
}

/// "you don't have a &lt;class&gt; character in play" — the negated existence
/// the committed Bashful and Tiana conditions spell as `Not` over
/// `CardExists`.
fn missing_classification_condition(text: &str) -> Option<ConditionExpr> {
    let rest = strip_ci(text.trim(), "you don't have ")?.trim_start();
    let rest = strip_any_word_local(rest, &["a ", "an "])?.trim_start();
    let (classification, rest) = classification_at(rest)?;
    let rest = strip_prefix_word(rest.trim_start(), "character")?;
    let rest = strip_ci(rest.trim_start(), "in play")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(ConditionExpr::Not(Box::new(ConditionExpr::Predicate(Predicate::CardExists(Box::new(
        CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: Some(vec![classification]),
            name: None,
            inks: None,
            cost: None,
            keyword: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: None,
            at_location: None,
            dynamic_cost: None,
        },
    ))))))
}

/// "you have &lt;n&gt; or more other characters in play" — the counted board
/// threshold the committed Christopher Robin, Stitch, and Lucky trigger
/// conditions carry: a play-zone count that excludes the source.
fn other_characters_threshold_condition(text: &str) -> Option<ConditionExpr> {
    let rest = strip_ci(text.trim(), "you have ")?.trim_start();
    let (count, rest) = count_prefix(rest)?;
    let rest = strip_prefix_word(rest.trim_start(), "or more")?.trim_start();
    let rest = strip_prefix_word(rest, "other")?.trim_start();
    let rest = strip_prefix_word(rest, "characters")?.trim_start();
    let rest = strip_prefix_word(rest, "in play")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(ConditionExpr::Predicate(Predicate::ValueComparison {
        left: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::You,
            card_type: KindFilter::Character,
            not_card_type: None,
            classifications: None,
            name: None,
            inks: None,
            cost: None,
            keyword: None,
            state: None,
            stack_position: None,
            stat: None,
            group: None,
            filter_group: None,
            exclude: Some(Box::new(ReferenceExpr::Source)),
            at_location: None,
            dynamic_cost: None,
        }))))),
        op: ComparisonOp::GreaterOrEqual,
        right: Box::new(ValueExpr::Fixed(count)),
    }))
}

/// Whether the text is exactly `phrase` (case-insensitive), with nothing
/// left over.
fn whole_phrase(text: &str, phrase: &str) -> bool {
    strip_ci(text.trim(), phrase).is_some_and(|rest| rest.trim().is_empty())
}

/// The leading printed count, when the text starts with a positive number.
fn count_prefix(text: &str) -> Option<(i32, &str)> {
    let digits_end = text.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    Some((text[..digits_end].parse::<i32>().ok()?, &text[digits_end..]))
}

/// The played-kind word a counted per-turn condition names, with the text
/// after it.
fn played_kind_plural(text: &str) -> Option<(KindFilter, &str)> {
    for (word, kind) in [
        ("characters", KindFilter::Character),
        ("actions", KindFilter::Action),
        ("songs", KindFilter::Song),
        ("items", KindFilter::Item),
    ] {
        if let Some(rest) = strip_prefix_word(text, word) {
            return Some((kind, rest));
        }
    }
    None
}

/// The played-kind word a negated per-turn condition names behind its
/// article, with the text after it.
fn played_kind_singular(text: &str) -> Option<(KindFilter, &str)> {
    for (word, kind) in [
        ("character", KindFilter::Character),
        ("action", KindFilter::Action),
        ("song", KindFilter::Song),
        ("item", KindFilter::Item),
    ] {
        if let Some(rest) = strip_prefix_word(text, word) {
            return Some((kind, rest));
        }
    }
    None
}

/// The count comparison a per-turn condition states: the event count on
/// the left, the printed threshold on the right.
fn event_count_comparison(query: EventQuery, op: ComparisonOp, count: i32) -> ConditionExpr {
    ConditionExpr::Predicate(Predicate::ValueComparison {
        left: Box::new(ValueExpr::EventCount(query)),
        op,
        right: Box::new(ValueExpr::Fixed(count)),
    })
}

/// The boundary condition's flat composition: the prefix's player scoping
/// first, then the printed condition's conjuncts — the committed flat
/// `All` shape (Tiana), never a nested conjunction.
fn flat_conjunction(scope: ConditionExpr, clause: ConditionExpr) -> ConditionExpr {
    let mut conjuncts = vec![scope];
    match clause {
        ConditionExpr::All(more) => conjuncts.extend(more),
        other => conjuncts.push(other),
    }
    ConditionExpr::All(conjuncts)
}

/// The "whenever you play a/an ..." family: a kind, or a classified,
/// cost-narrowed, or named character.
#[allow(clippy::too_many_lines)] // one arm per play-wording family
fn play_trigger_prefix(
    text: &str,
) -> Option<(Vec<TriggerExpr>, Option<ConditionExpr>, ConditionTiming, String)> {
    let rest = strip_any_word_local(text, &["whenever you play a ", "whenever you play an "])?;
    let rest = rest.trim_start();
    let played = |kind: KindFilter, filter: Option<PlayedCardFilter>| {
        vec![TriggerExpr::CardPlayed { kind, player: PlayerRef::You, filter }]
    };
    if let Some(rest) = strip_prefix_word(rest, "song") {
        return Some((
            played(KindFilter::Song, None),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "action") {
        return Some((
            played(KindFilter::Action, None),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "item") {
        return Some((
            played(KindFilter::Item, None),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    let filtered = |filter: PlayedCardFilter, rest: String| {
        (played(KindFilter::Character, Some(filter)), None, ConditionTiming::AtTrigger, rest)
    };
    // "this character or another <class> character": the watcher's own play
    // or a classified one (Sneezy - Very Allergic).
    if let Some(rest) = strip_prefix_word(rest, "this character or another") {
        let (classification, rest) = classification_at(rest.trim_start())?;
        let rest = strip_prefix_word(rest.trim_start(), "character")?;
        return Some((
            played(
                KindFilter::Character,
                Some(PlayedCardFilter {
                    source: PlayedCardSource::Any,
                    classifications: Some(vec![classification]),
                    name: None,
                    cost: None,
                    stat: None,
                    play: None,
                }),
            ),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some((classification, rest)) = classification_at(rest) {
        let rest = strip_prefix_word(rest.trim_start(), "character")?;
        return Some(filtered(
            PlayedCardFilter {
                source: PlayedCardSource::Any,
                classifications: Some(vec![classification]),
                name: None,
                cost: None,
                stat: None,
                play: None,
            },
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "character with cost") {
        let rest = rest.trim_start();
        let digits_end = rest.find(|ch: char| !ch.is_ascii_digit())?;
        let value = rest[..digits_end].parse::<u8>().ok()?;
        let rest = strip_prefix_word(rest[digits_end..].trim_start(), "or less")?;
        return Some(filtered(
            PlayedCardFilter {
                source: PlayedCardSource::Any,
                classifications: None,
                name: None,
                cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value }),
                stat: None,
                play: None,
            },
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "character named") {
        let rest = rest.trim_start();
        let end = find_ci(rest, ",")?;
        let candidate = rest[..end].trim();
        if candidate.is_empty()
            || !candidate.chars().all(|ch: char| {
                ch.is_alphanumeric() || ch == ' ' || ch == '\'' || ch == '\u{2019}' || ch == '-'
            })
        {
            return None;
        }
        return Some(filtered(
            PlayedCardFilter {
                source: PlayedCardSource::Any,
                classifications: None,
                name: Some(NameFilter {
                    name: candidate.to_owned(),
                    mode: NameMatchMode::PrintedName,
                }),
                cost: None,
                stat: None,
                play: None,
            },
            at_trigger_boundary(&rest[end..])?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "another character") {
        return Some((
            played(
                KindFilter::Character,
                Some(PlayedCardFilter {
                    source: PlayedCardSource::Any,
                    classifications: None,
                    name: None,
                    cost: None,
                    stat: None,
                    play: None,
                }),
            ),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    if let Some(rest) = strip_prefix_word(rest, "character") {
        return Some((
            played(KindFilter::Character, None),
            None,
            ConditionTiming::AtTrigger,
            at_trigger_boundary(rest)?,
        ));
    }
    None
}

/// The trigger prefix (or prefixes, joined by "and") an ability text starts
/// with, plus the effect text after the final comma. "During your turn"
/// becomes the controller-active condition; the banish-in-challenge wording
/// the committed corpus encodes keeps its intervening evaluation.
#[allow(clippy::too_many_lines)] // prefix loop, continuation, and suffix handling
fn parse_trigger(text: &str) -> Option<ParsedTrigger> {
    let mut occurrences: Vec<TriggerExpr> = Vec::new();
    let mut condition: Option<ConditionExpr> = None;
    let mut condition_timing = ConditionTiming::AtTrigger;
    // Owned text: the prefix parsers return owned remainders, so loop state
    // must not borrow from a previous iteration's locals.
    let mut rest = text.to_owned();
    let mut usage_policy = UsagePolicy::default();
    loop {
        let (turn_scoped, once_prefix, after_prefix) = if let Some(after) =
            strip_ci(&rest, "once during your turn, ").map(str::trim_start).map(str::to_owned)
        {
            (true, true, Some(after))
        } else if let Some(after) =
            strip_ci(&rest, "during your turn, ").map(str::trim_start).map(str::to_owned)
        {
            (true, false, Some(after))
        } else {
            (false, false, None)
        };
        if let Some(after) = after_prefix {
            rest = after;
        }
        if once_prefix {
            usage_policy = UsagePolicy::OncePerTurn;
        }
        let (trigger, prefix_condition, prefix_timing, after) = one_trigger_prefix(&rest)?;
        // The trigger prefix's remainder must start at its comma boundary
        // (or continue with an "and"-joined second trigger): a qualifier
        // the prefix parser did not consume ("whenever this character
        // quests while he has 5 {S} or more") would be silently dropped by
        // an effect matcher that finds its verb later in the clause.
        let after = trigger_boundary(&after)?;
        rest.clone_from(&after.trim_start().to_owned());
        if let Some(prefix_condition) = prefix_condition {
            condition = Some(prefix_condition);
            // A prefix condition's timing travels with it: the named-pair
            // quest condition is evaluated when the effect resolves
            // (Intervening), the committed huey-savvy-nephew shape. The
            // turn-scoped arm below owns the timing for its own condition.
            if prefix_timing == ConditionTiming::Intervening {
                condition_timing = ConditionTiming::Intervening;
            }
        }
        if turn_scoped {
            condition = Some(ConditionExpr::Predicate(Predicate::ControllerIsActive));
            condition_timing = if prefix_timing == ConditionTiming::Intervening {
                ConditionTiming::Intervening
            } else {
                ConditionTiming::AtTrigger
            };
        }
        occurrences.extend(trigger);
        match strip_word(&rest, "and").map(str::trim_start).map(str::to_owned) {
            Some(after_and) => rest = after_and,
            None => break,
        }
    }
    if occurrences.len() > 3 {
        return None;
    }
    let trimmed = rest.trim_start();
    let trimmed = trimmed.strip_prefix(',').unwrap_or(trimmed).trim_start();
    // A turn boundary's printed condition: "if <condition>, " between the
    // boundary prefix and the effect. It composes flat with the prefix's
    // player scoping and is evaluated when the trigger queues — the
    // canonical AtTrigger composition the change's engine tests pin. A
    // condition outside the pinned families refuses: it gates whether the
    // ability queues at all, so a guessed shape would silently change
    // when the ability fires.
    let boundary_clause =
        if matches!(occurrences.first(), Some(TriggerExpr::StartOfTurn | TriggerExpr::EndOfTurn))
            && strip_ci(trimmed, "if ").is_some()
        {
            Some(boundary_condition_clause(trimmed)?)
        } else {
            None
        };
    // The Shift continuation is optional: a play trigger without one passes
    // through untouched.
    let has_shift_continuation = [
        "if you used shift to play them",
        "if you used shift to play it",
        "if you used shift to play him",
        "if you used shift to play her",
    ]
    .iter()
    .any(|phrase| strip_prefix_word(trimmed, phrase).is_some());
    let (mut trimmed, mut occurrences) = if has_shift_continuation {
        played_via_continuation(trimmed, occurrences)?
    } else {
        (trimmed.to_owned(), occurrences)
    };
    if let Some((clause_condition, effect_text)) = boundary_clause {
        condition = Some(match condition.take() {
            Some(scope) => flat_conjunction(scope, clause_condition),
            None => clause_condition,
        });
        trimmed = effect_text;
    }
    let (suffix_policy, rest) = usage_policy_suffix(&trimmed);
    let usage_policy =
        if usage_policy == UsagePolicy::OncePerTurn { usage_policy } else { suffix_policy };
    let trigger = occurrences.remove(0);
    Some(ParsedTrigger {
        trigger,
        extra: occurrences,
        condition,
        condition_timing,
        usage_policy,
        rest,
    })
}

/// A play trigger's "if you used Shift to play them" continuation moves the
/// condition into the played-card filter (the event-provenance form the
/// committed corpus uses), never into the effect.
fn played_via_continuation(
    rest: &str,
    mut occurrences: Vec<TriggerExpr>,
) -> Option<(String, Vec<TriggerExpr>)> {
    let after = strip_prefix_word(rest, "if you used shift to play them")
        .or_else(|| strip_prefix_word(rest, "if you used shift to play it"))
        .or_else(|| strip_prefix_word(rest, "if you used shift to play him"))
        .or_else(|| strip_prefix_word(rest, "if you used shift to play her"))?;
    let trigger = occurrences.last_mut()?;
    let TriggerExpr::CardPlayed { filter, .. } = trigger else { return None };
    let mut played_filter = filter.take().unwrap_or(PlayedCardFilter {
        source: PlayedCardSource::Any,
        classifications: None,
        name: None,
        cost: None,
        stat: None,
        play: None,
    });
    played_filter.play = Some(PlayOptionFilter::Shift);
    *filter = Some(played_filter);
    let rest = after.trim_start().strip_prefix(',').unwrap_or(after.trim_start()).trim_start();
    Some((rest.to_owned(), occurrences))
}

/// The usage policy a trailing "once per turn" clause states.
fn usage_policy_suffix(rest: &str) -> (UsagePolicy, String) {
    if let Some(position) = find_ci(rest, "once per turn") {
        let head = rest[..position].trim_end();
        let tail = rest[position + "once per turn".len()..].trim();
        if tail.is_empty() {
            let head = head.strip_suffix(',').unwrap_or(head).trim_end();
            return (UsagePolicy::OncePerTurn, head.to_owned());
        }
    }
    (UsagePolicy::default(), rest.to_owned())
}

/// The effect text's strict composition: every non-reminder clause must
/// match a pattern, in printed order, through the shared composer's strict
/// mode. Conditional ("if ...") clauses refuse: the committed corpus reads
/// their conditions through intervening timing and bindings no template
/// synthesizes.
fn strict_effect(text: &str) -> Option<EffectExpr> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    encode_steps(crate::draft::compose_effect(text, true)?)
}

/// The typed effect a composed step list spells as: one step stands alone,
/// several compose in written order.
fn encode_steps(steps: Vec<EffectExpr>) -> Option<EffectExpr> {
    match steps.len() {
        0 => None,
        1 => steps.into_iter().next(),
        _ => Some(EffectExpr::Sequence(steps)),
    }
}

/// Whitespace-collapsed text: the research sources wrap lines mid-wording,
/// and every matcher works on single-spaced text.
fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The any-character query a challenge prevention's challenger side names.
fn any_characters_query() -> CardQuery {
    CardQuery {
        zone: Zone::Play,
        owner: PlayerRef::Any,
        card_type: KindFilter::Character,
        not_card_type: None,
        classifications: None,
        name: None,
        inks: None,
        cost: None,
        keyword: None,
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

/// The first of `words` whose whole word starts the text, trimmed. Both
/// word-shaped entries and phrases with a trailing space work: the phrase's
/// own space is its boundary.
fn strip_any_word_local<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        if word.ends_with(' ') {
            strip_ci(text, word).map(str::trim_start)
        } else {
            strip_prefix_word(text, word).map(str::trim_start)
        }
    })
}

/// The first of `words` (comma-terminated prefixes) that starts the text.
fn strip_prefix_word_any<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| strip_prefix_word(text, word).map(str::trim_start))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_core::expression::{
        BindingId, DestinationOwner, GroupFilter, Keyword, ModifierCharacteristic,
        ModifierOperation, ObjectRef, ObjectTarget, Placement, Quantity, RevealSource,
        SelectionVisibility,
    };

    fn triggered_text(name: &str, text: &str) -> Option<TriggeredAbility> {
        match exact_ability(name, UnencodedAbilityKind::Triggered, text) {
            Some(AbilityExpr::Triggered(ability)) => Some(*ability),
            _ => None,
        }
    }

    fn static_text(name: &str, text: &str) -> Option<StaticAbility> {
        match exact_ability(name, UnencodedAbilityKind::Static, text) {
            Some(AbilityExpr::Static(ability)) => Some(*ability),
            _ => None,
        }
    }

    #[test]
    fn a_play_trigger_qualifier_refuses_instead_of_widening() {
        // Regression: "a character with Bodyguard" used to draft as a bare
        // character-play trigger, silently dropping the qualifier the play
        // vocabulary cannot express (minnie-mouse-musical-artist).
        assert!(triggered_text(
            "ENTOURAGE",
            "Whenever you play a character with Bodyguard, you may remove up to 2 damage from chosen character.",
        )
        .is_none());
    }

    #[test]
    fn a_trigger_led_action_effect_refuses_instead_of_dropping_the_trigger() {
        // Regression: the action's floating-trigger wording used to draft as
        // a bare lore gain on resolution (99-puppies).
        assert!(exact_effect("Whenever one of your characters quests this turn,\ngain 1 lore.",)
            .is_none());
    }

    #[test]
    fn a_trigger_qualifier_refuses_instead_of_being_dropped() {
        // Regression: "while he has 5 {S} or more" gated the quest trigger
        // (pete-born-to-cheat); the prefix parser consumed only "whenever
        // this character quests" and the effect matcher then found "return"
        // later in the clause, silently dropping the condition.
        assert!(triggered_text(
            "I CLOBBER YOU!",
            "Whenever this character quests while he has 5 {S} or more, return chosen character with 2 {S} or less to their player's hand.",
        )
        .is_none());
    }

    #[test]
    fn a_mode_header_composes_the_choice_instead_of_sequencing_the_modes() {
        // Task 2.1 of extend-draft-templates-modal-effects: the mode-header
        // family claims "Choose one:" and synthesizes ChooseOne
        // (make-the-potion's shape). The regression this test used to pin —
        // the header refusing — is superseded: composing the modes as a
        // sequence would still be wrong, and the choice synthesizes instead.
        let effect = exact_effect(
            "Choose one:\n• Banish chosen item.\n• Deal 2 damage to chosen damaged character.",
        )
        .expect("the mode header composes");
        let EffectExpr::ChooseOne { modes, .. } = effect else {
            panic!("the header composes a choice: {effect:?}");
        };
        assert_eq!(modes.len(), 2, "one mode per bullet: {modes:?}");
        assert!(matches!(modes[0], EffectExpr::Banish { .. }), "{:?}", modes[0]);
        assert!(matches!(modes[1], EffectExpr::DealDamage { .. }), "{:?}", modes[1]);
    }

    #[test]
    fn a_selection_quantity_wording_is_not_a_mode_header() {
        // "Choose up to 3 cards from your deck." states a selection quantity,
        // not a mode choice: no colon, no bullets (it-calls-me's wording).
        // The claimed header must head the text and end in a colon, so this
        // stays unclaimed.
        assert!(exact_effect("Choose up to 3 cards from your deck.").is_none());
        // "Choose one of your characters" names an object, not a mode header
        // (ratigan's wording).
        assert!(exact_effect("Choose one of your characters and ready them.").is_none());
    }

    #[test]
    fn a_choose_up_to_header_composes_the_modes_with_the_quantity() {
        let effect =
            exact_effect("Choose up to 2:\n• Gain 1 lore.\n• Draw a card.").expect("match");
        let EffectExpr::ChooseModes { modes, quantity, .. } = effect else {
            panic!("the header composes a multi-mode choice: {effect:?}");
        };
        assert_eq!(modes.len(), 2, "{modes:?}");
        assert_eq!(quantity, Quantity::UpTo(2));
    }

    #[test]
    fn a_choose_any_number_header_composes_the_modes() {
        let effect =
            exact_effect("Choose any number:\n• Gain 1 lore.\n• Draw a card.").expect("match");
        let EffectExpr::ChooseModes { modes, quantity, .. } = effect else {
            panic!("the header composes a multi-mode choice: {effect:?}");
        };
        assert_eq!(modes.len(), 2, "{modes:?}");
        assert_eq!(quantity, Quantity::AnyNumber);
    }

    #[test]
    fn a_you_may_mode_header_wraps_the_choice_in_optional() {
        // The simba-fighting-prince/camilo-madrigal-prankster shape: the
        // "you may " prefix makes the whole choice optional.
        let effect =
            exact_effect("You may choose one:\n• Gain 1 lore.\n• Draw a card.").expect("match");
        let EffectExpr::Optional { effect, bind_outcome } = effect else {
            panic!("the you-may header wraps the choice: {effect:?}");
        };
        assert!(bind_outcome.is_none());
        assert!(matches!(*effect, EffectExpr::ChooseOne { .. }), "{:?}", *effect);
    }

    #[test]
    fn a_partial_mode_match_refuses_the_whole_ability() {
        // Task 2.2's all-or-nothing rule: one composable mode beside one the
        // vocabulary cannot compose refuses the whole ability — a partial
        // choice would silently narrow the printed options.
        assert!(exact_effect(
            "Choose one:\n• Gain 1 lore.\n• This character deals 2 damage to each character."
        )
        .is_none());
        // The you-may wrapper is no thinner than the choice.
        assert!(exact_effect(
            "You may choose one:\n• Gain 1 lore.\n• This character deals 2 damage to each character."
        )
        .is_none());
        // A header with no bullets states no modes at all.
        assert!(exact_effect("Choose one:").is_none());
        // Text between the header and the first bullet is not a mode.
        assert!(exact_effect("Choose one: do the thing\n• Gain 1 lore.").is_none());
    }

    #[test]
    fn a_play_trigger_with_a_draw_composes_a_triggered_ability() {
        let ability =
            triggered_text("DRAW", "When you play this character, draw a card.").expect("match");
        assert_eq!(ability.trigger, TriggerExpr::ThisCardPlayed);
        assert_eq!(ability.condition, None);
        assert_eq!(ability.condition_timing, ConditionTiming::AtTrigger);
        assert!(matches!(ability.effect, EffectExpr::Draw { .. }));
        assert_eq!(ability.usage_policy, UsagePolicy::Unlimited);
    }

    #[test]
    fn an_optional_effect_wraps_in_optional() {
        let ability = triggered_text(
            "CHANCE",
            "If you used Shift to play this character, you may draw 2 cards.",
        )
        .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::PlayedVia(PlayOptionFilter::Shift)))
        );
        assert!(matches!(ability.effect, EffectExpr::Optional { .. }));
    }

    #[test]
    fn the_banish_in_challenge_prefix_sets_the_intervening_turn_condition() {
        let ability = triggered_text(
            "PIRATE",
            "During your turn, whenever this character banishes another character in a challenge, you gain 2 lore.",
        )
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::Banisher,
                filter: None,
            }
        );
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive))
        );
        assert_eq!(ability.condition_timing, ConditionTiming::Intervening);
    }

    #[test]
    fn a_dual_trigger_prefix_yields_two_occurrences() {
        let ability = triggered_text(
            "DOUBLE",
            "When you play this character and when he leaves play, gain 2 lore.",
        )
        .expect("match");
        assert_eq!(ability.trigger, TriggerExpr::ThisCardPlayed);
        // "Leaves play" queues on banishment and on departure, the corpus's
        // two-occurrence shape.
        assert_eq!(
            ability.triggers,
            vec![
                TriggerExpr::CharacterBanished {
                    filter: BanishedCardFilter {
                        source: BanishedCardSource::Source,
                        owner: None,
                        keyword: None,
                        classifications: None,
                        name: None,
                    },
                },
                TriggerExpr::CardLeftPlay {
                    card: Some(Box::new(ReferenceExpr::Source)),
                    player: None,
                },
            ]
        );
    }

    #[test]
    fn a_partial_effect_refuses() {
        // The second sentence has no pattern; a partial encoding would drop
        // printed behavior.
        assert!(triggered_text(
            "PARTIAL",
            "When you play this character, draw a card. Put one into your hand."
        )
        .is_none());
    }

    #[test]
    fn a_second_action_trigger_carries_the_event_count_condition() {
        let ability = triggered_text(
            "SECOND",
            "Whenever you play a second action in a turn, this character gets +2 {L} this turn.",
        )
        .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left: Box::new(ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn {
                    kind: KindFilter::Action,
                })),
                op: ComparisonOp::GreaterOrEqual,
                right: Box::new(ValueExpr::Fixed(2)),
            }))
        );
        assert!(matches!(
            ability.effect,
            EffectExpr::ApplyModifier { target: ObjectRef::ThisCard, .. }
        ));
    }

    #[test]
    fn a_start_of_each_opponents_turn_boundary_scopes_to_the_negated_predicate() {
        let ability =
            triggered_text("MISCHIEF", "At the start of each opponent's turn, gain 1 lore.")
                .expect("match");
        assert_eq!(ability.trigger, TriggerExpr::StartOfTurn);
        assert_eq!(ability.condition, Some(opponents_turn_scope()));
        assert_eq!(ability.condition_timing, ConditionTiming::AtTrigger);
    }

    #[test]
    fn an_end_of_each_opponents_turn_boundary_scopes_to_the_negated_predicate() {
        let ability = triggered_text("WATCH", "At the end of each opponent's turn, gain 1 lore.")
            .expect("match");
        assert_eq!(ability.trigger, TriggerExpr::EndOfTurn);
        assert_eq!(ability.condition, Some(opponents_turn_scope()));
        assert_eq!(ability.condition_timing, ConditionTiming::AtTrigger);
    }

    #[test]
    fn an_exerted_state_condition_composes_with_the_turn_scope() {
        let ability = triggered_text(
            "RESTLESS",
            "At the end of your turn, if this character is exerted, gain 1 lore.",
        )
        .expect("match");
        assert_eq!(ability.trigger, TriggerExpr::EndOfTurn);
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::All(vec![
                ConditionExpr::Predicate(Predicate::ControllerIsActive),
                ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted)),
            ]))
        );
        assert_eq!(ability.condition_timing, ConditionTiming::AtTrigger);
    }

    #[test]
    fn a_per_turn_played_count_condition_carries_the_threshold_comparison() {
        // The wording the change's engine tests pin ("if you played 2 or
        // more characters this turn"), read from the play events the log
        // records; the scoping stays the flat conjunction's first term.
        let ability = triggered_text(
            "MUSTER",
            "At the end of your turn, if you played 2 or more characters this turn, gain 1 lore.",
        )
        .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::All(vec![
                ConditionExpr::Predicate(Predicate::ControllerIsActive),
                event_count_comparison(
                    EventQuery::CountKindPlayedThisTurn { kind: KindFilter::Character },
                    ComparisonOp::GreaterOrEqual,
                    2,
                ),
            ]))
        );
    }

    #[test]
    fn a_negated_per_turn_count_condition_carries_the_zero_comparison() {
        // "Didn't play" reads as the count-equals-zero comparison the
        // committed zero shapes spell (Beast's Mirror, Rajah).
        let ability = triggered_text(
            "SILENCE",
            "At the end of your turn, if you didn't play a song this turn, gain 1 lore.",
        )
        .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::All(vec![
                ConditionExpr::Predicate(Predicate::ControllerIsActive),
                event_count_comparison(
                    EventQuery::CountKindPlayedThisTurn { kind: KindFilter::Song },
                    ComparisonOp::Equal,
                    0,
                ),
            ]))
        );
    }

    #[test]
    fn an_opposing_damaged_character_condition_carries_the_state_query() {
        // The vision-slab wording: the damaged-opponent existence, composed
        // with the turn scope.
        let ability = triggered_text(
            "DANGER REVEALED",
            "At the start of your turn, if an opposing character has damage, gain 1 lore.",
        )
        .expect("match");
        let conjuncts = boundary_conjuncts(&ability);
        assert_eq!(conjuncts[0], ConditionExpr::Predicate(Predicate::ControllerIsActive));
        let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = conjuncts.get(1) else {
            panic!("existence conjunct expected");
        };
        assert_eq!(query.owner, PlayerRef::Opponent);
        assert_eq!(query.state, Some(StateFilter::Damaged));
        assert!(matches!(ability.effect, EffectExpr::GainLore { .. }));
    }

    #[test]
    fn a_negated_classified_existence_condition_joins_the_conjunction() {
        // The mr-smee compound condition, flat in the committed Tiana
        // shape: scoping, exerted state, then the `Not` existence.
        let ability = triggered_text(
            "GRUMBLE",
            "At the end of your turn, if this character is exerted and you don't have a Captain character in play, gain 1 lore.",
        )
        .expect("match");
        let conjuncts = boundary_conjuncts(&ability);
        assert_eq!(
            conjuncts[1],
            ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Exerted))
        );
        let Some(ConditionExpr::Not(negated)) = conjuncts.get(2) else {
            panic!("negated existence conjunct expected");
        };
        let ConditionExpr::Predicate(Predicate::CardExists(query)) = negated.as_ref() else {
            panic!("card-exists expected");
        };
        assert_eq!(query.owner, PlayerRef::You);
        assert_eq!(query.card_type, KindFilter::Character);
        assert_eq!(
            query.classifications.as_deref(),
            Some(&[Classification::from_unchecked("Captain".to_owned())][..])
        );
    }

    #[test]
    fn an_other_characters_threshold_condition_carries_the_counted_query() {
        // The committed Christopher Robin / Stitch / Lucky trigger-condition
        // shape: a play-zone count that excludes the source.
        let ability = triggered_text(
            "POPULAR",
            "At the end of your turn, if you have 2 or more other characters in play, gain 1 lore.",
        )
        .expect("match");
        let conjuncts = boundary_conjuncts(&ability);
        let Some(ConditionExpr::Predicate(Predicate::ValueComparison { left, op, right })) =
            conjuncts.get(1)
        else {
            panic!("value comparison expected");
        };
        let ValueExpr::Count(source) = left.as_ref() else {
            panic!("count value expected");
        };
        let CountSource::Query(query) = source.as_ref() else {
            panic!("query count expected");
        };
        assert_eq!(query.owner, PlayerRef::You);
        assert_eq!(query.exclude, Some(Box::new(ReferenceExpr::Source)));
        assert_eq!(*op, ComparisonOp::GreaterOrEqual);
        assert_eq!(right.as_ref(), &ValueExpr::Fixed(2));
    }

    /// The boundary condition's conjuncts: the flat `All` the printed
    /// condition composes into, scoped to the controller's turn.
    fn boundary_conjuncts(ability: &TriggeredAbility) -> &[ConditionExpr] {
        let Some(ConditionExpr::All(conjuncts)) = &ability.condition else {
            panic!("flat conjunction expected");
        };
        conjuncts
    }

    #[test]
    fn unknown_boundary_condition_shapes_refuse() {
        // The Beast – Tragic Hero if/otherwise shape is an effect-level
        // conditional the committed encoding reads through `If`; the Flynn
        // comparative threshold needs the max-stat reading no committed
        // condition pins; the location "here" gate belongs to the
        // locations family. Each refuses rather than guessing.
        assert!(triggered_text(
            "IT'S BETTER THIS WAY",
            "At the start of your turn, if this character has no damage, draw a card. \
             Otherwise, he gets +4 {S} this turn.",
        )
        .is_none());
        assert!(triggered_text(
            "NARROW ADVANTAGE",
            "At the start of your turn, if you have a character in play with more {S} \
             than each opposing character, gain 3 lore.",
        )
        .is_none());
        assert!(triggered_text(
            "OUR HOME",
            "At the start of your turn, if you have a character here gain 1 lore.",
        )
        .is_none());
    }

    #[test]
    fn boundary_conditions_beyond_the_pinned_shapes_refuse() {
        // A threshold over a classified count, an unqualified ("not
        // other") count, and an "or"-joined pair have no committed
        // condition shape; each refuses rather than widening the family.
        assert!(triggered_text(
            "BROOMS",
            "At the end of your turn, if you have 2 or more other Broom characters in play, \
             gain 1 lore.",
        )
        .is_none());
        assert!(triggered_text(
            "CROWD",
            "At the end of your turn, if you have 2 or more characters in play, gain 1 lore.",
        )
        .is_none());
        assert!(triggered_text(
            "EITHER",
            "At the end of your turn, if this character is exerted or you have no cards in \
             your hand, gain 1 lore.",
        )
        .is_none());
    }

    #[test]
    fn turn_boundary_wordings_with_uncovered_clauses_refuse() {
        // The conditions parse but the effect clauses are outside the
        // shared composer's vocabulary: a self-targeted banish, damage, or
        // damage removal, and the "another chosen ... of yours" ready, are
        // shapes the committed corpus encodes with references and
        // optionality no template synthesizes. The opponent-turn window
        // wording's trigger is the inner draw event (the task 1.2
        // convention), which no trigger prefix covers yet.
        assert!(triggered_text(
            "STOLEN AWAY",
            "At the end of your turn, if you didn't play a song this turn, banish this character.",
        )
        .is_none());
        assert!(triggered_text(
            "I'LL CHECK IT OUT",
            "At the end of your turn, if this character is exerted, you may ready another \
             chosen character of yours.",
        )
        .is_none());
        assert!(triggered_text(
            "OH DEAR, DEAR, DEAR",
            "At the end of your turn, if this character is exerted and you don't have a \
             Captain character in play, deal 1 damage to this character.",
        )
        .is_none());
        assert!(triggered_text(
            "GUARD DOG",
            "At the start of your turn, remove up to 3 damage from this character.",
        )
        .is_none());
        assert!(triggered_text(
            "ODD JOB",
            "During each opponent's turn, whenever they draw a card while this character is \
             exerted, you may draw a card.",
        )
        .is_none());
    }

    #[test]
    fn a_location_while_here_stat_static_scopes_the_query_to_the_source() {
        let ability = static_text("PRIDE", "Characters get +2 {W} while here.").expect("match");
        let StaticModifier::Characteristic { target, .. } = &ability.modifier else {
            panic!("characteristic expected");
        };
        let StaticTarget::Query(query) = target else { panic!("query target expected") };
        assert_eq!(query.at_location, Some(AtLocationFilter::Source));
        assert_eq!(query.owner, PlayerRef::Any);
    }

    #[test]
    fn a_your_other_characters_keyword_grant_excludes_the_source() {
        let ability = static_text("ADVICE", "Your other characters gain Support.").expect("match");
        let StaticModifier::GrantKeyword { target, .. } = &ability.modifier else {
            panic!("keyword grant expected");
        };
        let StaticTarget::Query(query) = target else { panic!("query target expected") };
        assert_eq!(query.exclude, Some(Box::new(ReferenceExpr::Source)));
        assert_eq!(query.owner, PlayerRef::You);
    }

    #[test]
    fn a_multi_keyword_grant_composes_one_static() {
        let ability =
            static_text("MIST", "Characters gain Ward and Evasive while here.").expect("match");
        let StaticModifier::GrantKeywords { target, keywords } = &ability.modifier else {
            panic!("multi keyword grant expected");
        };
        assert_eq!(keywords.len(), 2);
        let StaticTarget::Query(query) = target else { panic!("query target expected") };
        assert_eq!(query.at_location, Some(AtLocationFilter::Source));
    }

    #[test]
    fn a_conditional_static_refuses_unknown_while_shapes() {
        // The strength-threshold family is committed-precedented (pain-
        // underworld-imp), but only over strength with an "or more"
        // comparison: another characteristic's threshold and a weaker-than
        // comparison refuse rather than generalize without precedent.
        assert!(static_text("WHAT", "While this character has 10 {W} or more, she gets +4 {L}.")
            .is_none());
        assert!(static_text("WHAT", "While this character has 10 {S} or less, she gets +4 {L}.")
            .is_none());
    }

    #[test]
    fn a_strength_threshold_condition_carries_the_value_comparison() {
        // Regression family: the committed pain-underworld-imp shape used to
        // refuse outright, leaving the oracle unverified for the whole
        // strength-threshold static family.
        let ability = static_text("IMP", "While this character has 5 {S} or more, he gets +2 {L}.")
            .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left: Box::new(ValueExpr::Stat {
                    characteristic: Characteristic::Strength,
                    of: Box::new(ReferenceExpr::Source),
                }),
                op: ComparisonOp::GreaterOrEqual,
                right: Box::new(ValueExpr::Fixed(5)),
            }))
        );
        let StaticModifier::Characteristic { target, characteristic, operation, amount } =
            &ability.modifier
        else {
            panic!("characteristic expected");
        };
        assert!(matches!(target, StaticTarget::Source));
        assert_eq!(*characteristic, ModifierCharacteristic::Lore);
        assert_eq!(*operation, ModifierOperation::Add);
        assert_eq!(**amount, ValueExpr::Fixed(2));
    }

    #[test]
    fn an_undamaged_condition_carries_the_state_filter() {
        // Committed chi-fu-imperial-advisor shape. The positive "has damage"
        // form has no committed instance and refuses (scroop-backstabber
        // stays a placeholder).
        let ability =
            static_text("CAUTIOUS", "While this character has no damage, he gets +2 {L}.")
                .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::SourceState(StateFilter::Undamaged)))
        );
        assert!(static_text("BRUTE", "While this character has damage, he gets +3 {S}.").is_none());
    }

    #[test]
    fn a_named_existence_condition_carries_the_card_exists_predicate() {
        // Committed rapunzel-appreciative-artist shape: the condition's
        // query names the printed name and excludes nothing.
        let ability = static_text(
            "TINK",
            "While you have a character named Tinker Bell in play, this character gets +2 {S}.",
        )
        .expect("match");
        let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = &ability.condition
        else {
            panic!("card-exists condition expected");
        };
        assert_eq!(query.owner, PlayerRef::You);
        assert_eq!(query.card_type, KindFilter::Character);
        assert_eq!(query.name.as_ref().map(|name| name.name.as_str()), Some("Tinker Bell"));
        assert_eq!(query.exclude, None);
        assert!(matches!(&ability.modifier, StaticModifier::Characteristic { .. }));
    }

    #[test]
    fn a_classified_existence_condition_keeps_the_classification_and_exclusion() {
        // The committed starkey-hooks-henchman ("a Captain character") and
        // anna-braving-the-storm ("another Hero character") shapes.
        let classified = static_text(
            "CAPTAIN",
            "While you have a Captain character in play, this character gets +1 {L}.",
        )
        .expect("match");
        let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = &classified.condition
        else {
            panic!("card-exists condition expected");
        };
        assert_eq!(
            query.classifications.as_deref(),
            Some(&[Classification::from_unchecked("Captain".to_owned())][..])
        );
        assert_eq!(query.exclude, None);
        let another = static_text(
            "READY",
            "If you have another Hero character in play, this character gets +1 {L}.",
        )
        .expect("match");
        let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = &another.condition
        else {
            panic!("card-exists condition expected");
        };
        assert_eq!(
            query.classifications.as_deref(),
            Some(&[Classification::from_unchecked("Hero".to_owned())][..])
        );
        assert_eq!(query.exclude, Some(Box::new(ReferenceExpr::Source)));
    }

    #[test]
    fn a_counted_existence_condition_refuses_without_precedent() {
        // "N or more <characters> in play" has no committed character-static
        // instance (the committed counted conditions count inkwell cards and
        // items), so piglet-pooh-pirate-captain and yen-sid stay
        // placeholders rather than guessing the count's shape.
        assert!(static_text(
            "CAPTAIN!",
            "While you have 2 or more other characters in play, this character gets +2 {L}."
        )
        .is_none());
        assert!(static_text(
            "ARCANE STUDY",
            "While you have 2 or more Broom characters in play, this character gets +2 {L}."
        )
        .is_none());
    }

    #[test]
    fn an_item_existence_condition_refuses_without_precedent() {
        // "an item in play" conditions exist in the committed corpus only
        // with a compound keyword grant (noi-orphaned-thief); the bare item
        // arm is not landed.
        assert!(static_text(
            "THIEF",
            "While you have an item in play, this character gains Resist +1."
        )
        .is_none());
    }

    #[test]
    fn a_named_subject_static_targets_the_printed_name() {
        // Committed flotsam-ursulas-spy shape ("gain Rush") and the stat
        // spelling the pending EERIE PAIR pair uses.
        let grant = static_text("PAIR", "Your characters named Flotsam gain Ward.").expect("match");
        let StaticModifier::GrantKeyword { target, keyword } = &grant.modifier else {
            panic!("keyword grant expected");
        };
        assert_eq!(*keyword, Keyword::Ward);
        let StaticTarget::Query(query) = target else { panic!("query target expected") };
        assert_eq!(query.name.as_ref().map(|name| name.name.as_str()), Some("Flotsam"));
        assert_eq!(query.owner, PlayerRef::You);
        assert_eq!(query.exclude, None);
        let stat = static_text("PAIR", "Your characters named Jetsam get +3 {S}.").expect("match");
        let StaticModifier::Characteristic { target, .. } = &stat.modifier else {
            panic!("characteristic expected");
        };
        let StaticTarget::Query(query) = target else { panic!("query target expected") };
        assert_eq!(query.name.as_ref().map(|name| name.name.as_str()), Some("Jetsam"));
    }

    #[test]
    fn a_bare_named_subject_refuses_instead_of_guessing_the_owner() {
        // Every committed named static reads "your characters named"; a
        // subject without the possessive has no committed owner to encode.
        assert!(static_text("LOSS", "Characters named Peter Pan lose Evasive.").is_none());
        assert!(static_text("PAIR", "Characters named Jetsam get +3 {S}.").is_none());
    }

    #[test]
    fn an_exclusion_named_subject_refuses() {
        // "your other characters named X" combines the exclusion with a
        // name filter; no committed instance pins that shape.
        assert!(static_text("PAIR", "Your other characters named Jetsam get +3 {S}.").is_none());
    }

    #[test]
    fn a_for_each_trailing_stat_counts_the_named_kind() {
        // Committed tamatoa-so-shiny shape with the item kind; the pending
        // LET'S TAKE A LOOK wording is the same arm over locations.
        let item =
            static_text("GLAM", "This character gets +1 {L} for each item you have in play.")
                .expect("match");
        let StaticModifier::Characteristic { amount, .. } = &item.modifier else {
            panic!("characteristic expected");
        };
        assert_eq!(
            **amount,
            ValueExpr::Count(Box::new(CountSource::Query(Box::new(CardQuery {
                zone: Zone::Play,
                owner: PlayerRef::You,
                card_type: KindFilter::Item,
                not_card_type: None,
                classifications: None,
                name: None,
                inks: None,
                cost: None,
                keyword: None,
                state: None,
                stack_position: None,
                stat: None,
                group: None,
                filter_group: None,
                exclude: None,
                at_location: None,
                dynamic_cost: None,
            }))))
        );
        let location =
            static_text("LOOK", "This character gets +1 {S} for each location you have in play.")
                .expect("match");
        let StaticModifier::Characteristic { amount, .. } = &location.modifier else {
            panic!("characteristic expected");
        };
        let ValueExpr::Count(source) = amount.as_ref() else {
            panic!("counted amount expected");
        };
        let CountSource::Query(query) = source.as_ref() else {
            panic!("counted query expected");
        };
        assert_eq!(query.card_type, KindFilter::Location);
    }

    #[test]
    fn a_for_each_tail_outside_the_committed_kinds_refuses() {
        // "for each card in your hand" (jafar-keeper-of-secrets) counts a
        // hand query, a counted source the templates do not synthesize.
        assert!(static_text("WONDERS", "This character gets +1 {S} for each card in your hand.")
            .is_none());
    }

    #[test]
    fn a_subjectless_payment_reduction_targets_this_card() {
        // Committed flounder-collectors-companion shape, under the named
        // existence condition; a played-kind reduction ("to play Broom
        // characters") has no committed self-static instance and refuses.
        let ability = static_text(
            "GUPPY",
            "If you have a character named Ariel in play, you pay 1 {I} less to play this character.",
        )
        .expect("match");
        assert!(matches!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::CardExists(_)))
        ));
        assert_eq!(
            ability.modifier,
            StaticModifier::PaymentReduction {
                target: PaymentReductionTarget::ThisCard,
                amount: Box::new(ValueExpr::Fixed(1)),
            }
        );
        assert!(static_text("SORCERER", "You pay 1 {I} less to play Broom characters.").is_none());
    }

    #[test]
    fn an_it_pronoun_subject_reads_the_source() {
        // Committed family (milo-thatch "he gets +2 {S} while at a
        // location"); "it" is the pending magic-broom-the-big-sweeper
        // spelling of the same subject.
        let ability =
            static_text("SWEEP", "While this character is at a location, it gets +2 {S}.")
                .expect("match");
        let StaticModifier::Characteristic { target, .. } = &ability.modifier else {
            panic!("characteristic expected");
        };
        assert!(matches!(target, StaticTarget::Source));
    }

    #[test]
    fn a_compound_entry_and_ready_static_refuses() {
        // "enters play exerted and can't ready ..." states two behaviors;
        // one static modifier cannot carry both, and the ready prevention
        // has no committed precedent (gustav-the-giant stays a placeholder).
        assert!(static_text(
            "TIED UP",
            "This character enters play exerted and can't ready at the start of your turn."
        )
        .is_none());
    }

    #[test]
    fn an_item_subject_enters_play_exerted_refuses() {
        // The enters-play-exerted modifier is committed for characters
        // (sleepy-nodding-off); "this item" as the subject has no committed
        // static instance (great-stone-dragon stays a placeholder).
        assert!(static_text("ASLEEP", "This item enters play exerted.").is_none());
    }

    #[test]
    fn a_during_your_turn_static_carries_the_controller_condition() {
        let ability =
            static_text("NOW GET GOING", "During your turn, this character gains Evasive.")
                .expect("match");
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive))
        );
    }

    #[test]
    fn a_purpose_clause_refuses() {
        assert!(triggered_text(
            "PRICED",
            "When you play this character, exert chosen character to deal 2 damage to it."
        )
        .is_none());
    }

    #[test]
    fn a_counted_draw_refuses_without_a_committed_shape() {
        // "for each card discarded" needs a bound-group count; no template
        // may guess it.
        assert!(triggered_text(
            "GREED",
            "Whenever your opponent discards 1 or more cards, you may draw a card for each card discarded."
        )
        .is_none());
    }

    #[test]
    fn an_activated_placeholder_refuses() {
        assert!(exact_ability(
            "COSTLY",
            UnencodedAbilityKind::Activated,
            "{E}, 2 {I}: Draw a card."
        )
        .is_none());
    }

    #[test]
    fn a_named_character_play_trigger_carries_the_name_filter() {
        let ability =
            triggered_text("FAMILY", "Whenever you play a character named Anna, gain 1 lore.")
                .expect("match");
        let TriggerExpr::CardPlayed { filter, .. } = &ability.trigger else {
            panic!("card played trigger expected");
        };
        let filter = filter.as_ref().expect("name filter expected");
        assert_eq!(filter.name.as_ref().map(|name| name.name.as_str()), Some("Anna"));
    }

    #[test]
    fn a_challenged_trigger_declares_the_defender_role() {
        let ability = triggered_text(
            "THORNY",
            "Whenever this character is challenged, each opponent discards a card.",
        )
        .or_else(|| triggered_text("THORNY", "Whenever this character is challenged, draw a card."))
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Defender,
            }
        );
    }

    #[test]
    fn a_binding_id_stays_constructible_for_composed_selections() {
        assert!(BindingId::new("chosen").is_ok());
    }

    #[test]
    fn the_look_at_reveal_family_composes_the_committed_shape() {
        // Be Our Guest's committed shape, the oracle's pinned encoding:
        // LookAt + bound taken selection + public reveal + two moves.
        let effect = exact_effect(
            "Look at the top 4 cards of your deck. You may reveal a character card and put it into your hand. Put the rest on the bottom of your deck in any order.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        assert_eq!(steps.len(), 5);
        let EffectExpr::LookAt { from, quantity, bind, .. } = &steps[0] else {
            panic!("look expected");
        };
        let RevealSource::TopOfDeck { count, owner } = from else {
            panic!("top-of-deck look expected");
        };
        assert_eq!(*count, 4);
        assert_eq!(*owner, PlayerRef::You);
        assert_eq!(*quantity, Quantity::AllMatching);
        assert_eq!(bind.as_str(), "looked");
        let EffectExpr::Select { selection, bind } = &steps[1] else {
            panic!("select expected");
        };
        assert_eq!(selection.query.zone, Zone::Deck);
        assert_eq!(selection.query.owner, PlayerRef::You);
        assert_eq!(selection.query.card_type, KindFilter::Character);
        assert_eq!(selection.query.filter_group.as_ref().map(BindingId::as_str), Some("looked"));
        assert_eq!(selection.quantity, Quantity::UpTo(1));
        assert_eq!(selection.visibility, SelectionVisibility::PrivateToChooser);
        assert_eq!(bind.as_str(), "taken");
        let EffectExpr::Reveal { from, visibility, .. } = &steps[2] else {
            panic!("reveal expected");
        };
        assert_eq!(*from, RevealSource::Group(BindingId::new("taken").expect("binding")));
        assert_eq!(*visibility, SelectionVisibility::Public);
        let EffectExpr::MoveCards {
            selection,
            destination,
            placement,
            destination_owner,
            enter_exerted,
            ..
        } = &steps[3]
        else {
            panic!("hand move expected");
        };
        assert_eq!(selection.query.filter_group.as_ref().map(BindingId::as_str), Some("taken"));
        assert_eq!(*destination, Zone::Hand);
        assert_eq!(*placement, Placement::Top);
        assert_eq!(*destination_owner, DestinationOwner::EffectController);
        assert!(!*enter_exerted);
        let EffectExpr::MoveCards { selection, destination, placement, .. } = &steps[4] else {
            panic!("rest move expected");
        };
        assert_eq!(
            selection.query.group,
            Some(GroupFilter {
                group: BindingId::new("taken").expect("binding"),
                require_member: false
            })
        );
        assert_eq!(selection.query.filter_group.as_ref().map(BindingId::as_str), Some("looked"));
        assert_eq!(*destination, Zone::Deck);
        assert_eq!(*placement, Placement::Bottom);
    }

    #[test]
    fn the_look_at_reveal_family_takes_a_counted_reveal() {
        // Look at This Family's pending wording: "up to 2 character cards"
        // and "them" state an UpTo(2) selection over the looked group.
        let effect = exact_effect(
            "Look at the top 5 cards of your deck. You may reveal up to 2 character cards and put them into your hand. Put the rest on the bottom of your deck in any order.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        let EffectExpr::Select { selection, .. } = &steps[1] else {
            panic!("select expected");
        };
        assert_eq!(selection.quantity, Quantity::UpTo(2));
        assert_eq!(selection.query.card_type, KindFilter::Character);
    }

    #[test]
    fn the_look_at_reveal_family_composes_under_a_play_trigger() {
        // Scuttle's pending triggered wording carries the item kind, the
        // shape's committed character/song kinds' attested extension.
        let ability = triggered_text(
            "EXPERT ON HUMANS",
            "When you play this character, look at the top 4 cards of your deck. You may reveal an item card and put it into your hand. Put the rest on the bottom of your deck in any order.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = &ability.effect else {
            panic!("sequence expected");
        };
        let EffectExpr::Select { selection, .. } = &steps[1] else {
            panic!("select expected");
        };
        assert_eq!(selection.query.card_type, KindFilter::Item);
        assert_eq!(selection.quantity, Quantity::UpTo(1));
    }

    #[test]
    fn the_look_at_split_family_composes_develop_your_brain() {
        // Develop Your Brain's committed shape: one card to the hand, the
        // other to the deck's bottom, no reveal step.
        let effect = exact_effect(
            "Look at the top 2 cards of your deck. Put one into your hand and the other on the bottom of the deck.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        assert_eq!(steps.len(), 4);
        let EffectExpr::Select { selection, .. } = &steps[1] else {
            panic!("select expected");
        };
        assert_eq!(selection.quantity, Quantity::Exactly(1));
        assert_eq!(selection.query.card_type, KindFilter::Any);
        let EffectExpr::MoveCards { destination, placement, destination_owner, .. } = &steps[3]
        else {
            panic!("rest move expected");
        };
        assert_eq!(*destination, Zone::Deck);
        assert_eq!(*placement, Placement::Bottom);
        assert_eq!(*destination_owner, DestinationOwner::EffectController);
    }

    #[test]
    fn the_look_at_split_family_sends_the_other_to_the_inkwell() {
        // How Far I'll Go's pending wording: the inkwell destination the
        // corpus spells Inkwell + Top + enter-exerted with the moved card's
        // owner as destination (One Jump Ahead).
        let effect = exact_effect(
            "Look at the top 2 cards of your deck. Put one into your hand and the other into your inkwell facedown and exerted.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        let EffectExpr::MoveCards {
            destination, placement, destination_owner, enter_exerted, ..
        } = &steps[3]
        else {
            panic!("rest move expected");
        };
        assert_eq!(*destination, Zone::Inkwell);
        assert_eq!(*placement, Placement::Top);
        assert_eq!(*destination_owner, DestinationOwner::CardOwner);
        assert!(*enter_exerted);
    }

    #[test]
    fn the_look_at_put_family_composes_the_counted_hand() {
        // Dig a Little Deeper's pending wording: a counted put plus the
        // committed rest clause, every fragment attested.
        let effect = exact_effect(
            "Look at the top 7 cards of your deck. Put 2 into your hand. Put the rest on the bottom of your deck in any order.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        assert_eq!(steps.len(), 4);
        let EffectExpr::Select { selection, .. } = &steps[1] else {
            panic!("select expected");
        };
        assert_eq!(selection.quantity, Quantity::Exactly(2));
        let EffectExpr::MoveCards { destination, placement, .. } = &steps[3] else {
            panic!("rest move expected");
        };
        assert_eq!(*destination, Zone::Deck);
        assert_eq!(*placement, Placement::Bottom);
    }

    #[test]
    fn a_may_put_look_at_wording_refuses_the_contradictory_shapes() {
        // Regression: the gaston/sisu/gramma-tala-keeper wording "You may
        // put one into your hand. Put the rest ..." encodes two contradictory
        // committed shapes (gaston: flat Select + two moves; sisu: rest move
        // first, then an Optional selection). The family refuses instead of
        // guessing, in both the action and the triggered form.
        assert!(
            exact_effect(
                "Look at the top 2 cards of your deck. You may put one into your hand. Put the rest on the bottom of your deck in any order."
            )
            .is_none()
        );
        assert!(
            triggered_text(
                "KEEPER OF ANCIENT STORIES",
                "When you play this character, look at the top 2 cards of your deck. You may put one into your hand. Put the rest on the bottom of your deck in any order."
            )
            .is_none()
        );
    }

    #[test]
    fn a_free_choice_look_at_wording_refuses() {
        // Regression: "Put any number of them on the top or the bottom"
        // (The Boss Is On A Roll) states a free reordering the family's
        // committed destinations do not carry.
        assert!(
            exact_effect(
                "Look at the top 5 cards of your deck. Put any number of them on the top or the bottom of your deck in any order. Gain 1 lore."
            )
            .is_none()
        );
    }

    #[test]
    fn a_bare_look_at_stays_a_single_clause() {
        // The family composes whole effects; a lone look-at clause keeps the
        // clause loop's bound LookAt suggestion.
        let effect = exact_effect("Look at the top 3 cards of your deck.").expect("match");
        let EffectExpr::LookAt { from, bind, .. } = effect else {
            panic!("look expected");
        };
        let RevealSource::TopOfDeck { count, .. } = from else {
            panic!("top-of-deck look expected");
        };
        assert_eq!(count, 3);
        assert_eq!(bind.as_str(), "looked");
    }

    #[test]
    fn an_all_banish_composes_the_committed_sweep() {
        // Be Prepared's committed shape: the inline selection over every
        // matching object in play, either side's.
        let effect = exact_effect("Banish all characters.").expect("match");
        let EffectExpr::Banish { target, bind } = effect else {
            panic!("banish expected");
        };
        assert_eq!(bind, None);
        let ObjectTarget::Select(selection) = target else {
            panic!("inline selection expected");
        };
        assert_eq!(selection.query.zone, Zone::Play);
        assert_eq!(selection.query.owner, PlayerRef::Any);
        assert_eq!(selection.query.card_type, KindFilter::Character);
        assert_eq!(selection.quantity, Quantity::AllMatching);
    }

    #[test]
    fn an_all_banish_extends_to_the_pending_wordings() {
        // I Find'em I Flatten'em's items sweep, and Prince Phillip's
        // qualified sweep: each narrowing word the descriptor vocabulary
        // already carries.
        let effect = exact_effect("Banish all items.").expect("match");
        let EffectExpr::Banish { target, .. } = effect else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else {
            panic!("inline selection expected");
        };
        assert_eq!(selection.query.card_type, KindFilter::Item);
        let ability = triggered_text(
            "VANQUISHED",
            "When you play this character, banish all opposing damaged characters.",
        )
        .expect("match");
        let EffectExpr::Banish { target, .. } = ability.effect else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else {
            panic!("inline selection expected");
        };
        assert_eq!(selection.query.owner, PlayerRef::Opponent);
        assert_eq!(selection.query.state, Some(StateFilter::Damaged));
    }

    #[test]
    fn a_counted_discard_return_refuses() {
        // Regression: Treasures Untold's "Return up to 2 item cards from
        // your discard into your hand." carries a quantity and a destination
        // spelling the committed unnamed returns do not; the template
        // refuses instead of widening.
        assert!(
            exact_effect("Return up to 2 item cards from your discard into your hand.").is_none()
        );
    }

    #[test]
    fn a_named_discard_return_refuses_in_exact_mode() {
        // Regression: the named wording's committed encodings contradict
        // (captain-hook vs nick-wilde); the exact path refuses as the
        // suggestion path does.
        assert!(exact_effect(
            "you may return an item card named Pawpsicle from your discard to your hand."
        )
        .is_none());
    }

    #[test]
    fn the_divergent_look_at_shapes_refuse() {
        // Regression: the family's shape guards decline the corpus's
        // divergent look-at wordings instead of forcing them into the
        // committed reveal-and-take or split shapes — reflection's
        // "put them back on the top" reordering (committed as its own
        // LookAt-plus-move encoding) and the pending jafar top-and-bottom
        // split ("Put one on the top ... and the other on the bottom").
        assert!(
            exact_effect(
                "Look at the top 3 cards of your deck. Put them back on the top of your deck in any order."
            )
            .is_none()
        );
        assert!(
            exact_effect(
                "look at the top 2 cards of your deck. Put one on the top of your deck and the other on the bottom."
            )
            .is_none()
        );
    }

    #[test]
    fn the_song_sing_static_refuses_without_a_committed_precedent() {
        // Regression: the change's proposal anticipated the sing static
        // ("A character with cost N or more can exert to sing this song for
        // free"), but no committed card encodes that wording and no pending
        // snapshot card carries it, so the family stays unimplemented and
        // refuses loudly.
        assert!(static_text(
            "SING",
            "A character with cost 2 or more can exert to sing this song for free."
        )
        .is_none());
    }

    #[test]
    fn a_per_opponent_choose_and_x_refuses() {
        // Regression: the "each opponent chooses and <verb> ..." sweeps
        // (be-king-undisputed and siblings) have no committed precedent —
        // the corpus's per-opponent patterns are lose-lore and
        // choose-and-discard — so the family refuses rather than guessing
        // the per-opponent scope.
        assert!(
            exact_effect("Each opponent chooses and banishes one of their characters.").is_none()
        );
        assert!(exact_effect(
            "Each opponent chooses one of their characters and deals 2 damage to them."
        )
        .is_none());
        assert!(
            exact_effect(
                "Each opponent chooses and exerts one of their characters. Those characters can't ready at the start of their next turn."
            )
            .is_none()
        );
    }

    // ------------------------------------------------------------------
    // On-play/quest families: each precedent's committed hand encoding is
    // re-derived from its printed text by the exact templates and must equal
    // the committed ability byte-for-byte. These name the precedents the
    // generic oracle in `crate::draft_apply` also checks, pinning the
    // wording-to-encoding contract per shape.
    // ------------------------------------------------------------------

    fn real_cards_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    /// The printed name a committed ability carries, for matching a precedent.
    fn committed_ability_name(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.name.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.name.as_deref(),
            AbilityExpr::Activated(activated) => activated.name.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.name.as_deref(),
            AbilityExpr::Unencoded { name, .. } => Some(name),
        }
    }

    /// The printed text a committed ability carries, for re-derivation.
    fn committed_ability_text(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.text.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.text.as_deref(),
            AbilityExpr::Activated(activated) => activated.text.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.text.as_deref(),
            AbilityExpr::Unencoded { text, .. } => Some(text),
        }
    }

    /// The unencoded kind a committed ability maps back to.
    fn committed_ability_kind(ability: &AbilityExpr) -> UnencodedAbilityKind {
        match ability {
            AbilityExpr::Triggered(_) => UnencodedAbilityKind::Triggered,
            AbilityExpr::Static(_) => UnencodedAbilityKind::Static,
            AbilityExpr::Activated(_) => UnencodedAbilityKind::Activated,
            _ => UnencodedAbilityKind::Replacement,
        }
    }

    /// Re-derive the committed ability `ability_name` of card `card_id` from
    /// its printed text: the templates must claim the wording (never skip it,
    /// as the oracle would) and the produced encoding must equal the
    /// committed one byte-for-byte.
    fn rederive_committed(card_id: &str, ability_name: &str) {
        let (registry, _) = crate::load_catalog(&real_cards_dir()).expect("catalog loads");
        let definition = registry
            .definitions()
            .find(|definition| definition.id.to_string() == card_id)
            .unwrap_or_else(|| panic!("card {card_id} is not in the catalog"));
        let committed = definition
            .abilities
            .iter()
            .find(|ability| committed_ability_name(ability) == Some(ability_name))
            .unwrap_or_else(|| panic!("{card_id} carries no ability named {ability_name}"));
        let text = committed_ability_text(committed).expect("the committed ability has text");
        let produced = exact_ability(ability_name, committed_ability_kind(committed), text)
            .unwrap_or_else(|| {
                panic!("{card_id}/{ability_name}: the templates declined the committed wording")
            });
        assert_eq!(
            &produced, committed,
            "{card_id}/{ability_name}: the re-derived encoding differs from the committed one"
        );
    }

    #[test]
    fn chernabogs_followers_rederives_its_committed_paythen_encoding() {
        // Precedent: chernabogs-followers-creatures-of-evil (RESTLESS SOULS),
        // the corpus's only committed PayThen. "Whenever this character
        // quests, you may banish them to draw a card." re-derives
        // Optional(PayThen { BanishSource, Draw(You, 1) }).
        rederive_committed("chernabogs-followers-creatures-of-evil", "RESTLESS SOULS");
    }

    #[test]
    fn genie_rederives_its_committed_shuffle_then_draw_encoding() {
        // Precedent: genie-supportive-friend (THREE WISHES). "Whenever this
        // character quests, you may shuffle this card into your deck to draw
        // 3 cards." re-derives Optional(Sequence([MoveReferencedCards(Source
        // to the deck's top), Shuffle(Deck, You), Draw(You, 3)])).
        rederive_committed("genie-supportive-friend", "THREE WISHES");
    }

    #[test]
    fn huey_rederives_its_committed_named_pair_encoding() {
        // Precedent: huey-savvy-nephew (THREE NEPHEWS). "Whenever this
        // character quests, if you have characters named Dewey and Louie in
        // play, you may draw 3 cards." re-derives the two CardExists
        // predicates under Intervening timing and Optional(Draw(You, 3)).
        rederive_committed("huey-savvy-nephew", "THREE NEPHEWS");
    }

    #[test]
    fn lucky_rederives_its_committed_reveal_and_take_encoding() {
        // Precedent: lucky-the-15th-puppy (GOOD AS NEW, an Activated
        // ability). "{E} — Reveal the top 3 cards of your deck. You may put
        // each character card with cost 2 or less into your hand. Put the
        // rest on the bottom of your deck in any order." re-derives the
        // four-step Sequence: Reveal bound "revealed", the cost-narrowed
        // AnyNumber Select bound "taken", taken-to-hand, rest-to-bottom.
        rederive_committed("lucky-the-15th-puppy", "GOOD AS NEW");
    }

    #[test]
    fn magica_rederives_its_committed_cost_lore_encoding() {
        // Precedent: magica-de-spell-the-midas-touch (ALL MINE). "Whenever
        // this character quests, gain lore equal to the cost of one of your
        // items in play." re-derives Sequence([Select bound "item", If(
        // CardExists(item), GainLore(PrintedCost(Binding("item"))))]).
        rederive_committed("magica-de-spell-the-midas-touch", "ALL MINE");
    }

    #[test]
    fn banish_this_character_to_draw_refuses_without_a_precedent() {
        // Refusal: magic-broom-illuminary-keeper's "you may banish this
        // character to draw a card" names a different source than the only
        // committed pay-then precedent ("banish them", chernabogs-followers).
        // The pattern declines the unprecedented "this character" spelling
        // rather than guessing its source reference.
        assert!(exact_effect("you may banish this character to draw a card.").is_none());
    }

    #[test]
    fn a_draw_less_shuffle_refuses() {
        // Refusal: pua-potbellied-buddy's "you may shuffle this card into
        // your deck." states no draw payoff. The shuffle-then-draw family is
        // committed only as genie's "... to draw 3 cards", so the draw-less
        // shuffle declines.
        assert!(exact_effect("you may shuffle this card into your deck.").is_none());
    }

    #[test]
    fn a_non_pair_named_quest_condition_refuses() {
        // Refusal: the named-pair quest condition (huey-savvy-nephew) carries
        // exactly two "and"-joined printed names. A three-name list and an
        // "or"-joined pair both decline rather than widening the gate; the
        // condition text then strands in the effect and the "if " guard
        // refuses the whole ability.
        assert!(triggered_text(
            "THREE NEPHEWS",
            "Whenever this character quests, if you have characters named Dewey, Louie and Huey in play, you may draw 3 cards.",
        )
        .is_none());
        assert!(triggered_text(
            "THREE NEPHEWS",
            "Whenever this character quests, if you have characters named Dewey or Louie in play, you may draw 3 cards.",
        )
        .is_none());
    }

    #[test]
    fn a_reveal_take_outside_the_committed_shape_refuses() {
        // Refusal: lucky-the-15th-puppy's take clause carries its printed
        // cost filter ("with cost 2 or less"). A cost-less "put each <kind>
        // card" and the "from among them" reordering both decline — the
        // committed shape is the only one the family synthesizes.
        assert!(exact_effect(
            "Reveal the top 3 cards of your deck. You may put each character card into your hand. Put the rest on the bottom of your deck in any order."
        )
        .is_none());
        assert!(exact_effect(
            "Reveal the top 3 cards of your deck. You may put each character card with cost 2 or less from among them into your hand. Put the rest on the bottom of your deck in any order."
        )
        .is_none());
    }

    #[test]
    fn cost_lore_outside_items_refuses() {
        // Refusal: magica-de-spell-the-midas-touch's cost-lore gain reads one
        // of your *items*. Another kind has no committed precedent for the
        // PrintedCost-as-lore shape, so it declines.
        assert!(triggered_text(
            "ALL MINE",
            "Whenever this character quests, gain lore equal to the cost of one of your characters in play.",
        )
        .is_none());
    }

    #[test]
    fn inkwell_trigger_prefix_maps_to_card_inked() {
        // Precedent text: gramma-tala-spirit-of-the-ocean (set 3, pending)
        // "Whenever a card is put into your inkwell, gain 1 lore." No
        // committed CardInked encoding exists in the corpus, so the oracle
        // cannot pin this yet; this synthetic pin fixes the mapping shape.
        let ability = triggered_text(
            "DO YOU KNOW WHO YOU ARE?",
            "Whenever a card is put into your inkwell, gain 1 lore.",
        )
        .expect("inkwell trigger should match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::CardInked { inkwell: Some(PlayerRef::You), card: None }
        );
        assert_eq!(ability.condition, None);
        assert_eq!(ability.usage_policy, UsagePolicy::Unlimited);
        assert!(matches!(ability.effect, EffectExpr::GainLore { player: PlayerRef::You, .. }));
    }

    #[test]
    fn payment_trigger_prefix_maps_to_payment_applied() {
        // No committed card pins this wording; the synthetic test fixes the
        // mapping per the add-inkwell-and-payment-triggers vocabulary.
        let ability = triggered_text("PAYDAY", "Whenever you pay 3 {I}, gain 1 lore.")
            .expect("payment trigger should match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::PaymentApplied {
                player: Some(PlayerRef::You),
                kind: PaymentKind::Ink,
                amount: PaymentAmountBound::Exactly(3),
            }
        );
        assert_eq!(ability.condition, None);
        assert_eq!(ability.usage_policy, UsagePolicy::Unlimited);
    }

    #[test]
    fn payment_trigger_prefix_supports_or_less_bound() {
        // Synthetic pin: "or less" maps to AtMost, matching the core
        // PaymentAmountBound shape (no committed wording precedent).
        let ability = triggered_text("BARGAIN", "Whenever you pay 2 {I} or less, draw a card.")
            .expect("payment trigger should match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::PaymentApplied {
                player: Some(PlayerRef::You),
                kind: PaymentKind::Ink,
                amount: PaymentAmountBound::AtMost(2),
            }
        );
    }

    #[test]
    fn once_during_your_turn_prefix_sets_once_per_turn_policy() {
        // No committed card pins this wording; synthetic pin per the
        // add-once-per-turn-trigger-frequency change (queue-side gating
        // landed in e3c6a55).
        let ability = triggered_text(
            "STEADY",
            "Once during your turn, whenever this character quests, gain 1 lore.",
        )
        .expect("once-during-your-turn prefix should match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::CharacterQuested {
                card: Some(Box::new(ReferenceExpr::Source)),
                player: None,
            }
        );
        assert_eq!(
            ability.condition,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive))
        );
        assert_eq!(ability.usage_policy, UsagePolicy::OncePerTurn);
    }

    // ------------------------------------------------------------------
    // The location templates (extend-draft-templates-locations): the
    // while-here statics and triggers, the here existence conditions, and
    // the named refusals the location vocabulary cannot carry.
    // ------------------------------------------------------------------

    #[test]
    fn a_while_here_static_scopes_its_keyword_chain_onto_the_source_location() {
        // fang-river-city: the keyword chain carries both keywords, the
        // subject is any player's characters, and the "while here" tail
        // scopes the query onto the source location. The reminder (with its
        // internal periods) stays generated — the paren-aware clause split
        // keeps it one fully-wrapped clause, so this test also pins that
        // fix.
        let ability = static_text(
            "SURROUNDED BY WATER",
            "Characters gain Ward and Evasive while here. (Opponents can't choose them except to challenge. Only characters with Evasive can challenge them.)",
        )
        .expect("match");
        assert_eq!(ability.condition, None);
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
        match &ability.modifier {
            StaticModifier::GrantKeywords { target, keywords } => {
                assert_eq!(keywords, &[Keyword::Ward, Keyword::Evasive]);
                match target {
                    StaticTarget::Query(query) => {
                        assert_eq!(query.zone, Zone::Play);
                        assert_eq!(query.owner, PlayerRef::Any);
                        assert_eq!(query.card_type, KindFilter::Character);
                        assert_eq!(query.at_location, Some(AtLocationFilter::Source));
                    }
                    other => panic!("unexpected target: {other:?}"),
                }
            }
            other => panic!("unexpected modifier: {other:?}"),
        }
    }

    #[test]
    fn the_willpower_glyph_drafts_as_a_willpower_stat_modifier() {
        // pride-lands-pride-rock: the set 3/4 sources print the willpower
        // glyph ⛉ where the committed encodings carry {w} (the 2026-12-29
        // crosscheck audit's pride-rock finding).
        let ability =
            static_text("WE ARE ALL CONNECTED", "Characters get +2 ⛉ while here.").expect("match");
        assert_eq!(ability.condition, None);
        match &ability.modifier {
            StaticModifier::Characteristic { target, characteristic, operation, amount } => {
                assert_eq!(*characteristic, ModifierCharacteristic::Willpower);
                assert_eq!(*operation, ModifierOperation::Add);
                assert_eq!(**amount, ValueExpr::Fixed(2));
                match target {
                    StaticTarget::Query(query) => {
                        assert_eq!(query.owner, PlayerRef::Any);
                        assert_eq!(query.at_location, Some(AtLocationFilter::Source));
                    }
                    other => panic!("unexpected target: {other:?}"),
                }
            }
            other => panic!("unexpected modifier: {other:?}"),
        }
    }

    #[test]
    fn a_here_existence_condition_scopes_the_query_and_reduces_item_play() {
        // belles-house-maurices-workshop: "a character here" is a
        // source-location-scoped CardExists, and "you pay N {I} less to
        // play items" reduces the controller's hand items.
        let ability = static_text(
            "LABORATORY",
            "If you have a character here, you pay 1 {I} less to play items.",
        )
        .expect("match");
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
        match ability.condition.as_ref().expect("condition") {
            ConditionExpr::Predicate(Predicate::CardExists(query)) => {
                assert_eq!(query.zone, Zone::Play);
                assert_eq!(query.owner, PlayerRef::You);
                assert_eq!(query.card_type, KindFilter::Character);
                assert_eq!(query.at_location, Some(AtLocationFilter::Source));
            }
            other => panic!("unexpected condition: {other:?}"),
        }
        match &ability.modifier {
            StaticModifier::PaymentReduction { target, amount } => {
                match target {
                    PaymentReductionTarget::Cards(query) => {
                        assert_eq!(query.zone, Zone::Hand);
                        assert_eq!(query.owner, PlayerRef::You);
                        assert_eq!(query.card_type, KindFilter::Item);
                    }
                    PaymentReductionTarget::ThisCard => panic!("unexpected target"),
                }
                assert_eq!(**amount, ValueExpr::Fixed(1));
            }
            other => panic!("unexpected modifier: {other:?}"),
        }
    }

    #[test]
    fn an_or_classification_here_condition_composes_two_existentials() {
        // pride-lands-pride-rock: CardQuery.classifications is conjunctive,
        // so "a Prince or King character here" is an Any of two classified
        // CardExists queries — never one query carrying both.
        let ability = static_text(
            "LION HOME",
            "If you have a Prince or King character here, you pay 1 {I} less to play characters.",
        )
        .expect("match");
        let ConditionExpr::Any(branches) = ability.condition.as_ref().expect("condition") else {
            panic!("expected an Any disjunction");
        };
        assert_eq!(branches.len(), 2);
        for (branch, classification) in branches.iter().zip([
            Classification::from_case_insensitive("Prince").expect("Prince is a classification"),
            Classification::from_case_insensitive("King").expect("King is a classification"),
        ]) {
            match branch {
                ConditionExpr::Predicate(Predicate::CardExists(query)) => {
                    assert_eq!(query.classifications, Some(vec![classification.clone()]));
                    assert_eq!(query.card_type, KindFilter::Character);
                    assert_eq!(query.at_location, Some(AtLocationFilter::Source));
                }
                other => panic!("unexpected branch: {other:?}"),
            }
        }
        match &ability.modifier {
            StaticModifier::PaymentReduction { target, amount } => {
                match target {
                    PaymentReductionTarget::Cards(query) => {
                        assert_eq!(query.zone, Zone::Hand);
                        assert_eq!(query.card_type, KindFilter::Character);
                    }
                    PaymentReductionTarget::ThisCard => panic!("unexpected target"),
                }
                assert_eq!(**amount, ValueExpr::Fixed(1));
            }
            other => panic!("unexpected modifier: {other:?}"),
        }
    }

    #[test]
    fn the_while_here_challenge_banish_trigger_retargets_the_banisher() {
        // kuzcos-palace: "challenged and banished while here" reads the
        // challenge provenance's victim through the EventSource subject
        // (the engine's pinned while-here pair), and the effect retargets
        // the triggering challenge's banisher (the committed cheshire
        // shape).
        let ability = triggered_text(
            "CITY WALLS",
            "Whenever a character is challenged and banished while here, banish the challenging character.",
        )
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::DefenderVictim,
                    filter: None,
                }),
            }
        );
        assert_eq!(
            ability.effect,
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
                bind: None,
            }
        );
        assert_eq!(ability.condition, None);
        assert_eq!(ability.condition_timing, ConditionTiming::AtTrigger);
        assert_eq!(ability.usage_policy, UsagePolicy::Unlimited);
    }

    #[test]
    fn the_while_here_banish_trigger_moves_the_card_to_the_inkwell() {
        // motunui-island-paradise: the banishment trigger reads the event's
        // character through the EventSource subject (the engine test's
        // pinned motunui inner), and "that card" enters the inkwell facedown
        // and exerted under the optional wrap (the committed gramma-tala /
        // james shape).
        let ability = triggered_text(
            "REINCARNATION",
            "Whenever a character is banished while here, you may put that card into your inkwell facedown and exerted.",
        )
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterBanished {
                    filter: BanishedCardFilter {
                        source: BanishedCardSource::Any,
                        owner: None,
                        keyword: None,
                        classifications: None,
                        name: None,
                    },
                }),
            }
        );
        assert_eq!(
            ability.effect,
            EffectExpr::Optional {
                effect: Box::new(EffectExpr::MoveReferencedCards {
                    reference: ReferenceExpr::TriggeringCard,
                    expected_zone: None,
                    destination: Zone::Inkwell,
                    placement: Placement::Top,
                    destination_owner: DestinationOwner::CardOwner,
                    reveal: false,
                    enter_exerted: true,
                    bind: None,
                }),
                bind_outcome: None,
            }
        );
        assert_eq!(ability.usage_policy, UsagePolicy::Unlimited);
    }

    #[test]
    fn the_while_here_quest_trigger_draws_then_discards() {
        // the-bayou: the questing trigger reads the event's character
        // through the EventSource subject, and the draw-then-discard wording
        // composes as one optional sequence (the committed cinderella
        // shape) — the whole-text pre-pass keeps the ", then" halves from
        // splitting into an optional/mandatory mixing the vocabulary
        // refuses.
        let ability = triggered_text(
            "SHOW ME THE WAY",
            "Whenever a character quests while here, you may draw a card, then choose and discard a card.",
        )
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::EventAtLocation {
                subject: HereSubject::EventSource,
                trigger: Box::new(TriggerExpr::CharacterQuested { card: None, player: None }),
            }
        );
        let EffectExpr::Optional { effect, bind_outcome } = &ability.effect else {
            panic!("expected an Optional effect");
        };
        assert!(bind_outcome.is_none());
        let EffectExpr::Sequence(steps) = &**effect else {
            panic!("expected the optional sequence");
        };
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0],
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            }
        );
        match &steps[1] {
            EffectExpr::Discard { selection, bind } => {
                assert!(bind.is_none());
                assert_eq!(selection.query.zone, Zone::Hand);
                assert_eq!(selection.query.owner, PlayerRef::You);
                assert_eq!(selection.query.card_type, KindFilter::Any);
                assert_eq!(selection.quantity, Quantity::Exactly(1));
            }
            other => panic!("unexpected second step: {other:?}"),
        }
    }

    #[test]
    fn the_challenge_banish_trigger_completes_without_the_location_wrapper() {
        // helga-sinclair: the character-card wording shares kuzco's effect
        // but not its location wrapper — the trigger reads the challenge
        // provenance directly (the committed cheshire-cat shape).
        let ability = triggered_text(
            "NOTHING PERSONAL",
            "When this character is challenged and banished, banish the challenging character.",
        )
        .expect("match");
        assert_eq!(
            ability.trigger,
            TriggerExpr::CharacterBanishedInChallenge {
                participation: ChallengeParticipation::DefenderVictim,
                filter: None,
            }
        );
        assert_eq!(
            ability.effect,
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
                bind: None,
            }
        );
    }

    #[test]
    fn a_move_cost_reduction_refuses_without_a_primitive() {
        // rls-legacy-solar-galleon and map-of-treasure: no StaticModifier
        // carries a move-cost reduction (PaymentReduction covers play
        // only), so these location wordings refuse instead of dropping the
        // reduction — a named blocker for the move-primitives vocabulary.
        assert!(static_text(
            "HEAVE TOGETHER NOW",
            "If you have a character here, you pay 2 {I} less to move a character of yours here.",
        )
        .is_none());
        assert!(static_text(
            "SHOW THE WAY",
            "You pay 1 {I} less to move your characters to a location.",
        )
        .is_none());
    }

    #[test]
    fn a_static_free_move_refuses_without_a_permission_primitive() {
        // jolly-roger and sorcerers-tower: "may move here for free" is a
        // move-permission static the vocabulary does not carry.
        assert!(static_text(
            "ALL HANDS ON DECK!",
            "Your Pirate characters may move here for free.",
        )
        .is_none());
        assert!(static_text(
            "BROOM CLOSET",
            "Your characters named Magic Broom may move here for free.",
        )
        .is_none());
    }

    #[test]
    fn a_filtered_while_here_challenger_trigger_refuses() {
        // snuggly-duckling: the "with 3 {S} or more" qualifier and the
        // second-sentence escalation have no committed template instance;
        // the bare while-here arms must not consume the qualified wording.
        assert!(triggered_text(
            "ROUTINE RUCKUS",
            "Whenever a character with 3 {S} or more challenges another character while here, gain 1 lore. If the challenging character has 6 {S} or more, gain 3 lore instead.",
        )
        .is_none());
    }

    #[test]
    fn a_double_valued_keyword_grant_composes_in_both_orders() {
        // The charge shape (the set-2 floor's 89→88 drop, restored): "gains
        // Challenger +2 and Resist +2" states two valued grants sharing one
        // selection — the committed charge encoding's
        // Sequence[Select, GrantKeyword, GrantKeyword] — in either print
        // order, the grants keeping the printed order.
        for text in [
            "Chosen character gains Challenger +2 and Resist +2 this turn.",
            "Chosen character gains Resist +2 and Challenger +2 this turn.",
        ] {
            let Some(effect) = exact_effect(text) else {
                panic!("the double valued-keyword grant must compose: {text}");
            };
            let EffectExpr::Sequence(steps) = effect else {
                panic!("expected the shared-selection sequence: {effect:?}");
            };
            assert_eq!(steps.len(), 3, "one selection plus two grants: {steps:?}");
            assert!(matches!(steps[0], EffectExpr::Select { .. }), "selection first: {steps:?}");
            assert!(
                matches!(steps[1], EffectExpr::GrantKeyword { .. }),
                "grants follow: {steps:?}"
            );
            assert!(
                matches!(steps[2], EffectExpr::GrantKeyword { .. }),
                "grants follow: {steps:?}"
            );
        }
    }

    #[test]
    fn a_mismatched_or_unvalued_double_keyword_grant_refuses() {
        // The refusal the one-keyword pattern made honest (set-2 floor
        // 89→88): a second keyword the valued pair's typed holes cannot
        // fill refuses by name rather than drafting a lossy single-grant
        // encoding that silently halves the wording.
        for text in [
            // Unvalued second keyword: Resist without its printed +N.
            "Chosen character gains Challenger +2 and Resist this turn.",
            // Unvalued first keyword: Challenger without its printed +N.
            "Chosen character gains Challenger and Resist +2 this turn.",
            // Mismatched second keyword: not one of the valued pair.
            "Chosen character gains Challenger +2 and Ward this turn.",
            "Chosen character gains Ward and Challenger +2 this turn.",
            // A tail that is neither empty nor a printed duration.
            "Chosen character gains Challenger +2 and Resist +2 forever.",
        ] {
            assert!(exact_effect(text).is_none(), "must refuse: {text}");
        }
    }
}
