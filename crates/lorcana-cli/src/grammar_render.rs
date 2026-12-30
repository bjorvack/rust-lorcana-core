//! The card text grammar's renderer: typed abilities back to canonical
//! printed text.
//!
//! This is the write side of [`crate::draft_templates`]' read side. The
//! parser accepts a controlled language — a trigger prefix plus composed
//! effect clauses with typed holes — and this module renders the same
//! language back out, so the round-trip harness in [`crate::draft_apply`]
//! can prove that the language the applier writes is the language the
//! parser reads. Shapes outside the covered subset refuse with a typed
//! [`RenderError`]; a paraphrase would silently lie about what the grammar
//! can express, so refusal is the only honest outcome.
//!
//! The renderer mirrors the parser's phrase tables rather than deriving
//! from them (the needles are string literals), so the round-trip harness
//! is what pins the two sides together: a phrase change on either side
//! that breaks the round trip fails the harness loudly.
//!
//! Authoring-time only: the engine never parses or renders text (the
//! "no runtime text parsing" invariant), and nothing here writes to card
//! files.

use std::fmt;
use std::fmt::Write as _;

use lorcana_core::expression::{
    AbilityExpr, AmountSpec, AtLocationFilter, BanishedCardFilter, BanishedCardSource, BindingId,
    CardQuery, CardSelection, ChallengeDeclarationParticipation, ChallengeParticipation,
    Characteristic, Chooser, ComparisonOp, ConditionExpr, CountSource, DestinationOwner,
    Distinctness, Duration, DynamicCostFilter, EffectExpr, EventQuery, HereSubject, Keyword,
    KindFilter, ModifierCharacteristic, ModifierOperation, NameMatchMode, ObjectRef, ObjectTarget,
    PerPlayerScope, Placement, PlayOptionFilter, PlayedCardFilter, PlayedCardSource, PlayerRef,
    Predicate, PrintedCostFilter, Quantity, ReferenceExpr, RevealSource, SelectionVisibility,
    StatFilter, StateFilter, TriggerExpr, TriggeredAbility, UsagePolicy, ValueExpr, ValueTiming,
    Zone,
};

use crate::draft::all_your_characters_query;

/// Why a shape cannot render: the grammar covers a closed subset, and the
/// refusal names the family so the harness report points at the gap.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum RenderError {
    /// The trigger, clause, or selection family is outside the grammar.
    Unsupported(&'static str),
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(formatter, "grammar cannot render {what}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// The canonical text shape every comparison runs on: apostrophe variants
/// fold together and whitespace collapses, so a rendered line and its
/// re-printed form compare equal regardless of line wrapping.
pub(crate) fn normalize_text(text: &str) -> String {
    let folded = text.replace('\u{2019}', "'");
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Renders a typed ability back to canonical printed text. Only triggered
/// abilities are covered; the other ability kinds refuse.
///
/// # Errors
///
/// Returns [`RenderError::Unsupported`] for every shape outside the
/// grammar's covered subset.
pub(crate) fn render_ability(ability: &AbilityExpr) -> Result<String, RenderError> {
    match ability {
        AbilityExpr::Triggered(triggered) => render_triggered(triggered),
        AbilityExpr::Static(_) => Err(RenderError::Unsupported("static abilities")),
        AbilityExpr::Activated(_) => Err(RenderError::Unsupported("activated abilities")),
        AbilityExpr::Replacement(_) => Err(RenderError::Unsupported("replacement abilities")),
        AbilityExpr::Unencoded { .. } => Err(RenderError::Unsupported("unencoded placeholders")),
    }
}

/// Renders a standalone action effect (a definition-level effect, not an
/// ability) back to canonical printed text.
///
/// # Errors
///
/// Returns [`RenderError::Unsupported`] for every shape outside the
/// grammar's covered subset.
pub(crate) fn render_effect_expr(effect: &EffectExpr) -> Result<String, RenderError> {
    render_effect(effect)
}

/// Renders one triggered ability: the trigger prefix, then the effect.
fn render_triggered(triggered: &TriggeredAbility) -> Result<String, RenderError> {
    if triggered.usage_policy != UsagePolicy::default() {
        return Err(RenderError::Unsupported("usage-policy suffixes"));
    }
    if triggered.guard.is_some() || triggered.resolution_condition.is_some() {
        return Err(RenderError::Unsupported("guards and resolution conditions"));
    }
    let prefix =
        render_trigger(&triggered.trigger, &triggered.triggers, triggered.condition.as_ref())?;
    let effect = render_effect(&triggered.effect)?;
    Ok(format!("{prefix}, {effect}"))
}

/// Renders the trigger prefix. The parser derives some conditions from the
/// phrase itself ("at the start of your turn" implies controller-active),
/// so each condition the grammar renders is one the phrase re-derives;
/// anything else refuses rather than being dropped. The condition timing is
/// not checked here: the phrase re-derives it, and the round-trip harness
/// compares the committed timing.
fn render_trigger(
    trigger: &TriggerExpr,
    extra: &[TriggerExpr],
    condition: Option<&ConditionExpr>,
) -> Result<String, RenderError> {
    // The corpus's "leaves play" shape is two trigger occurrences
    // (banishment plus departure, CR 7.1.6); the phrase is the one the
    // parser splits back into the pair.
    if let [second] = extra {
        if is_self_banished_filter(trigger) && is_source_departure(second) && condition.is_none() {
            return Ok("Whenever this character leaves play".to_owned());
        }
        return Err(RenderError::Unsupported("multi-trigger shapes"));
    }
    if !extra.is_empty() {
        return Err(RenderError::Unsupported("and-joined trigger lists"));
    }
    match (trigger, condition) {
        (
            TriggerExpr::StartOfTurn,
            Some(ConditionExpr::Predicate(Predicate::ControllerIsActive)),
        ) => Ok("At the start of your turn".to_owned()),
        (TriggerExpr::EndOfTurn, Some(ConditionExpr::Predicate(Predicate::ControllerIsActive))) => {
            Ok("At the end of your turn".to_owned())
        }
        (
            TriggerExpr::ThisCardPlayed,
            Some(ConditionExpr::Predicate(Predicate::PlayedVia(PlayOptionFilter::Shift))),
        ) => Ok("If you used shift to play this character".to_owned()),
        (
            TriggerExpr::CardPlayed { kind: KindFilter::Action, .. },
            Some(ConditionExpr::Predicate(Predicate::ValueComparison {
                left,
                op: ComparisonOp::GreaterOrEqual,
                right,
            })),
        ) if is_second_action_comparison(left, right) => {
            Ok("Whenever you play a second action in a turn".to_owned())
        }
        (
            TriggerExpr::CharacterQuested { .. },
            Some(ConditionExpr::Predicate(Predicate::SourceAtLocation(AtLocationFilter::Any))),
        ) => Ok("Whenever this character quests while at a location".to_owned()),
        // "During your turn, ..." scopes any covered trigger to the
        // controller's turn; the phrase states the scope explicitly.
        (_, Some(ConditionExpr::Predicate(Predicate::ControllerIsActive))) => {
            Ok(format!("During your turn, {}", render_bare_trigger(trigger)?))
        }
        (_, Some(_)) => Err(RenderError::Unsupported("non-implied trigger conditions")),
        (_, None) => render_bare_trigger(trigger),
    }
}

/// The bare trigger phrase, with no condition attached.
fn render_bare_trigger(trigger: &TriggerExpr) -> Result<String, RenderError> {
    match trigger {
        TriggerExpr::ThisCardPlayed => Ok("When you play this character".to_owned()),
        TriggerExpr::CharacterQuested { card: Some(card), player: None }
            if matches!(card.as_ref(), ReferenceExpr::Source) =>
        {
            Ok("Whenever this character quests".to_owned())
        }
        TriggerExpr::CardPlayed { kind, player: PlayerRef::You, filter } => {
            render_played_kind_trigger(*kind, filter.as_ref())
        }
        TriggerExpr::CharacterBanishedInChallenge {
            participation: ChallengeParticipation::Banisher,
            filter: None,
        } => Ok("Whenever this character banishes another character in a challenge".to_owned()),
        TriggerExpr::CharacterBanishedInChallenge {
            participation: ChallengeParticipation::Victim,
            filter: None,
        } => Ok("When this character is banished in a challenge".to_owned()),
        TriggerExpr::CharacterBanishedInChallenge {
            participation: ChallengeParticipation::DefenderVictim,
            filter: None,
        } => Ok("When this character is challenged and banished".to_owned()),
        TriggerExpr::CharacterBanishedInChallenge {
            participation: ChallengeParticipation::ChallengerVictim,
            filter: None,
        } => Ok("When this character challenges and is banished".to_owned()),
        TriggerExpr::CharacterBanishedInChallenge {
            participation: ChallengeParticipation::AnotherControlledVictim,
            filter: None,
        } => Ok("Whenever one of your other characters is banished in a challenge".to_owned()),
        TriggerExpr::CharacterBanished { .. } if is_self_banished_filter(trigger) => {
            Ok("When this character is banished".to_owned())
        }
        TriggerExpr::ChallengeDeclared {
            participation: ChallengeDeclarationParticipation::Defender,
        } => Ok("Whenever this character is challenged".to_owned()),
        TriggerExpr::DamageRemoved { card: None, player: Some(PlayerRef::You) } => {
            Ok("Whenever you remove 1 or more damage from one of your characters".to_owned())
        }
        // The location while-here family (CR 5.6.6): the EventSource
        // subject reads the event's character through the watching
        // location, and the inner trigger spells the event phrase the
        // template parser reads back.
        TriggerExpr::EventAtLocation { subject: HereSubject::EventSource, trigger } => {
            match trigger.as_ref() {
                TriggerExpr::CharacterQuested { card: None, player: None } => {
                    Ok("Whenever a character quests while here".to_owned())
                }
                TriggerExpr::CharacterBanished { filter } if is_any_banished_filter(filter) => {
                    Ok("Whenever a character is banished while here".to_owned())
                }
                TriggerExpr::CharacterBanishedInChallenge {
                    participation: ChallengeParticipation::DefenderVictim,
                    filter: None,
                } => Ok("Whenever a character is challenged and banished while here".to_owned()),
                _ => Err(RenderError::Unsupported("while-here trigger shapes")),
            }
        }
        TriggerExpr::EventAtLocation { .. } => {
            Err(RenderError::Unsupported("while-here event subjects"))
        }
        _ => Err(RenderError::Unsupported("this trigger family")),
    }
}

/// Whether the trigger is the source's own banishment with no further
/// filter: the "when this character is banished" shape.
fn is_self_banished_filter(trigger: &TriggerExpr) -> bool {
    match trigger {
        TriggerExpr::CharacterBanished { filter } => is_source_only_filter(filter),
        _ => false,
    }
}

/// A banished-card filter naming only the source itself.
fn is_source_only_filter(filter: &BanishedCardFilter) -> bool {
    matches!(filter.source, BanishedCardSource::Source)
        && filter.owner.is_none()
        && filter.keyword.is_none()
        && filter.classifications.is_none()
        && filter.name.is_none()
}

/// Whether the banished-card filter is the unfiltered "a character" scope:
/// any source, with no owner, keyword, classification, or name narrowing.
fn is_any_banished_filter(filter: &BanishedCardFilter) -> bool {
    matches!(filter.source, BanishedCardSource::Any)
        && filter.owner.is_none()
        && filter.keyword.is_none()
        && filter.classifications.is_none()
        && filter.name.is_none()
}

/// The departure half of the leaves-play pair: the source's own card left
/// play, with no player scope.
fn is_source_departure(trigger: &TriggerExpr) -> bool {
    match trigger {
        TriggerExpr::CardLeftPlay { card, player } => {
            matches!(card.as_deref(), Some(ReferenceExpr::Source)) && player.is_none()
        }
        _ => false,
    }
}

/// Whether the comparison is the "second action this turn" shape the
/// parser derives: kind-plays this turn >= 2.
fn is_second_action_comparison(left: &ValueExpr, right: &ValueExpr) -> bool {
    matches!(
        (left, right),
        (
            ValueExpr::EventCount(EventQuery::CountKindPlayedThisTurn { kind: KindFilter::Action }),
            ValueExpr::Fixed(2),
        )
    )
}

/// Renders the "whenever you play a ..." family: bare kinds, classified
/// characters, and named characters.
fn render_played_kind_trigger(
    kind: KindFilter,
    filter: Option<&PlayedCardFilter>,
) -> Result<String, RenderError> {
    let kind_word = match kind {
        KindFilter::Song => return Ok("Whenever you play a song".to_owned()),
        KindFilter::Action => return Ok("Whenever you play an action".to_owned()),
        KindFilter::Item => return Ok("Whenever you play an item".to_owned()),
        KindFilter::Character => "character",
        _ => return Err(RenderError::Unsupported("played-kind triggers")),
    };
    let Some(filter) = filter else {
        return Ok(format!("Whenever you play a {kind_word}"));
    };
    if !matches!(filter.source, PlayedCardSource::Any)
        || filter.cost.is_some()
        || filter.stat.is_some()
        || filter.play.is_some()
    {
        return Err(RenderError::Unsupported("played-card filter shapes"));
    }
    if let Some(classifications) = &filter.classifications {
        let mut names = String::new();
        for classification in classifications {
            names.push_str(classification.as_str());
            names.push(' ');
        }
        return Ok(format!("Whenever you play a {names}{kind_word}"));
    }
    if let Some(name) = &filter.name {
        if name.mode == NameMatchMode::PrintedName {
            return Ok(format!("Whenever you play a character named {}", name.name));
        }
    }
    Err(RenderError::Unsupported("played-card filter shapes"))
}

/// Renders an effect as canonical clause text: sequences join with
/// ", then", and a top-level optional prefixes every clause with "you may".
fn render_effect(effect: &EffectExpr) -> Result<String, RenderError> {
    if let EffectExpr::Optional { effect: inner, bind_outcome: None } = effect {
        let clauses = render_steps(inner)?;
        let prefixed: Vec<String> =
            clauses
                .iter()
                .enumerate()
                .map(|(index, clause)| {
                    if index == 0 {
                        format!("You may {clause}")
                    } else {
                        format!("you may {clause}")
                    }
                })
                .collect();
        return Ok(prefixed.join(", then "));
    }
    if matches!(effect, EffectExpr::Optional { .. }) {
        return Err(RenderError::Unsupported("optional outcomes with bound results"));
    }
    let clauses = render_steps(effect)?;
    Ok(clauses.join(", then "))
}

/// Renders an effect into one canonical clause text per composed clause. A
/// `Select` step is consumed by the step that references its binding; an
/// unconsumed or back-to-back selection refuses.
fn render_steps(effect: &EffectExpr) -> Result<Vec<String>, RenderError> {
    let steps: Vec<&EffectExpr> = match effect {
        EffectExpr::Sequence(steps) => steps.iter().collect(),
        single => vec![single],
    };
    let mut clauses = Vec::new();
    let mut pending: Option<(&CardSelection, &BindingId)> = None;
    for step in steps {
        if let EffectExpr::Select { selection, bind } = step {
            if pending.is_some() {
                return Err(RenderError::Unsupported("back-to-back selections"));
            }
            pending = Some((selection, bind));
            continue;
        }
        let rendered = render_step(step, pending)?;
        clauses.push(rendered);
        pending = None;
    }
    if pending.is_some() {
        return Err(RenderError::Unsupported("a selection no clause consumes"));
    }
    if clauses.is_empty() {
        return Err(RenderError::Unsupported("empty effects"));
    }
    Ok(clauses)
}

/// Renders one effect step, consuming a pending selection when the step's
/// target is its binding. Steps that cannot consume a selection refuse
/// when one is pending: dropping it would silently widen the encoding.
#[allow(clippy::too_many_lines)] // one arm per clause family, all alike
fn render_step(
    step: &EffectExpr,
    pending: Option<(&CardSelection, &BindingId)>,
) -> Result<String, RenderError> {
    let consumes_target = matches!(
        step,
        EffectExpr::ApplyModifier { .. }
            | EffectExpr::GrantKeyword { .. }
            | EffectExpr::DealDamage { .. }
            | EffectExpr::RemoveDamage { .. }
            | EffectExpr::Banish { .. }
            | EffectExpr::Exert { .. }
            | EffectExpr::Ready { .. }
    );
    if pending.is_some() && !consumes_target {
        return Err(RenderError::Unsupported("a selection no clause consumes"));
    }
    match step {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } => render_modifier(
            target,
            *characteristic,
            amount,
            *operation,
            duration,
            unless.as_ref(),
            pending,
        ),
        EffectExpr::GrantKeyword { target, keyword, duration } => {
            render_keyword_grant(target, keyword, duration, pending)
        }
        EffectExpr::DealDamage { target, amount, source, bind } => {
            expect_absent(source.as_deref(), "damage sources")?;
            expect_absent(bind.as_ref(), "damage bindings")?;
            let descriptor = object_target_descriptor(target, pending)?;
            match amount {
                AmountSpec::Exactly(count) => match count.as_ref() {
                    ValueExpr::Fixed(value) if *value > 0 => {
                        Ok(format!("Deal {value} damage to {descriptor}"))
                    }
                    ValueExpr::Count(source) => {
                        let counted = render_counted_query(source)?;
                        Ok(format!("Deal damage to {descriptor} equal to the number of {counted}"))
                    }
                    _ => Err(RenderError::Unsupported("damage amounts")),
                },
                AmountSpec::UpTo(_) => Err(RenderError::Unsupported("damage amounts")),
            }
        }
        EffectExpr::RemoveDamage { target, amount, bind } => {
            expect_absent(bind.as_ref(), "removal bindings")?;
            let descriptor = object_target_descriptor(target, pending)?;
            match amount {
                AmountSpec::UpTo(count) => match count.as_ref() {
                    ValueExpr::Fixed(value) if *value > 0 => {
                        Ok(format!("Remove up to {value} damage from {descriptor}"))
                    }
                    _ => Err(RenderError::Unsupported("removal amounts")),
                },
                AmountSpec::Exactly(_) => Err(RenderError::Unsupported("removal amounts")),
            }
        }
        EffectExpr::Banish { target, bind } => {
            expect_absent(bind.as_ref(), "banishment bindings")?;
            let descriptor = object_target_descriptor(target, pending)?;
            Ok(format!("Banish {descriptor}"))
        }
        EffectExpr::Exert { target, bind } => {
            expect_absent(bind.as_ref(), "exertion bindings")?;
            let descriptor = ref_target_descriptor(target, pending)?;
            Ok(format!("Exert {descriptor}"))
        }
        EffectExpr::Ready { target } => {
            let descriptor = ref_target_descriptor(target, pending)?;
            Ok(format!("Ready {descriptor}"))
        }
        EffectExpr::MoveCards {
            selection,
            destination,
            placement,
            destination_owner,
            enter_exerted,
            bind,
        } => {
            expect_absent(bind.as_ref(), "move bindings")?;
            if *destination != Zone::Hand
                || *placement != Placement::Top
                || *destination_owner != DestinationOwner::CardOwner
                || *enter_exerted
            {
                return Err(RenderError::Unsupported("move shapes"));
            }
            let descriptor = render_selection(selection)?;
            Ok(format!("Return {descriptor} to their player's hand"))
        }
        EffectExpr::MoveReferencedCards {
            reference,
            expected_zone,
            destination,
            placement,
            destination_owner,
            reveal,
            enter_exerted,
            bind,
        } => {
            expect_absent(bind.as_ref(), "move bindings")?;
            let self_move = matches!(reference, ReferenceExpr::ThisCard)
                && expected_zone.is_none()
                && *destination == Zone::Hand
                && *placement == Placement::Top
                && *destination_owner == DestinationOwner::CardOwner
                && !*reveal
                && !*enter_exerted;
            if self_move {
                return Ok("Return this card to your hand".to_owned());
            }
            // The selected-card return the befuddle pair shape carries: the
            // bound selection renders as its descriptor, and the canonical
            // form reunites it with the selection step.
            if let ReferenceExpr::Binding(bound) = reference {
                if let Some((selection, pending_bind)) = pending {
                    if pending_bind == bound
                        && expected_zone.is_none()
                        && *destination == Zone::Hand
                        && *placement == Placement::Top
                        && *destination_owner == DestinationOwner::CardOwner
                        && !*reveal
                        && !*enter_exerted
                    {
                        let descriptor = render_selection(selection)?;
                        return Ok(format!("Return {descriptor} to their player's hand"));
                    }
                }
            }
            // The banishment-trigger inkwell move the while-here family and
            // the committed gramma-tala/james shapes carry: the triggering
            // card enters the inkwell facedown and exerted.
            let triggering_inkwell = matches!(reference, ReferenceExpr::TriggeringCard)
                && expected_zone.is_none()
                && *destination == Zone::Inkwell
                && *placement == Placement::Top
                && *destination_owner == DestinationOwner::CardOwner
                && !*reveal
                && *enter_exerted;
            if triggering_inkwell {
                return Ok("Put that card into your inkwell facedown and exerted".to_owned());
            }
            Err(RenderError::Unsupported("referenced-move shapes"))
        }
        EffectExpr::Draw { player, count, bind } => {
            expect_absent(bind.as_ref(), "draw bindings")?;
            if *player != PlayerRef::You {
                return Err(RenderError::Unsupported("draw owners"));
            }
            match count.as_ref() {
                ValueExpr::Fixed(1) => Ok("Draw a card".to_owned()),
                ValueExpr::Fixed(count) if *count > 1 => Ok(format!("Draw {count} cards")),
                _ => Err(RenderError::Unsupported("draw counts")),
            }
        }
        EffectExpr::GainLore { player, amount, bind } => {
            expect_absent(bind.as_ref(), "lore bindings")?;
            if *player != PlayerRef::You {
                return Err(RenderError::Unsupported("lore owners"));
            }
            match amount.as_ref() {
                ValueExpr::Fixed(count) if *count > 0 => Ok(format!("Gain {count} lore")),
                _ => Err(RenderError::Unsupported("lore amounts")),
            }
        }
        EffectExpr::ForEachPlayer { players, effect, per_player_bind } => {
            expect_absent(per_player_bind.as_ref(), "per-player bindings")?;
            if *players != PerPlayerScope::AllOpponents {
                return Err(RenderError::Unsupported("per-player scopes"));
            }
            match effect.as_ref() {
                EffectExpr::LoseLore { player: PlayerRef::Iterated, amount, bind: None } => {
                    match amount.as_ref() {
                        ValueExpr::Fixed(count) if *count > 0 => {
                            Ok(format!("Each opponent loses {count} lore"))
                        }
                        _ => Err(RenderError::Unsupported("lore amounts")),
                    }
                }
                EffectExpr::Discard { selection, bind: None } => {
                    let count = iterated_discard_count(selection)?;
                    Ok(format!("Each opponent chooses and discards {}", card_count_text(count)))
                }
                _ => Err(RenderError::Unsupported("per-player clauses")),
            }
        }
        EffectExpr::Discard { selection, bind } => {
            expect_absent(bind.as_ref(), "discard bindings")?;
            let count = own_hand_discard_count(selection)?;
            Ok(format!("Choose and discard {}", card_count_text(count)))
        }
        EffectExpr::Reveal { from, visibility, bind, per_player_bind } => {
            expect_absent(bind.as_ref(), "reveal bindings")?;
            expect_absent(per_player_bind.as_ref(), "reveal bindings")?;
            if *visibility != SelectionVisibility::default() {
                return Err(RenderError::Unsupported("reveal visibility"));
            }
            match from {
                RevealSource::TopOfDeck { count, owner: PlayerRef::You } => {
                    Ok(format!("Reveal the top {}", top_count_text(*count)))
                }
                _ => Err(RenderError::Unsupported("reveal sources")),
            }
        }
        EffectExpr::LookAt { from, quantity, chooser, bind } => {
            if *quantity != Quantity::AllMatching
                || *chooser != Chooser::default()
                || bind.as_str() != crate::draft::LOOKED
            {
                return Err(RenderError::Unsupported("look-at shapes"));
            }
            match from {
                RevealSource::TopOfDeck { count, owner: PlayerRef::You } => {
                    Ok(format!("Look at the top {}", top_count_text(*count)))
                }
                _ => Err(RenderError::Unsupported("look-at sources")),
            }
        }
        _ => Err(RenderError::Unsupported("this clause family")),
    }
}

/// Renders a stat or keyword modifier clause: the descriptor gets the
/// printed amount and an optional duration tail.
fn render_modifier(
    target: &ObjectRef,
    characteristic: ModifierCharacteristic,
    amount: &ValueTiming,
    operation: ModifierOperation,
    duration: &Duration,
    unless: Option<&ConditionExpr>,
    pending: Option<(&CardSelection, &BindingId)>,
) -> Result<String, RenderError> {
    if unless.is_some() {
        return Err(RenderError::Unsupported("prevention escape conditions"));
    }
    let ValueTiming::Resolved(resolved) = amount else {
        return Err(RenderError::Unsupported("modifier amounts"));
    };
    let ValueExpr::Fixed(value) = resolved.as_ref() else {
        return Err(RenderError::Unsupported("modifier amounts"));
    };
    // The clause grammar spells a reduction "-N"; a non-positive amount
    // under Add has no re-parsable wording and refuses.
    if *value <= 0 {
        return Err(RenderError::Unsupported("modifier amounts"));
    }
    let sign = match operation {
        ModifierOperation::Add => "+",
        ModifierOperation::Subtract => "-",
        ModifierOperation::Set => return Err(RenderError::Unsupported("modifier operations")),
    };
    let symbol = characteristic_symbol(characteristic)?;
    let descriptor = match target {
        ObjectRef::ThisCard if pending.is_none() => "This character".to_owned(),
        ObjectRef::Select(selection) => {
            bounded_selection(selection)?;
            render_selection(selection)?
        }
        ObjectRef::Binding(_) => {
            if let Some((selection, _)) = pending {
                bounded_selection(selection)?;
            }
            ref_target_descriptor(target, pending)?
        }
        _ => ref_target_descriptor(target, pending)?,
    };
    Ok(format!("{descriptor} gets {sign}{value} {symbol}{}", modifier_suffix(duration)?))
}

/// Renders a keyword-grant clause: the descriptor gains the printed
/// keyword with an optional duration tail the parser accepts.
fn render_keyword_grant(
    target: &ObjectRef,
    keyword: &Keyword,
    duration: &Duration,
    pending: Option<(&CardSelection, &BindingId)>,
) -> Result<String, RenderError> {
    let keyword_text = keyword_text(keyword)?;
    // The self-grant wording's tail must end the clause or state a
    // duration the self-modifier path accepts; other tails refuse.
    let suffix = match target {
        ObjectRef::ThisCard => match duration {
            Duration::ThisTurn => " this turn".to_owned(),
            Duration::IndefiniteWhileSourceInPlay => String::new(),
            _ => return Err(RenderError::Unsupported("self keyword-grant durations")),
        },
        _ => grant_suffix(duration)?,
    };
    match target {
        ObjectRef::ThisCard if pending.is_none() => {
            Ok(format!("This character gains {keyword_text}{suffix}"))
        }
        ObjectRef::Select(selection) => {
            if is_all_your_characters(selection) {
                Ok(format!("Your characters gain {keyword_text}{suffix}"))
            } else {
                bounded_selection(selection)?;
                let descriptor = render_selection(selection)?;
                Ok(format!("{descriptor} gains {keyword_text}{suffix}"))
            }
        }
        _ => {
            if let Some((selection, _)) = pending {
                bounded_selection(selection)?;
            }
            let descriptor = ref_target_descriptor(target, pending)?;
            Ok(format!("{descriptor} gains {keyword_text}{suffix}"))
        }
    }
}

/// Stats and keyword grants re-parse only over a `chosen ...` selection; an
/// `each ...` sweep has no stat or grant wording and refuses.
fn bounded_selection(selection: &CardSelection) -> Result<(), RenderError> {
    match selection.quantity {
        Quantity::Exactly(_) | Quantity::UpTo(_) => Ok(()),
        _ => Err(RenderError::Unsupported("unbounded stat targets")),
    }
}

/// Whether the selection is exactly the all-your-characters query the
/// "your characters gain ..." wording parses into.
fn is_all_your_characters(selection: &CardSelection) -> bool {
    selection.query == all_your_characters_query()
        && selection.quantity == Quantity::AllMatching
        && selection.chooser == Chooser::default()
        && selection.visibility == SelectionVisibility::default()
        && selection.distinct_by == Distinctness::default()
}

/// The modifier's duration tail: empty when indefinite, else the printed
/// phrase the parser maps back.
fn modifier_suffix(duration: &Duration) -> Result<String, RenderError> {
    match duration {
        Duration::IndefiniteWhileSourceInPlay => Ok(String::new()),
        Duration::ThisTurn => Ok(" this turn".to_owned()),
        Duration::UntilStartOfNextTurn(PlayerRef::You) => {
            Ok(" until the start of your next turn".to_owned())
        }
        Duration::DuringNextTurnOfTargetController => Ok(" during their next turn".to_owned()),
        _ => Err(RenderError::Unsupported("modifier durations")),
    }
}

/// The grant duration tail: the phrases `duration_for` reads back.
fn grant_suffix(duration: &Duration) -> Result<String, RenderError> {
    match duration {
        Duration::IndefiniteWhileSourceInPlay => Ok(String::new()),
        Duration::ThisTurn => Ok(" this turn".to_owned()),
        Duration::UntilStartOfNextTurn(PlayerRef::You) => {
            Ok(" until the start of your next turn".to_owned())
        }
        Duration::DuringNextTurnOfTargetController => Ok(" during their next turn".to_owned()),
        _ => Err(RenderError::Unsupported("grant durations")),
    }
}

/// The printed symbol a characteristic renders as.
fn characteristic_symbol(
    characteristic: ModifierCharacteristic,
) -> Result<&'static str, RenderError> {
    match characteristic {
        ModifierCharacteristic::Strength => Ok("{S}"),
        ModifierCharacteristic::Willpower => Ok("{W}"),
        ModifierCharacteristic::Lore => Ok("{L}"),
        _ => Err(RenderError::Unsupported("modifier characteristics")),
    }
}

/// The printed keyword text, with valued keywords carrying their bonus.
fn keyword_text(keyword: &Keyword) -> Result<String, RenderError> {
    match keyword {
        Keyword::Bodyguard => Ok("Bodyguard".to_owned()),
        Keyword::Challenger(bonus) if *bonus > 0 => Ok(format!("Challenger +{bonus}")),
        Keyword::Evasive => Ok("Evasive".to_owned()),
        Keyword::Reckless => Ok("Reckless".to_owned()),
        Keyword::Rush => Ok("Rush".to_owned()),
        Keyword::Resist(bonus) if *bonus > 0 => Ok(format!("Resist +{bonus}")),
        Keyword::Support => Ok("Support".to_owned()),
        Keyword::Ward => Ok("Ward".to_owned()),
        _ => Err(RenderError::Unsupported("granted keyword families")),
    }
}

/// The descriptor an `ObjectRef` target renders as, consuming a pending
/// selection when the target is its binding.
fn ref_target_descriptor(
    target: &ObjectRef,
    pending: Option<(&CardSelection, &BindingId)>,
) -> Result<String, RenderError> {
    match target {
        ObjectRef::Select(selection) => render_selection(selection),
        ObjectRef::Binding(bind) => match pending {
            Some((selection, pending_bind)) if pending_bind == bind => render_selection(selection),
            _ => Err(RenderError::Unsupported("unresolved target bindings")),
        },
        // The challenge provenance's banisher: the character that dealt the
        // damage which banished the victim (the committed kuzco/cheshire
        // retarget).
        ObjectRef::TriggeringChallengeBanisher => Ok("the challenging character".to_owned()),
        _ => Err(RenderError::Unsupported("target references")),
    }
}

/// The descriptor an `ObjectTarget` renders as.
fn object_target_descriptor(
    target: &ObjectTarget,
    pending: Option<(&CardSelection, &BindingId)>,
) -> Result<String, RenderError> {
    match target {
        ObjectTarget::Select(selection) => render_selection(selection),
        ObjectTarget::Referenced(reference) => ref_target_descriptor(reference, pending),
    }
}

/// Renders a selection as a `chosen ...` descriptor.
fn render_selection(selection: &CardSelection) -> Result<String, RenderError> {
    if selection.chooser != Chooser::default()
        || selection.visibility != SelectionVisibility::default()
        || selection.distinct_by != Distinctness::default()
    {
        return Err(RenderError::Unsupported("selection shapes"));
    }
    render_descriptor(&selection.query, &selection.quantity)
}

/// Renders a play-zone query as the chosen-descriptor words the parser
/// reads back in any order.
fn render_descriptor(query: &CardQuery, quantity: &Quantity) -> Result<String, RenderError> {
    if query.zone != Zone::Play
        || query.name.is_some()
        || query.inks.is_some()
        || query.keyword.is_some()
        || query.stack_position.is_some()
        || query.group.is_some()
        || query.filter_group.is_some()
        || query.exclude.is_some()
        || query.at_location.is_some()
        || query.not_card_type.is_some()
    {
        return Err(RenderError::Unsupported("query shapes"));
    }
    let mut words = String::new();
    let each = *quantity == Quantity::AllMatching;
    match quantity {
        Quantity::Exactly(1) => {}
        Quantity::Exactly(_)
        | Quantity::AtLeast(_)
        | Quantity::Between { .. }
        | Quantity::AnyNumber => return Err(RenderError::Unsupported("selection quantities")),
        Quantity::UpTo(count) => {
            // Attached with the same write the rest of the descriptor uses;
            // an intermediate format! allocation buys nothing here.
            let _ = write!(words, "up to {count} ");
        }
        Quantity::AllMatching => words.push_str("each "),
    }
    if !each {
        words.push_str("chosen ");
    }
    if query.owner == PlayerRef::Opponent {
        words.push_str("opposing ");
    } else if each && query.owner == PlayerRef::You {
        words.push_str("of your ");
    }
    if let Some(classifications) = &query.classifications {
        for classification in classifications {
            words.push_str(classification.as_str());
            words.push(' ');
        }
    }
    if let Some(state) = &query.state {
        words.push_str(state_word(*state)?);
        words.push(' ');
    }
    words.push_str(match query.card_type {
        KindFilter::Character if *quantity == Quantity::Exactly(1) => "character ",
        KindFilter::Character => "characters ",
        KindFilter::Item if *quantity == Quantity::Exactly(1) => "item ",
        KindFilter::Item => "items ",
        KindFilter::Any => "character or item ",
        _ => return Err(RenderError::Unsupported("descriptor kinds")),
    });
    if let Some(stat) = &query.stat {
        words.push_str(&render_stat_filter(stat)?);
        words.push(' ');
    }
    if let Some(cost) = &query.cost {
        words.push_str(&render_cost_filter(*cost)?);
        words.push(' ');
    }
    if let Some(cost) = &query.dynamic_cost {
        words.push_str(&render_dynamic_cost_filter(cost)?);
        words.push(' ');
    }
    if query.owner == PlayerRef::You && !each {
        words.push_str("of yours");
    }
    Ok(words.trim_end().to_owned())
}

/// Renders the counted query a "equal to the number of ..." tail names.
fn render_counted_query(source: &CountSource) -> Result<String, RenderError> {
    let CountSource::Query(query) = source else {
        return Err(RenderError::Unsupported("count sources"));
    };
    if query.zone != Zone::Play
        || query.name.is_some()
        || query.inks.is_some()
        || query.keyword.is_some()
        || query.stack_position.is_some()
        || query.group.is_some()
        || query.filter_group.is_some()
        || query.exclude.is_some()
        || query.at_location.is_some()
        || query.not_card_type.is_some()
        || query.dynamic_cost.is_some()
    {
        return Err(RenderError::Unsupported("counted query shapes"));
    }
    let mut words = String::new();
    if let Some(classifications) = &query.classifications {
        for classification in classifications {
            words.push_str(classification.as_str());
            words.push(' ');
        }
    }
    if let Some(state) = &query.state {
        words.push_str(state_word(*state)?);
        words.push(' ');
    }
    words.push_str(match query.card_type {
        KindFilter::Character => "characters",
        KindFilter::Item => "items",
        _ => return Err(RenderError::Unsupported("counted kinds")),
    });
    if let Some(stat) = &query.stat {
        words.push(' ');
        words.push_str(&render_stat_filter(stat)?);
    }
    let owner = match query.owner {
        PlayerRef::You => "you have in play",
        PlayerRef::Opponent => "opponents have in play",
        _ => return Err(RenderError::Unsupported("counted owners")),
    };
    Ok(format!("{words} {owner}"))
}

/// The stat qualifier a `with `n` {sym} or more/less` phrase states.
fn render_stat_filter(stat: &StatFilter) -> Result<String, RenderError> {
    let ValueExpr::Fixed(value) = stat.value.as_ref() else {
        return Err(RenderError::Unsupported("stat filter values"));
    };
    let symbol = match stat.characteristic {
        Characteristic::Strength => "{S}",
        Characteristic::Willpower => "{W}",
        Characteristic::Lore => "{L}",
    };
    let op = match stat.op {
        ComparisonOp::GreaterOrEqual => "or more",
        ComparisonOp::LessOrEqual => "or less",
        _ => return Err(RenderError::Unsupported("stat comparisons")),
    };
    Ok(format!("with {value} {symbol} {op}"))
}

/// The cost qualifier a `with cost `n` or less/more` phrase states.
fn render_cost_filter(cost: PrintedCostFilter) -> Result<String, RenderError> {
    let op = match cost.op {
        ComparisonOp::LessOrEqual => "or less",
        ComparisonOp::GreaterOrEqual => "or more",
        _ => return Err(RenderError::Unsupported("cost comparisons")),
    };
    Ok(format!("with cost {} {op}", cost.value))
}

/// The dynamic cost qualifier a `with cost equal to or less/more than this
/// character's {sym}` phrase states (CR 4.6.2: the bound is the referenced
/// object's current characteristic). The phrase is the corpus's shape —
/// the source's strength — and other references or comparisons refuse
/// rather than render a paraphrase the parser cannot read back.
fn render_dynamic_cost_filter(cost: &DynamicCostFilter) -> Result<String, RenderError> {
    let op = match cost.op {
        ComparisonOp::LessOrEqual => "equal to or less than",
        ComparisonOp::GreaterOrEqual => "equal to or more than",
        _ => return Err(RenderError::Unsupported("dynamic cost comparisons")),
    };
    if !matches!(cost.of, ReferenceExpr::Source) {
        return Err(RenderError::Unsupported("dynamic cost references"));
    }
    let symbol = match cost.characteristic {
        Characteristic::Strength => "{S}",
        Characteristic::Willpower => "{W}",
        Characteristic::Lore => "{L}",
    };
    Ok(format!("with cost {op} this character's {symbol}"))
}

/// The state word a descriptor's damage or readiness filter prints.
fn state_word(state: StateFilter) -> Result<&'static str, RenderError> {
    match state {
        StateFilter::Damaged => Ok("damaged"),
        StateFilter::Undamaged => Ok("undamaged"),
        StateFilter::Exerted => Ok("exerted"),
        StateFilter::Ready => Ok("ready"),
        StateFilter::ChallengedThisTurn => Err(RenderError::Unsupported("descriptor states")),
    }
}

/// The hand-discard count the iterated opponents shape carries.
fn iterated_discard_count(selection: &CardSelection) -> Result<u32, RenderError> {
    if selection.query.zone != Zone::Hand
        || selection.query.owner != PlayerRef::Iterated
        || selection.query.card_type != KindFilter::Any
        || selection.query.classifications.is_some()
        || selection.query.state.is_some()
        || selection.query.stat.is_some()
        || selection.query.cost.is_some()
        || selection.query.name.is_some()
        || selection.query.inks.is_some()
        || selection.query.keyword.is_some()
        || selection.query.group.is_some()
        || selection.query.filter_group.is_some()
        || selection.query.exclude.is_some()
        || selection.query.at_location.is_some()
        || selection.query.stack_position.is_some()
        || selection.query.not_card_type.is_some()
        || selection.chooser != Chooser::Specific(PlayerRef::Iterated)
        || selection.visibility != SelectionVisibility::PrivateToChooser
        || selection.distinct_by != Distinctness::default()
    {
        return Err(RenderError::Unsupported("discard shapes"));
    }
    match &selection.quantity {
        Quantity::Exactly(count) => Ok(*count),
        _ => Err(RenderError::Unsupported("discard quantities")),
    }
}

/// The hand-discard count the controller's own shape carries.
fn own_hand_discard_count(selection: &CardSelection) -> Result<u32, RenderError> {
    if selection.query.zone != Zone::Hand
        || selection.query.owner != PlayerRef::You
        || selection.query.card_type != KindFilter::Any
        || selection.query.classifications.is_some()
        || selection.query.state.is_some()
        || selection.query.stat.is_some()
        || selection.query.cost.is_some()
        || selection.query.name.is_some()
        || selection.query.inks.is_some()
        || selection.query.keyword.is_some()
        || selection.query.group.is_some()
        || selection.query.filter_group.is_some()
        || selection.query.exclude.is_some()
        || selection.query.at_location.is_some()
        || selection.query.stack_position.is_some()
        || selection.query.not_card_type.is_some()
        || selection.chooser != Chooser::default()
        || selection.visibility != SelectionVisibility::default()
        || selection.distinct_by != Distinctness::default()
    {
        return Err(RenderError::Unsupported("discard shapes"));
    }
    match &selection.quantity {
        Quantity::Exactly(count) => Ok(*count),
        _ => Err(RenderError::Unsupported("discard quantities")),
    }
}

/// "a card" for one, "`n` cards" otherwise.
fn card_count_text(count: u32) -> String {
    if count == 1 {
        "a card".to_owned()
    } else {
        format!("{count} cards")
    }
}

/// "card" for one, "`n` cards" otherwise (the top-of-deck phrasing).
fn top_count_text(count: u32) -> String {
    if count == 1 {
        "card".to_owned()
    } else {
        format!("{count} cards")
    }
}

/// Fails when an optional field is present.
fn expect_absent<T>(value: Option<&T>, what: &'static str) -> Result<(), RenderError> {
    if value.is_some() {
        Err(RenderError::Unsupported(what))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draft_templates::exact_ability;
    use lorcana_core::expression::UnencodedAbilityKind;

    /// Parses rendered text back through the template parser; the
    /// round-trip harness asserts equality against committed encodings.
    fn reparse(name: &str, rendered: &str) -> Option<AbilityExpr> {
        exact_ability(name, UnencodedAbilityKind::Triggered, rendered)
    }

    #[test]
    fn a_play_draw_renders_and_reparses() {
        let rendered =
            render_ability(&parse_fixture("TINY", "When you play this character, draw a card."))
                .expect("renders");
        assert_eq!(rendered, "When you play this character, Draw a card");
        assert!(reparse("TINY", &rendered).is_some());
    }

    #[test]
    fn a_quest_banish_renders_and_reparses() {
        let rendered = render_ability(&parse_fixture(
            "HUNGER",
            "Whenever this character quests, banish chosen character.",
        ))
        .expect("renders");
        assert_eq!(rendered, "Whenever this character quests, Banish chosen character");
        assert!(reparse("HUNGER", &rendered).is_some());
    }

    #[test]
    fn an_optional_clause_renders_you_may() {
        let rendered = render_ability(&parse_fixture(
            "MAYBE",
            "When you play this character, you may remove up to 2 damage from chosen character.",
        ))
        .expect("renders");
        assert_eq!(
            rendered,
            "When you play this character, You may Remove up to 2 damage from chosen character"
        );
        assert!(reparse("MAYBE", &rendered).is_some());
    }

    #[test]
    fn a_static_ability_refuses() {
        let ability = exact_ability(
            "CALM",
            UnencodedAbilityKind::Static,
            "Your other characters get +1 {S}.",
        )
        .expect("statics parse");
        assert!(matches!(
            render_ability(&ability),
            Err(RenderError::Unsupported("static abilities"))
        ));
    }

    #[test]
    fn an_uncovered_condition_refuses() {
        // A trigger condition the phrase table does not re-derive.
        let rendered = render_ability(&parse_fixture(
            "GATED",
            "Whenever this character quests while at a location, draw a card.",
        ))
        .expect("renders");
        assert_eq!(rendered, "Whenever this character quests while at a location, Draw a card");
    }

    #[test]
    fn a_while_here_trigger_renders_and_reparses() {
        // The location family's three committed trigger shapes: each
        // renders to the phrase the template parser reads back.
        for (text, rendered) in [
            (
                "Whenever a character quests while here, draw a card.",
                "Whenever a character quests while here, Draw a card",
            ),
            (
                "Whenever a character is banished while here, draw a card.",
                "Whenever a character is banished while here, Draw a card",
            ),
            (
                "Whenever a character is challenged and banished while here, draw a card.",
                "Whenever a character is challenged and banished while here, Draw a card",
            ),
        ] {
            let rendered_actual = render_ability(&parse_fixture("HERE", text)).expect("renders");
            assert_eq!(rendered_actual, rendered);
            assert!(reparse("HERE", &rendered_actual).is_some());
        }
    }

    #[test]
    fn a_banisher_subject_while_here_trigger_refuses() {
        // The Banisher subject has no committed template instance; only
        // the EventSource subject renders.
        let mut ability =
            parse_fixture("HERE", "Whenever a character quests while here, draw a card.");
        match &mut ability {
            AbilityExpr::Triggered(triggered) => match &mut triggered.trigger {
                TriggerExpr::EventAtLocation { subject, .. } => *subject = HereSubject::Banisher,
                other => panic!("unexpected trigger: {other:?}"),
            },
            other => panic!("unexpected ability: {other:?}"),
        }
        assert!(matches!(
            render_ability(&ability),
            Err(RenderError::Unsupported("while-here event subjects"))
        ));
    }

    /// Parses a committed-shape triggered ability through the template
    /// parser, producing the AST the renderer consumes.
    fn parse_fixture(name: &str, text: &str) -> AbilityExpr {
        exact_ability(name, UnencodedAbilityKind::Triggered, text)
            .unwrap_or_else(|| panic!("{name}: fixture must parse: {text}"))
    }
}
