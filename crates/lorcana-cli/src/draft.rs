//! Output-only ability drafting for one card.
//!
//! Suggested clauses are built from typed AST constructors for a small,
//! tested set of wording patterns and printed as command output; no command
//! writes drafts into card files. Printed text is matched clause by clause
//! (sentence periods and ", then" boundaries separate ordered clauses) and
//! matched clauses compose into one suggestion; a clause matching no
//! pattern is skipped, and the report echoes the full printed text so a
//! partial suggestion stays visible. Glyphs render in the engine's braced
//! notation everywhere text is displayed or stored.

use std::path::Path;

use lorcana_cards::format::to_canonical_ron;
use lorcana_core::expression::{
    AbilityExpr, AmountSpec, BindingId, CardQuery, CardSelection, Characteristic, Chooser,
    ComparisonOp, ConditionExpr, CostExpr, CountSource, DestinationOwner, Distinctness, Duration,
    DynamicCostFilter, EffectExpr, GroupFilter, Keyword, KeywordKind, KindFilter,
    ModifierCharacteristic, ModifierOperation, ObjectRef, ObjectTarget, PerPlayerScope, Placement,
    PlayerRef, Predicate, PrintedCostFilter, Quantity, ReferenceExpr, RevealSource,
    SelectionVisibility, ShuffleScope, StatFilter, StateFilter, StaticAbility, StaticModifier,
    StaticTarget, UnencodedAbilityKind, ValueExpr, ValueTiming, Zone,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Classification};

/// The binding every action-effect suggestion establishes for its chosen
/// character, so the modifier clause references a selection instead of
/// guessing a target from the printed text.
const CHOSEN: &str = "chosen";

/// The binding a look-at suggestion establishes, the name the corpus's
/// look-at encoding carries.
pub(crate) const LOOKED: &str = "looked";

/// The binding the look-at family's hand selection establishes, the name
/// the corpus's look-at encodings carry for the card taken into hand.
const TAKEN: &str = "taken";

/// The binding the reveal-and-take family's reveal step establishes, the
/// name the corpus's reveal encodings carry for the revealed group
/// (Lucky – The 15th Puppy). The canonicalizer renames `Select` binds
/// positionally but not the group references inside `Reveal`/`MoveCards`
/// queries, so the family must carry the committed spelling exactly.
const REVEALED: &str = "revealed";

/// The binding the cost-lore selection establishes, the name the corpus's
/// Magica encoding carries for the selected item whose printed cost the
/// lore gain reads. Like the reveal family's names, the `If`/`GainLore`
/// carriers are not positionally renamed, so the committed spelling is
/// load-bearing.
const ITEM: &str = "item";

/// One placeholder's drafting verdict: where the clause lives, the printed
/// text, and the typed suggestion when a pattern matched.
struct Suggestion {
    /// The ability's printed name, or "action effect" for a definition-level
    /// effect placeholder.
    source: String,
    /// The placeholder's printed rules text, rendered in the braced glyph
    /// notation.
    text: String,
    /// The suggested typed clause, when a pattern matched.
    clause: Option<SuggestedClause>,
}

/// A suggested clause for one placeholder.
#[derive(Debug, Eq, PartialEq)]
enum SuggestedClause {
    /// A whole ability replacing an `AbilityExpr::Unencoded` placeholder.
    Ability(AbilityExpr),
    /// An effect clause replacing an `EffectExpr::Unencoded` placeholder, or
    /// the effect wording of an ability placeholder whose trigger or cost
    /// cannot be inferred.
    Effect(EffectExpr),
}

/// Prints suggested clauses for the card's unencoded placeholders.
///
/// The report is command output only: nothing is ever written under the
/// cards directory.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load or the ID is
/// invalid or unknown.
pub(crate) fn draft(cards_dir: &Path, id: &str) -> Result<String, String> {
    let definition_id =
        id.parse::<CardDefinitionId>().map_err(|_| format!("invalid card id: {id}"))?;
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let definition =
        registry.definition(&definition_id).ok_or_else(|| format!("unknown card id: {id}"))?;
    let drafts = suggestions(definition);
    report(definition, &drafts)
}

/// The pure drafting core: one suggestion per unencoded ability placeholder
/// and per unencoded action effect, in definition field order.
fn suggestions(definition: &CardDefinition) -> Vec<Suggestion> {
    let mut drafts = Vec::new();
    for ability in &definition.abilities {
        if let AbilityExpr::Unencoded { name, kind, text } = ability {
            drafts.push(Suggestion {
                source: format!("ability {name} (declared kind: {kind:?})"),
                text: braced_symbols(text),
                clause: ability_clause(name, *kind, text),
            });
        }
    }
    for effect in &definition.effects {
        if let EffectExpr::Unencoded { text } = effect {
            drafts.push(Suggestion {
                source: "action effect".to_owned(),
                text: braced_symbols(text),
                clause: effect_clause(text),
            });
        }
    }
    drafts
}

/// The suggested ability for an `AbilityExpr::Unencoded` placeholder. An
/// exact template match (trigger prefix plus fully matching effect, or a
/// complete static) comes first: it is the shape the applier writes and the
/// oracle pins. Otherwise a wording that parses as a static modifier drafts
/// a static ability; the declared kind is named in the report so a triggered
/// or activated placeholder's mismatch stays visible and the human adapts
/// it. Otherwise the effect patterns run: an effect wording is inferable
/// from the printed text even when the trigger or activation cost is not, so
/// the parsed effect clauses arrive unwrapped for the human to place inside
/// the declared kind.
fn ability_clause(name: &str, kind: UnencodedAbilityKind, text: &str) -> Option<SuggestedClause> {
    if let Some(ability) = crate::draft_templates::exact_ability(name, kind, text) {
        return Some(SuggestedClause::Ability(ability));
    }
    // The fallback paths match effect clauses only: the printed activation
    // cost prefix is cost, not effect, and the applier's activated
    // templates already handled the cost-bearing forms above.
    let effect_text = strip_activation_prefix(text);
    if let Some(modifier) = static_modifier(effect_text) {
        return Some(SuggestedClause::Ability(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some(name.to_owned()),
            // The suggestion must be paste-ready in the engine's notation; the
            // placeholder itself keeps the source's printed glyphs.
            text: Some(braced_symbols(text)),
            condition: None,
            duration: duration_for(effect_text),
            modifier,
        }))));
    }
    effect_clause(effect_text)
}

/// The text after a printed activation-cost prefix, or the text unchanged
/// when no prefix heads it. The pre-dash side is a cost when it opens with
/// the exert glyph, an ink amount, a source banishment, or a self-discard —
/// the committed cost vocabulary's openings; whatever follows a comma is
/// further obligations of the same cost.
fn strip_activation_prefix(text: &str) -> &str {
    let Some((prefix, rest)) = text.split_once('—') else { return text };
    let prefix = prefix.trim();
    let costed = strip_ci(prefix, "{e}").is_some()
        || prefix
            .find(|ch: char| ch.is_ascii_digit())
            .is_some_and(|end| strip_ci(prefix[end..].trim_start(), "{i}").is_some())
        || strip_ci(prefix, "banish this").is_some()
        || strip_ci(prefix, "choose and discard").is_some();
    if costed {
        rest.trim_start()
    } else {
        text
    }
}

/// The engine's braced stat, ink, and exert notation for the research
/// sources' printed glyphs, pinned against the set 1 encodings (Stolen
/// Scimitar, Eye of the Fates). Applied to rendered suggestions, the
/// report's printed-text echo, and the texts `import-set --write` stores, so
/// every rendered or stored text carries the corpus convention; the pinned
/// research snapshots themselves are never modified. The set 3/4 research
/// sources print the willpower glyph ⛉ (the 2026-12-29 crosscheck audit
/// found it against `{w}` on pride-lands-pride-rock), so it maps to `{W}`.
pub(crate) fn braced_symbols(text: &str) -> String {
    text.replace('¤', "{S}")
        .replace('◊', "{L}")
        .replace('⬡', "{I}")
        .replace('⟳', "{E}")
        .replace('⛉', "{W}")
}

/// The suggested effect for unencoded action effects and for ability
/// placeholders whose wording carries no static modifier: every clause
/// whose wording matches a pattern composes, in printed order, into one
/// suggestion.
fn effect_clause(text: &str) -> Option<SuggestedClause> {
    let steps = compose_effect(text, false)?;
    match steps.len() {
        0 => None,
        1 => steps.into_iter().last().map(SuggestedClause::Effect),
        _ => Some(SuggestedClause::Effect(EffectExpr::Sequence(steps))),
    }
}

/// The composed outcome of one effect text: the steps the consumed clauses
/// composed into, in printed order; the non-reminder clauses no pattern
/// consumed; the reminder clauses both modes ignore; and the optional/total
/// clause counts the mixing rule reads. The strict mode (the applier's)
/// refuses whenever `unconsumed` would be non-empty, so the fields only
/// carry content in the collecting mode.
pub(crate) struct Composed {
    /// The steps the consumed clauses composed into.
    pub steps: Vec<EffectExpr>,
    /// The non-reminder clauses no pattern consumed, in printed order.
    pub unconsumed: Vec<String>,
    /// The reminder clauses ignored: generated from typed data, never
    /// encoded (the apply tier's reminder rule).
    pub reminders: Vec<String>,
    /// Optional ("you may") clauses among the non-reminder clauses.
    pub optional_clauses: usize,
    /// All non-reminder clauses seen.
    pub total_clauses: usize,
}

/// The composed steps for a printed effect text. `strict` is the applier's
/// mode: every non-reminder clause must match, and conditional clauses
/// refuse. Both modes share the shape rules the committed corpus pins:
/// single-clause object effects target an inline selection (no binding
/// step), a wholly optional wording wraps in `Optional`, and "X and Y"
/// splits when both halves are player-level effects.
pub(crate) fn compose_effect(text: &str, strict: bool) -> Option<Vec<EffectExpr>> {
    compose(text, strict).map(|composed| composed.steps)
}

/// The shared clause composer behind [`compose_effect`]. The strict mode is
/// the applier's all-or-nothing match; the collecting mode accumulates the
/// clauses the vocabulary could not consume instead of refusing, so the
/// propose tier can report them (and refuse the proposal on them). Both
/// modes share the shape rules, the family pre-passes, and the wrapping
/// tail, so a collecting composition with an empty remainder is exactly the
/// strict composition.
pub(crate) fn compose(text: &str, strict: bool) -> Option<Composed> {
    let reminders: Vec<String> =
        clauses(text).into_iter().filter(|clause| is_reminder_clause(clause)).collect();
    if strict {
        if let Some((choice, bullet_reminders)) = modal_choice(text) {
            // A claimed modal header: the choice composes whole, and the
            // reminder clauses the mode composition ignored are the
            // composition's reminders (task 2.1's mode-header family).
            return Some(Composed {
                steps: vec![choice],
                unconsumed: Vec::new(),
                reminders: bullet_reminders,
                optional_clauses: 0,
                total_clauses: 0,
            });
        }
        if modal_header(text).is_some() {
            // A modal header the mode templates do not claim states a choice
            // among modes the vocabulary cannot synthesize: composing the
            // modes as a sequence would silently resolve all of them, and a
            // partial mode match would silently narrow the printed options.
            return None;
        }
    }
    let whole = |steps: Vec<EffectExpr>| Composed {
        steps,
        unconsumed: Vec::new(),
        reminders: reminders.clone(),
        optional_clauses: 0,
        total_clauses: 0,
    };
    // The look-at family composes as a whole before the clause loop: its
    // "You may reveal/put ..." clause states quantity optionality (an UpTo
    // selection, the committed corpus's shape), not an Optional wrapper, so
    // the loop's mixed optional/mandatory rule does not describe it.
    if let Some(steps) = look_at_family(text) {
        return Some(whole(steps));
    }
    // The reveal-and-take family composes the same way: its "You may put
    // each ..." clause states an AnyNumber selection over the revealed
    // group (the committed Lucky shape), not an Optional wrapper.
    if let Some(steps) = reveal_take_family(text) {
        return Some(whole(steps));
    }
    // The draw-then-discard family composes as a whole before the clause
    // loop: "you may draw a card, then choose and discard a card" is one
    // optional sequence (the committed cinderella-knight-in-training and
    // simba-future-king shape). The clause loop's ", then" split would read
    // the mandatory discard as a clause beside the optional draw — a mixing
    // the vocabulary refuses — so the whole-text match keeps it whole.
    if let Some(steps) = draw_then_discard_family(text) {
        return Some(whole(steps));
    }
    let mut steps = Vec::new();
    let mut unconsumed = Vec::new();
    let mut selections = 0usize;
    let mut optional_clauses = 0usize;
    let mut total_clauses = 0usize;
    for clause in clauses(text) {
        if is_reminder_clause(&clause) {
            continue;
        }
        total_clauses += 1;
        if strict && strip_ci(clause.trim_start(), "if ").is_some() {
            // Conditional effects read their condition through bindings and
            // intervening timing no template synthesizes.
            return None;
        }
        if starts_with_trigger_word(&clause) {
            // A clause led by a trigger word is trigger text the prefix
            // parser did not consume (an action's "Whenever one of your
            // characters quests this turn, gain 1 lore") — never an effect
            // clause; drafting it as one would drop the trigger. The
            // collecting mode records it: a second trigger is a second
            // behavior this composition cannot carry.
            if strict {
                return None;
            }
            unconsumed.push(clause);
            continue;
        }
        if starts_with_you_may(&clause) {
            optional_clauses += 1;
        }
        let matched =
            clause_effect(&clause, selections).or_else(|| and_split_player_clauses(&clause));
        let Some(clause_steps) = matched else {
            if strict {
                return None;
            }
            unconsumed.push(clause);
            continue;
        };
        if matches!(clause_steps.first(), Some(EffectExpr::Select { .. })) {
            selections += 1;
        }
        steps.extend(clause_steps);
    }
    if strict && optional_clauses > 0 && optional_clauses != total_clauses {
        // An optional clause beside mandatory ones reads its outcome
        // through bindings no template synthesizes.
        return None;
    }
    // The suggestion path keeps partial compositions visible: an optional
    // clause beside unmatched ones wraps nothing, and an empty composition
    // wraps nothing either — `Optional` of no steps would state "may do
    // nothing" for clauses the vocabulary never consumed.
    let wrapping = !steps.is_empty() && optional_clauses > 0 && optional_clauses == total_clauses;
    let mut steps = inline_single_selection(steps);
    if wrapping {
        let effect = match steps.len() {
            1 => steps.remove(0),
            _ => EffectExpr::Sequence(steps),
        };
        steps = vec![EffectExpr::Optional { effect: Box::new(effect), bind_outcome: None }];
    }
    Some(Composed { steps, unconsumed, reminders, optional_clauses, total_clauses })
}

/// The steps of a "X and Y" clause whose halves are both player-level
/// effects (no selections): the corpus's "you gain 2 lore and each opponent
/// loses 2 lore" shape. Object-level halves keep the whole-clause path so
/// selection bookkeeping stays simple.
fn and_split_player_clauses(clause: &str) -> Option<Vec<EffectExpr>> {
    let position = find_word_ci(clause, " and ")?;
    let (left, right) = (&clause[..position], clause[position + " and ".len()..].trim_start());
    let left_steps = player_clauses(left.trim())?;
    let right_steps = player_clauses(right)?;
    if left_steps
        .iter()
        .chain(right_steps.iter())
        .any(|step| matches!(step, EffectExpr::Select { .. }))
    {
        return None;
    }
    Some(left_steps.into_iter().chain(right_steps).collect())
}

/// The offset of a word-bounded case-insensitive needle.
fn find_word_ci(haystack: &str, needle: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(position) = find_ci(&haystack[offset..], needle) {
        let absolute = offset + position;
        let before_ok =
            absolute == 0 || !haystack[..absolute].ends_with(|ch: char| ch.is_ascii_alphanumeric());
        let after = absolute + needle.len();
        let after_ok = after == haystack.len()
            || !haystack[after..].starts_with(|ch: char| ch.is_ascii_alphanumeric());
        if before_ok && after_ok {
            return Some(absolute);
        }
        offset = absolute + 1;
    }
    None
}

/// A two-step `Select` + single-effect composition collapses into the
/// effect targeting an inline selection: the committed corpus's shape for
/// one-shot object effects. Multi-clause effects keep explicit bindings.
fn inline_single_selection(steps: Vec<EffectExpr>) -> Vec<EffectExpr> {
    let [first, second] = steps.as_slice() else { return steps };
    let EffectExpr::Select { selection, bind } = first else { return steps.clone() };
    let referenced =
        |target: &ObjectRef| matches!(target, ObjectRef::Binding(name) if name == bind);
    let referenced_target = |target: &ObjectTarget| matches!(target, ObjectTarget::Referenced(reference) if referenced(reference));
    let inlined = match second {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } if referenced(target) => Some(EffectExpr::ApplyModifier {
            target: ObjectRef::Select(selection.clone()),
            characteristic: *characteristic,
            amount: amount.clone(),
            operation: *operation,
            duration: duration.clone(),
            unless: unless.clone(),
        }),
        EffectExpr::DealDamage { target, amount, source, bind } if referenced_target(target) => {
            Some(EffectExpr::DealDamage {
                target: ObjectTarget::Select(selection.clone()),
                amount: amount.clone(),
                source: source.clone(),
                bind: bind.clone(),
            })
        }
        EffectExpr::RemoveDamage { target, amount, bind } if referenced_target(target) => {
            Some(EffectExpr::RemoveDamage {
                target: ObjectTarget::Select(selection.clone()),
                amount: amount.clone(),
                bind: bind.clone(),
            })
        }
        EffectExpr::Banish { target, bind } if referenced_target(target) => {
            Some(EffectExpr::Banish {
                target: ObjectTarget::Select(selection.clone()),
                bind: bind.clone(),
            })
        }
        EffectExpr::Exert { target, bind } if referenced(target) => Some(EffectExpr::Exert {
            target: ObjectRef::Select(selection.clone()),
            bind: bind.clone(),
        }),
        EffectExpr::Ready { target } if referenced(target) => {
            Some(EffectExpr::Ready { target: ObjectRef::Select(selection.clone()) })
        }
        EffectExpr::GrantKeyword { target, keyword, duration } if referenced(target) => {
            Some(EffectExpr::GrantKeyword {
                target: ObjectRef::Select(selection.clone()),
                keyword: keyword.clone(),
                duration: duration.clone(),
            })
        }
        _ => None,
    };
    match inlined {
        Some(effect) => vec![effect],
        None => steps,
    }
}

/// The ordered clauses printed text splits into: sentence periods and
/// ", then" boundaries separate clauses (", then" is sequencing, so its
/// halves keep their written order in the suggestion), each clause is
/// whitespace-collapsed because the research sources wrap lines mid-wording,
/// and parenthetical reminders become their own clauses that simply match
/// nothing.
pub(crate) fn clauses(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(position) = find_ci_outside_parens(rest, ", then") {
        parts.push(&rest[..position]);
        rest = rest[position + ", then".len()..].trim_start_matches([' ', ',']);
    }
    parts.push(rest);
    let mut out = Vec::new();
    for part in parts {
        let mut cursor = part;
        while let Some(end) = next_sentence_end(cursor) {
            push_clause(&mut out, &cursor[..end]);
            cursor = cursor[end..].trim_start_matches(['.', ' ', '\n', '\r', '\t']);
        }
        push_clause(&mut out, cursor);
    }
    out
}

/// The offset of the next sentence-ending period: a `.` followed by
/// whitespace or the end of the text. A period inside a parenthetical
/// reminder does not end the clause: the whole parenthetical stays one
/// clause, so `is_reminder_clause` sees it fully wrapped and both paths
/// ignore it as a generated reminder.
fn next_sentence_end(text: &str) -> Option<usize> {
    let mut offset = 0;
    let mut depth = 0i32;
    while offset < text.len() {
        let ch = text[offset..].chars().next()?;
        if ch == '.' && depth == 0 {
            let after = &text[offset + 1..];
            if after.is_empty() || after.starts_with([' ', '\n', '\r', '\t']) {
                return Some(offset);
            }
        }
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ => {}
        }
        offset += ch.len_utf8();
    }
    None
}

/// The offset of the next case-insensitive `needle` occurrence outside any
/// parenthetical: a separator printed inside a reminder does not split the
/// clause, so the reminder stays one fully-wrapped clause.
fn find_ci_outside_parens(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    let mut depth = 0i32;
    let mut offset = 0;
    while offset < haystack.len() {
        if depth == 0 {
            if let Some(window) = haystack.get(offset..offset + needle.len()) {
                if window.eq_ignore_ascii_case(needle) {
                    return Some(offset);
                }
            }
        }
        let ch = haystack[offset..].chars().next()?;
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ => {}
        }
        offset += ch.len_utf8();
    }
    None
}

fn push_clause(out: &mut Vec<String>, clause: &str) {
    let collapsed = clause.split_whitespace().collect::<Vec<_>>().join(" ");
    if !collapsed.is_empty() {
        out.push(collapsed);
    }
}

/// One clause's suggested steps: player-level effects stand alone; the
/// source's own modifiers target the source directly; effects on game
/// objects select first and reference the binding, because inline
/// selections inside damage effects do not resolve yet. `selection_index`
/// numbers the selections already composed, so a second object clause binds
/// a distinct name instead of overwriting the first.
pub(crate) fn clause_effect(clause: &str, selection_index: usize) -> Option<Vec<EffectExpr>> {
    player_clauses(clause)
        .or_else(|| self_modifier_clause(clause))
        .or_else(|| object_clauses(clause, selection_index))
}

/// The self-modifier clause: `this character gets ±N <symbol>` or `this
/// character gains <keyword>` — the source itself is the target, so no
/// selection is composed (the corpus's Donald Duck – Sleepwalker and Minnie
/// Mouse – Wide-Eyed Diver shape).
fn self_modifier_clause(clause: &str) -> Option<Vec<EffectExpr>> {
    let after_subject = strip_any_word(
        clause.trim_start(),
        &["this character", "this location", "he", "she", "it"],
    )?
    .trim_start()
    .to_owned();
    let after_verb =
        strip_any_word(&after_subject, &["gets", "get", "gains", "gain"])?.trim_start().to_owned();
    if let Some((amount, characteristic, operation, remainder)) = signed_stat(&after_verb) {
        if find_ci(remainder, "for each").is_some() {
            return None;
        }
        return Some(vec![EffectExpr::ApplyModifier {
            target: ObjectRef::ThisCard,
            characteristic,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(amount))),
            operation,
            duration: duration_for(clause),
            unless: None,
        }]);
    }
    let (keyword, remainder) = keyword_at_with_rest(&after_verb)?;
    if !remainder.trim().is_empty()
        && find_ci(remainder, "while").is_none()
        && !is_duration_tail(remainder)
    {
        return None;
    }
    Some(vec![EffectExpr::GrantKeyword {
        target: ObjectRef::ThisCard,
        keyword,
        duration: duration_for(clause),
    }])
}

/// Whether a keyword grant's tail is one of the printed durations the
/// grammar carries: the valued-keyword wording ("This character gains
/// Challenger +2 this turn.") keeps its duration instead of refusing (the
/// committed camilo-madrigal-prankster shape). The tail must end the clause
/// — a second grant or a condition is not a duration.
fn is_duration_tail(tail: &str) -> bool {
    let tail = tail.trim().trim_end_matches('.').trim_end();
    matches!(
        tail.to_ascii_lowercase().as_str(),
        "this turn" | "until the start of your next turn" | "during their next turn"
    )
}

/// The player-level clauses: effects that need no game-object selection.
#[allow(clippy::too_many_lines)] // one arm per pattern family, all alike
fn player_clauses(clause: &str) -> Option<Vec<EffectExpr>> {
    // The challenge-banish retarget: "banish the challenging character"
    // names the event provenance's banisher (the committed cheshire-cat
    // shape), not a fresh selection — a strict whole-clause match. The
    // optional "you may" (the committed kuzco-temperamental/prince-phillip
    // shape) stays in the clause; the wrapping rule states the
    // optionality.
    let banish_clause = strip_ci(clause.trim(), "you may ").map_or(clause.trim(), str::trim_start);
    if let Some(rest) = strip_ci(banish_clause, "banish the challenging character") {
        if rest.trim().is_empty() {
            return Some(vec![EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
                bind: None,
            }]);
        }
    }
    // The "that card" inkwell move under a banishment trigger: the
    // triggering card enters the inkwell facedown and exerted (the
    // committed gramma-tala/james shape). The "you may" stays in the
    // clause; the wrapping rule states the optionality.
    if let Some(steps) = put_that_card_inkwell_pattern(clause) {
        return Some(vec![steps]);
    }
    if let Some(amount) = gain_lore_fixed(clause) {
        return Some(vec![EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }]);
    }
    if let Some(query) = gain_lore_count(clause) {
        return Some(vec![EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(query))))),
            bind: None,
        }]);
    }
    if let Some(steps) = cost_lore_pattern(clause) {
        return Some(steps);
    }
    if let Some(count) = draw_pattern(clause) {
        return Some(vec![EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::Fixed(count)),
            bind: None,
        }]);
    }
    if let Some(effect) = banish_then_draw_pattern(clause) {
        return Some(vec![effect]);
    }
    if let Some(steps) = shuffle_then_draw_pattern(clause) {
        return Some(steps);
    }
    if let Some(amount) = lose_lore_pattern(clause) {
        return Some(vec![EffectExpr::ForEachPlayer {
            players: PerPlayerScope::AllOpponents,
            effect: Box::new(EffectExpr::LoseLore {
                player: PlayerRef::Iterated,
                amount: Box::new(ValueExpr::Fixed(amount)),
                bind: None,
            }),
            per_player_bind: None,
        }]);
    }
    if let Some(count) = per_player_discard_pattern(clause) {
        return Some(vec![iterated_hand_discard(count)]);
    }
    if let Some(count) = discard_self_pattern(clause) {
        return Some(vec![controller_hand_discard(count)]);
    }
    if let Some(count) = reveal_top_pattern(clause) {
        return Some(vec![EffectExpr::Reveal {
            from: RevealSource::TopOfDeck { count, owner: PlayerRef::You },
            visibility: SelectionVisibility::default(),
            bind: None,
            per_player_bind: None,
        }]);
    }
    if let Some(count) = look_at_top_pattern(clause) {
        return Some(vec![EffectExpr::LookAt {
            from: RevealSource::TopOfDeck { count, owner: PlayerRef::You },
            quantity: Quantity::AllMatching,
            chooser: Chooser::default(),
            bind: BindingId::new(LOOKED).ok()?,
        }]);
    }
    if let Some((keyword, duration)) = your_characters_keyword(clause) {
        return Some(vec![EffectExpr::GrantKeyword {
            target: ObjectRef::Select(Box::new(CardSelection {
                query: all_your_characters_query(),
                quantity: Quantity::AllMatching,
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
            keyword,
            duration,
        }]);
    }
    return_pattern(clause).map(|effect| vec![effect])
}

/// The per-opponent discard the corpus's Sudden Chill carries: each
/// opponent privately chooses a card from their own hand.
fn iterated_hand_discard(count: u32) -> EffectExpr {
    EffectExpr::ForEachPlayer {
        players: PerPlayerScope::AllOpponents,
        effect: Box::new(EffectExpr::Discard {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    zone: Zone::Hand,
                    owner: PlayerRef::Iterated,
                    card_type: KindFilter::Any,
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
                },
                quantity: Quantity::Exactly(count),
                chooser: Chooser::Specific(PlayerRef::Iterated),
                visibility: SelectionVisibility::PrivateToChooser,
                distinct_by: Distinctness::default(),
            }),
            bind: None,
        }),
        per_player_bind: None,
    }
}

/// The controller's own discard, the corpus's Ransack shape.
fn controller_hand_discard(count: u32) -> EffectExpr {
    EffectExpr::Discard {
        selection: Box::new(CardSelection {
            query: CardQuery {
                zone: Zone::Hand,
                owner: PlayerRef::You,
                card_type: KindFilter::Any,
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
            },
            quantity: Quantity::Exactly(count),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        bind: None,
    }
}

/// The draw-then-discard family: `you may draw a card, then choose and
/// discard a card` — one optional clause whose two halves sequence (the
/// committed cinderella-knight-in-training shape: `Draw` then the
/// controller's own exactly-one discard). The printed trailing period is
/// the clause's own; nothing else may follow, and a reminder beside it
/// falls through to the clause loop, which refuses the mixing.
fn draw_then_discard_family(text: &str) -> Option<Vec<EffectExpr>> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_suffix('.').unwrap_or(trimmed).trim_end();
    let rest = strip_ci(trimmed, "you may draw a card, then choose and discard a card")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(vec![EffectExpr::Optional {
        effect: Box::new(EffectExpr::Sequence(vec![
            EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            controller_hand_discard(1),
        ])),
        bind_outcome: None,
    }])
}

/// The "that card" inkwell move: `you may put that card into your inkwell
/// facedown and exerted` — the triggering (banished) card enters the
/// inkwell facedown and exerted, typed as `MoveReferencedCards` over the
/// `TriggeringCard` reference (the committed gramma-tala/james shape; the
/// while-here banishment trigger's provenance still names the card). The
/// whole clause must match: a different destination, placement, or subject
/// refuses rather than borrowing the shape.
fn put_that_card_inkwell_pattern(clause: &str) -> Option<EffectExpr> {
    let after_may = strip_ci(clause.trim(), "you may ")?;
    let after_may = after_may.trim_start();
    let rest = strip_ci(after_may, "put that card into your inkwell facedown and exerted")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(EffectExpr::MoveReferencedCards {
        reference: ReferenceExpr::TriggeringCard,
        expected_zone: None,
        destination: Zone::Inkwell,
        placement: Placement::Top,
        destination_owner: DestinationOwner::CardOwner,
        reveal: false,
        enter_exerted: true,
        bind: None,
    })
}

/// The anaphoric quest ban: "They can't quest for the rest of this turn."
/// modifies the most recent selection's binding — the committed
/// go-the-distance/fan-the-flames/shield-of-virtue/the-plank shape. Only
/// this exact form is claimed: other pronoun subjects ("He can't quest ...",
/// "This character can't quest ..."), other scopes, and a missing prior
/// selection stay unclaimed.
fn they_cant_quest_pattern(clause: &str, selection_index: usize) -> Option<Vec<EffectExpr>> {
    if selection_index == 0 {
        return None;
    }
    let tail = clause.trim().trim_end_matches('.').trim_end();
    if !tail.eq_ignore_ascii_case("they can't quest for the rest of this turn") {
        return None;
    }
    let bind = bind_name(selection_index - 1)?;
    Some(vec![EffectExpr::ApplyModifier {
        target: ObjectRef::Binding(bind),
        characteristic: ModifierCharacteristic::CanQuest,
        amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(0))),
        operation: ModifierOperation::Set,
        duration: Duration::ThisTurn,
        unless: None,
    }])
}

/// The object-level clauses: each selects first and references its binding.
fn object_clauses(clause: &str, selection_index: usize) -> Option<Vec<EffectExpr>> {
    // The anaphoric quest ban first: it names no object of its own, it
    // modifies the selection the preceding clause established.
    if let Some(steps) = they_cant_quest_pattern(clause, selection_index) {
        return Some(steps);
    }
    let bind = bind_name(selection_index)?;
    if let Some((chosen, amount, characteristic, operation)) = chosen_stat_pattern(clause) {
        let _ = &chosen;
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(bind),
                characteristic,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(amount))),
                operation,
                duration: duration_for(clause),
                unless: None,
            },
        ]);
    }
    // The double valued-keyword grant comes first: "gains Challenger +2
    // and Resist +2" states two valued grants sharing one selection —
    // the committed charge shape — which the one-keyword pattern cannot
    // carry without halving the wording.
    if let Some((chosen, keyword, second)) = chosen_double_keyword_pattern(clause) {
        let duration = duration_for(clause);
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(bind.clone()),
                keyword,
                duration: duration.clone(),
            },
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(bind),
                keyword: second,
                duration,
            },
        ]);
    }
    if let Some((chosen, keyword)) = chosen_keyword_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(bind),
                keyword,
                duration: duration_for(clause),
            },
        ]);
    }
    if let Some((chosen, amount)) = deal_damage_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind))),
                amount: AmountSpec::Exactly(amount),
                source: None,
                bind: None,
            },
        ]);
    }
    if let Some((chosen, amount)) = remove_damage_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind))),
                amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(amount))),
                bind: None,
            },
        ]);
    }
    if let Some(chosen) = banish_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind))),
                bind: None,
            },
        ]);
    }
    if let Some(chosen) = exert_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::Exert { target: ObjectRef::Binding(bind), bind: None },
        ]);
    }
    if let Some(chosen) = ready_pattern(clause) {
        return Some(vec![
            select_step(chosen, &bind),
            EffectExpr::Ready { target: ObjectRef::Binding(bind) },
        ]);
    }
    None
}

/// The binding an object clause's selection establishes: `chosen` for the
/// first clause of a composed effect, `chosen_2`, `chosen_3`, ... for later
/// ones, so two selections never fight over one name.
fn bind_name(index: usize) -> Option<BindingId> {
    if index == 0 {
        BindingId::new(CHOSEN).ok()
    } else {
        BindingId::new(&format!("{CHOSEN}_{}", index + 1)).ok()
    }
}

/// The selection step an object clause opens over its parsed descriptor.
fn select_step(chosen: ChosenDescriptor, bind: &BindingId) -> EffectExpr {
    EffectExpr::Select {
        selection: Box::new(CardSelection {
            query: chosen.query,
            quantity: chosen.quantity,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        bind: bind.clone(),
    }
}

/// A parsed `chosen ...` object descriptor: the query it selects with and
/// the printed quantity.
struct ChosenDescriptor {
    query: CardQuery,
    quantity: Quantity,
}

/// The query-shaping words an object description carries.
#[derive(Default)]
struct ObjectWords {
    owner: Option<PlayerRef>,
    kind: Option<KindFilter>,
    classifications: Vec<Classification>,
    state: Option<StateFilter>,
    stat: Option<StatFilter>,
    cost: Option<PrintedCostFilter>,
    dynamic_cost: Option<DynamicCostFilter>,
}

/// Parses the query-shaping words at the text's start, left to right, until
/// a word does not fit; the unparseable remainder is returned for the
/// caller's boundary check.
fn object_words(text: &str) -> (ObjectWords, &str) {
    let mut words = ObjectWords::default();
    let mut rest = text;
    loop {
        let trimmed = rest.trim_start();
        let Some((word, after)) = next_object_word(trimmed) else {
            return (words, trimmed);
        };
        match word {
            ObjectWord::Kind(kind) => words.kind = Some(kind),
            ObjectWord::Owner(owner) => words.owner = Some(owner),
            ObjectWord::State(state) => words.state = Some(state),
            ObjectWord::Classification(classification) => {
                words.classifications.push(classification);
            }
            ObjectWord::Stat(stat) => words.stat = Some(stat),
            ObjectWord::Cost(cost) => words.cost = Some(cost),
            ObjectWord::DynamicCost(cost) => words.dynamic_cost = Some(cost),
        }
        rest = after;
    }
}

/// One query-shaping word or phrase of an object description.
enum ObjectWord {
    Kind(KindFilter),
    Owner(PlayerRef),
    State(StateFilter),
    Classification(Classification),
    Stat(StatFilter),
    Cost(PrintedCostFilter),
    DynamicCost(DynamicCostFilter),
}

/// The next descriptor word or phrase at the text's start, if any.
fn next_object_word(text: &str) -> Option<(ObjectWord, &str)> {
    // "character or item" must precede the bare kind words or its first
    // half would parse as a character and strand "or item".
    if let Some(rest) = strip_word(text, "character or item") {
        return Some((ObjectWord::Kind(KindFilter::Any), rest));
    }
    for (token, kind) in [
        ("characters", KindFilter::Character),
        ("character", KindFilter::Character),
        ("items", KindFilter::Item),
        ("item", KindFilter::Item),
    ] {
        if let Some(rest) = strip_word(text, token) {
            return Some((ObjectWord::Kind(kind), rest));
        }
    }
    if let Some(rest) = strip_word(text, "opposing") {
        return Some((ObjectWord::Owner(PlayerRef::Opponent), rest));
    }
    if let Some(rest) = strip_word(text, "of yours") {
        return Some((ObjectWord::Owner(PlayerRef::You), rest));
    }
    for (token, state) in [
        ("damaged", StateFilter::Damaged),
        ("undamaged", StateFilter::Undamaged),
        ("exerted", StateFilter::Exerted),
        ("ready", StateFilter::Ready),
    ] {
        if let Some(rest) = strip_word(text, token) {
            return Some((ObjectWord::State(state), rest));
        }
    }
    if let Some((filter, rest)) = strength_qualifier(text) {
        return Some((ObjectWord::Stat(filter), rest));
    }
    if let Some((filter, rest)) = dynamic_cost_qualifier(text) {
        return Some((ObjectWord::DynamicCost(filter), rest));
    }
    if let Some((filter, rest)) = cost_qualifier(text) {
        return Some((ObjectWord::Cost(filter), rest));
    }
    if let Some((classification, rest)) = classification_at(text) {
        return Some((ObjectWord::Classification(classification), rest));
    }
    None
}

/// The `CardQuery` a descriptor's words build. A classification without a
/// kind word ("chosen Villain") is a character classification.
fn descriptor_query(words: ObjectWords, owner: PlayerRef) -> Option<CardQuery> {
    let kind = match words.kind {
        Some(kind) => kind,
        // A classification without a kind word is a character classification.
        None if !words.classifications.is_empty() => KindFilter::Character,
        None => return None,
    };
    Some(CardQuery {
        zone: Zone::Play,
        owner,
        card_type: kind,
        not_card_type: None,
        classifications: if words.classifications.is_empty() {
            None
        } else {
            Some(words.classifications)
        },
        name: None,
        inks: None,
        cost: words.cost,
        dynamic_cost: words.dynamic_cost,
        keyword: None,
        state: words.state,
        stack_position: None,
        stat: words.stat,
        group: None,
        filter_group: None,
        exclude: None,
        at_location: None,
    })
}

/// Parses `chosen <qualifiers> <kind> <qualifiers>` at the text's start.
/// An unparseable word after the descriptor is a refusal, never a silent
/// widening: the caller sees the leftover text.
fn parse_chosen(text: &str) -> Option<(ChosenDescriptor, &str)> {
    let after_chosen = strip_word(text, "chosen")?.trim_start();
    let (words, rest) = object_words(after_chosen);
    // PlayerRef is no longer Copy (OwnerOf carries a binding), so the
    // owner word is cloned out of the parsed words.
    let owner = words.owner.clone().unwrap_or(PlayerRef::Any);
    let query = descriptor_query(words, owner)?;
    Some((ChosenDescriptor { query, quantity: Quantity::Exactly(1) }, rest))
}

/// The all-matching object descriptor an `each ...` wording names: every
/// matching object in play, with no selection quantity. The printed owner
/// spelling "of your" is normalized here — the descriptor vocabulary spells
/// it "of yours", and `object_words` reads that form.
fn parse_each(text: &str) -> Option<(ChosenDescriptor, &str)> {
    let after_each = strip_word(text.trim_start(), "each")?.trim_start();
    let (after_owner, spelled_owner) = if let Some(rest) = strip_word(after_each, "of your") {
        (rest.trim_start(), Some(PlayerRef::You))
    } else {
        (after_each, None)
    };
    let (mut words, rest) = object_words(after_owner);
    if words.owner.is_none() {
        words.owner = spelled_owner;
    }
    let owner = words.owner.clone().unwrap_or(PlayerRef::Any);
    let query = descriptor_query(words, owner)?;
    Some((ChosenDescriptor { query, quantity: Quantity::AllMatching }, rest))
}

/// The object descriptor at the text's start: a `chosen ...` selection or
/// an `each ...` all-matching sweep.
fn object_descriptor(text: &str) -> Option<(ChosenDescriptor, &str)> {
    chosen_with_quantity(text).or_else(|| parse_each(text))
}

/// The chosen descriptor at the text's start, bare or behind a printed
/// "up to `n`" quantity ("up to 2 chosen characters").
fn chosen_with_quantity(text: &str) -> Option<(ChosenDescriptor, &str)> {
    if let Some((chosen, rest)) = parse_chosen(text) {
        return Some((chosen, rest));
    }
    let after_up_to = strip_ci(text.trim_start(), "up to ")?.trim_start();
    let digits_end = after_up_to.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let count = after_up_to[..digits_end].parse::<u32>().ok()?;
    if count == 0 {
        return None;
    }
    let (mut chosen, rest) = parse_chosen(after_up_to[digits_end..].trim_start())?;
    chosen.quantity = Quantity::UpTo(count);
    Some((chosen, rest))
}

/// The chosen descriptor at its first occurrence in the text, so a trigger
/// prefix ("Whenever this character quests, chosen opposing character ...")
/// does not hide it. The printed quantity comes from an "up to `n`" read
/// directly before the descriptor.
fn located_chosen(text: &str) -> Option<(&str, ChosenDescriptor, &str)> {
    let position = find_ci(text, "chosen ")?;
    let (before, from) = (&text[..position], &text[position..]);
    let (mut chosen, rest) = parse_chosen(from)?;
    chosen.quantity = leading_up_to(before);
    Some((before, chosen, rest))
}

/// The printed selection quantity: `UpTo(count)` when the wording directly
/// before `chosen` ends "up to" plus a number, otherwise exactly one.
fn leading_up_to(before: &str) -> Quantity {
    let trimmed = before.trim_end();
    let digits_start = trimmed.trim_end_matches(|ch: char| ch.is_ascii_digit());
    let digits = &trimmed[digits_start.len()..];
    if digits.is_empty() {
        return Quantity::Exactly(1);
    }
    let head = digits_start.trim_end();
    if ends_with_phrase_ci(head, "up to") {
        if let Ok(count) = digits.parse::<u32>() {
            if count > 0 {
                return Quantity::UpTo(count);
            }
        }
    }
    Quantity::Exactly(1)
}

/// The strength comparison a `with `n` ¤ or more/less` qualifier states.
/// Only printed strength narrows chosen-object wording in the snapshots;
/// willpower has no glyph and lore or ink qualifiers do not occur.
fn strength_qualifier(text: &str) -> Option<(StatFilter, &str)> {
    let after_with = strip_word(text, "with")?.trim_start();
    let digits_end = after_with.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let value = after_with[..digits_end].parse::<i32>().ok()?;
    let symbol = after_with[digits_end..].trim_start();
    let (modifier_characteristic, symbol_len) = characteristic_of_symbol(symbol)?;
    let characteristic = match modifier_characteristic {
        ModifierCharacteristic::Strength => Characteristic::Strength,
        ModifierCharacteristic::Willpower => Characteristic::Willpower,
        ModifierCharacteristic::Lore => Characteristic::Lore,
        ModifierCharacteristic::CanQuest
        | ModifierCharacteristic::CanChallenge
        | ModifierCharacteristic::CanTakeChallengeDamage
        | ModifierCharacteristic::CanReady
        | ModifierCharacteristic::Inkable => return None,
    };
    let rest = symbol[symbol_len..].trim_start();
    let (op, rest) = more_or_less(rest)?;
    Some((StatFilter { characteristic, op, value: Box::new(ValueExpr::Fixed(value)) }, rest))
}

/// The comparison an `or more`/`or less` tail states, returning the rest.
fn more_or_less(text: &str) -> Option<(ComparisonOp, &str)> {
    strip_word(text, "or more")
        .map(|after| (ComparisonOp::GreaterOrEqual, after))
        .or_else(|| strip_word(text, "or less").map(|after| (ComparisonOp::LessOrEqual, after)))
}

/// The printed-cost comparison a `with cost `n` or less/more` qualifier
/// states, the shape the corpus's cost-narrowed returns carry.
fn cost_qualifier(text: &str) -> Option<(PrintedCostFilter, &str)> {
    let after_with = strip_word(text, "with")?.trim_start();
    let after_cost = strip_word(after_with, "cost")?.trim_start();
    let digits_end = after_cost.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let value = after_cost[..digits_end].parse::<u8>().ok()?;
    let rest = after_cost[digits_end..].trim_start();
    let (op, rest) = less_or_more(rest)?;
    Some((PrintedCostFilter { op, value }, rest))
}

/// The comparison a `or less`/`or more` cost tail states, returning the
/// rest (cost qualifiers read "or less" first, the printed form).
fn less_or_more(text: &str) -> Option<(ComparisonOp, &str)> {
    strip_word(text, "or less")
        .map(|after| (ComparisonOp::LessOrEqual, after))
        .or_else(|| strip_word(text, "or more").map(|after| (ComparisonOp::GreaterOrEqual, after)))
}

/// The dynamic cost comparison a `with cost equal to or less/more than this
/// character's {sym}` qualifier states (CR 4.6.2): the bound is the
/// ability source's current characteristic, read at selection time. The
/// needle mirrors `render_dynamic_cost_filter`, so the round-trip harness
/// can prove the two sides agree.
fn dynamic_cost_qualifier(text: &str) -> Option<(DynamicCostFilter, &str)> {
    let after_with = strip_word(text, "with")?.trim_start();
    let after_cost = strip_word(after_with, "cost")?.trim_start();
    let (op, rest) = equal_to_or_less_or_more(after_cost)?;
    let after_reference = strip_word(rest.trim_start(), "this character's")?.trim_start();
    let (modifier_characteristic, symbol_len) = characteristic_of_symbol(after_reference)?;
    let characteristic = match modifier_characteristic {
        ModifierCharacteristic::Strength => Characteristic::Strength,
        ModifierCharacteristic::Willpower => Characteristic::Willpower,
        ModifierCharacteristic::Lore => Characteristic::Lore,
        ModifierCharacteristic::CanQuest
        | ModifierCharacteristic::CanChallenge
        | ModifierCharacteristic::CanTakeChallengeDamage
        | ModifierCharacteristic::CanReady
        | ModifierCharacteristic::Inkable => return None,
    };
    Some((
        DynamicCostFilter { op, of: ReferenceExpr::Source, characteristic },
        &after_reference[symbol_len..],
    ))
}

/// The comparison a `equal to or less/more than` dynamic-cost tail states,
/// returning the rest (the printed form reads "or less" first).
fn equal_to_or_less_or_more(text: &str) -> Option<(ComparisonOp, &str)> {
    strip_word(text, "equal to or less than")
        .map(|after| (ComparisonOp::LessOrEqual, after))
        .or_else(|| {
            strip_word(text, "equal to or more than")
                .map(|after| (ComparisonOp::GreaterOrEqual, after))
        })
}

/// The registered classification at the text's start, trying the two-word
/// form ("Seven Dwarfs") before the single word.
pub(crate) fn classification_at(text: &str) -> Option<(Classification, &str)> {
    let mut words = text.splitn(3, ' ');
    let first = words.next().unwrap_or_default();
    let second = words.next();
    let third = words.next();
    if let (Some(second), Some(_third)) = (second, third) {
        let two_word_len = first.len() + 1 + second.len();
        if let Some(candidate) = text.get(..two_word_len) {
            if let Some(classification) = Classification::from_case_insensitive(candidate) {
                return Some((classification, &text[two_word_len..]));
            }
        }
    }
    let classification = Classification::from_case_insensitive(first)?;
    Some((classification, &text[first.len()..]))
}

/// The static modifier a printed text suggests, trying the stat pattern
/// before the keyword pattern.
fn static_modifier(text: &str) -> Option<StaticModifier> {
    if let Some((amount, characteristic, operation)) = stat_pattern(text) {
        return Some(StaticModifier::Characteristic {
            target: StaticTarget::Source,
            characteristic,
            operation,
            amount: Box::new(ValueExpr::Fixed(amount)),
        });
    }
    keyword_pattern(text)
        .map(|keyword| StaticModifier::GrantKeyword { target: StaticTarget::Source, keyword })
}

/// The stat pattern: `gets +N {S|W|L}` or `gets -N {S|W|L}`, matched
/// case-insensitively; `get` accepts plural subjects. The snapshot's
/// printed symbols (¤ is strength, ◊ is lore) match too, so imported
/// placeholders draft before hand-normalization. A per-object amount
/// ("+1 ◊ for each 1 damage on him") refuses: no fixed suggestion may
/// stand in for a counted one.
fn stat_pattern(text: &str) -> Option<(i32, ModifierCharacteristic, ModifierOperation)> {
    let after_gets = after_any_word(text, &["gets ", "get "])?;
    let (amount, characteristic, operation, remainder) = signed_stat(after_gets)?;
    if find_ci(remainder, "for each").is_some() {
        return None;
    }
    Some((amount, characteristic, operation))
}

/// The chosen-object stat pattern: a `chosen ...` descriptor followed by
/// `gets/gives ±N <symbol>`, or a `give` wording that trails the amount
/// after the descriptor ("you may give chosen character -1 ¤").
fn chosen_stat_pattern(
    text: &str,
) -> Option<(ChosenDescriptor, i32, ModifierCharacteristic, ModifierOperation)> {
    let (before, chosen, rest) = located_chosen(text)?;
    let trimmed = rest.trim_start();
    if let Some(after_verb) = strip_any_word(trimmed, &["gets", "get", "gives", "give"]) {
        let (amount, characteristic, operation, remainder) = signed_stat(after_verb)?;
        stat_tail(remainder)?;
        return Some((chosen, amount, characteristic, operation));
    }
    let before_end = before.trim_end();
    if !ends_with_word_ci(before_end, "give") && !ends_with_word_ci(before_end, "gives") {
        return None;
    }
    let (amount, characteristic, operation, remainder) = signed_stat(trimmed)?;
    stat_tail(remainder)?;
    Some((chosen, amount, characteristic, operation))
}

/// The tail a chosen-object stat wording may carry after its amount: a
/// duration phrase or nothing. Anything else — a second clause, a counted
/// amount — refuses instead of being silently dropped.
fn stat_tail(remainder: &str) -> Option<()> {
    if find_ci(remainder, "for each").is_some() {
        return None;
    }
    let remainder = remainder.trim();
    for phrase in ["this turn", "until the start of your next turn", "during their next turn"] {
        if let Some(rest) = strip_ci(remainder, phrase) {
            if rest.trim().is_empty() {
                return Some(());
            }
        }
    }
    if remainder.is_empty() {
        return Some(());
    }
    None
}

/// The signed stat amount a `±N <symbol>` tail carries, returned with the
/// text after the symbol.
pub(crate) fn signed_stat(
    text: &str,
) -> Option<(i32, ModifierCharacteristic, ModifierOperation, &str)> {
    let signed = text.trim_start();
    let operation =
        if signed.starts_with('-') { ModifierOperation::Subtract } else { ModifierOperation::Add };
    let digits = signed.strip_prefix(['+', '-'])?;
    let digits_end = digits.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = digits[..digits_end].parse::<i32>().ok()?;
    let symbol = digits[digits_end..].trim_start();
    let (characteristic, symbol_len) = characteristic_of_symbol(symbol)?;
    let skipped = digits[digits_end..].len() - symbol.len();
    Some((amount, characteristic, operation, &digits[digits_end + skipped + symbol_len..]))
}

/// The characteristic a printed symbol names, with the symbol's byte length:
/// the braced notation or the research sources' glyphs (¤ is strength, ◊ is
/// lore, ⛉ is willpower — the set 3/4 sources print it where the committed
/// encodings carry `{w}`).
fn characteristic_of_symbol(symbol: &str) -> Option<(ModifierCharacteristic, usize)> {
    for (token, characteristic) in [
        ("{s}", ModifierCharacteristic::Strength),
        ("{w}", ModifierCharacteristic::Willpower),
        ("{l}", ModifierCharacteristic::Lore),
    ] {
        if strip_ci(symbol, token).is_some() {
            return Some((characteristic, token.len()));
        }
    }
    match symbol.chars().next()? {
        '¤' => Some((ModifierCharacteristic::Strength, '¤'.len_utf8())),
        '◊' => Some((ModifierCharacteristic::Lore, '◊'.len_utf8())),
        '⛉' => Some((ModifierCharacteristic::Willpower, '⛉'.len_utf8())),
        _ => None,
    }
}

/// The keyword pattern: `gains <keyword>` for the simple keywords, matched
/// case-insensitively; `gain` accepts plural subjects.
fn keyword_pattern(text: &str) -> Option<Keyword> {
    let after_gains = after_any_word(text, &["gains ", "gain "])?;
    keyword_at(after_gains)
}

/// The keyword a `gains ...` tail names. Challenger and Resist require
/// their printed `+N` value, so an unparsed bonus never suggests a
/// zero-valued keyword.
pub(crate) fn keyword_at(after_gains: &str) -> Option<Keyword> {
    keyword_at_with_rest(after_gains).map(|(keyword, _)| keyword)
}

/// The keyword a `gains ...` tail names, with the text after it: a valued
/// keyword consumes its printed `+N` bonus.
pub(crate) fn keyword_at_with_rest(after_gains: &str) -> Option<(Keyword, &str)> {
    let word_end =
        after_gains.find(|ch: char| !ch.is_ascii_alphabetic()).unwrap_or(after_gains.len());
    let word = after_gains[..word_end].to_ascii_lowercase();
    let rest = &after_gains[word_end..];
    let keyword = match word.as_str() {
        "rush" => Keyword::Rush,
        "evasive" => Keyword::Evasive,
        "ward" => Keyword::Ward,
        "bodyguard" => Keyword::Bodyguard,
        "reckless" => Keyword::Reckless,
        "support" => Keyword::Support,
        "challenger" => challenger_bonus(rest)?,
        "resist" => resist_bonus(rest)?,
        _ => return None,
    };
    let rest = match keyword {
        Keyword::Challenger(_) | Keyword::Resist(_) => {
            let digits = rest.trim_start().strip_prefix('+')?;
            let digits_end = digits.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(digits.len());
            &digits[digits_end..]
        }
        _ => rest,
    };
    Some((keyword, rest))
}

/// Challenger's printed `+N` bonus; a Challenger grant only suggests with
/// one, so an unparsed bonus never becomes a zero-bonus suggestion.
fn challenger_bonus(rest: &str) -> Option<Keyword> {
    let amount = valued_keyword_bonus(rest)?;
    if amount > 0 {
        Some(Keyword::Challenger(amount))
    } else {
        None
    }
}

/// Resist's printed `+N` reduction; like Challenger, a grant only suggests
/// with a parsed positive value.
fn resist_bonus(rest: &str) -> Option<Keyword> {
    let amount = valued_keyword_bonus(rest)?;
    if amount > 0 {
        Some(Keyword::Resist(amount))
    } else {
        None
    }
}

/// The `+N` a keyword grant's tail carries; the number may end the clause.
fn valued_keyword_bonus(rest: &str) -> Option<i32> {
    let digits = rest.trim_start().strip_prefix('+')?;
    let digits_end = digits.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(digits.len());
    if digits_end == 0 {
        return None;
    }
    digits[..digits_end].parse::<i32>().ok()
}

/// The `your characters gain <keyword>` wording: a grant to all of the
/// controller's characters at once, targeted through an inline selection.
/// The keyword tail must end the clause or state a duration — a second
/// keyword or a quoted granted ability ("gain X and Y") has no effect-level
/// template and refuses. "Your other characters" refuses — the exclusion is
/// not parsed here.
fn your_characters_keyword(text: &str) -> Option<(Keyword, Duration)> {
    let after_subject = strip_any_word(text.trim_start(), &["your characters"])?.trim_start();
    let after_gain = strip_any_word(after_subject, &["gains", "gain"])?.trim_start();
    let (keyword, remainder) = keyword_at_with_rest(after_gain)?;
    let remainder = remainder.trim();
    let duration = if remainder.is_empty() {
        Duration::IndefiniteWhileSourceInPlay
    } else if strip_ci(remainder, "this turn").is_some_and(|rest| rest.trim().is_empty()) {
        Duration::ThisTurn
    } else if strip_ci(remainder, "until the start of your next turn")
        .is_some_and(|rest| rest.trim().is_empty())
    {
        Duration::UntilStartOfNextTurn(PlayerRef::You)
    } else {
        return None;
    };
    Some((keyword, duration))
}

/// The all-characters query a `your characters` grant targets, which
/// serializes as the corpus's `YourCharacter` named selector.
pub(crate) fn all_your_characters_query() -> CardQuery {
    CardQuery {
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
        exclude: None,
        at_location: None,
        dynamic_cost: None,
    }
}

/// The keyword filter a `with <keyword>` qualifier names.
fn keyword_kind(word: &str) -> Option<KeywordKind> {
    match word {
        "bodyguard" => Some(KeywordKind::Bodyguard),
        "challenger" => Some(KeywordKind::Challenger),
        "evasive" => Some(KeywordKind::Evasive),
        "reckless" => Some(KeywordKind::Reckless),
        "resist" => Some(KeywordKind::Resist),
        "rush" => Some(KeywordKind::Rush),
        "shift" => Some(KeywordKind::Shift),
        "singer" => Some(KeywordKind::Singer),
        "vanish" => Some(KeywordKind::Vanish),
        "alert" => Some(KeywordKind::Alert),
        "adventurous" => Some(KeywordKind::Adventurous),
        "support" => Some(KeywordKind::Support),
        "ward" => Some(KeywordKind::Ward),
        _ => None,
    }
}

/// The fixed lore gain a `gain `n` lore` clause states, ending the clause.
/// A purpose clause ("... to gain ...") prices another effect and refuses.
fn gain_lore_fixed(text: &str) -> Option<i32> {
    if find_ci(text, " to gain ").is_some() {
        return None;
    }
    if starts_with_for_each(text) {
        return None;
    }
    let after_gain = after_any_word(text, &["gain "])?;
    let digits_end = after_gain.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after_gain[..digits_end].parse::<i32>().ok()?;
    if amount <= 0 {
        return None;
    }
    let rest = strip_word(after_gain[digits_end..].trim_start(), "lore")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(amount)
}

/// Whether the clause opens with a counted quantifier.
fn starts_with_for_each(text: &str) -> bool {
    strip_ci(text.trim_start(), "for each").is_some()
}

/// The counted lore gain a `gain 1 lore for each <description>` clause
/// states. Only the printed single-lore-per-object form matches: the count
/// of matching objects is the whole gain, and a different per-object amount
/// has no typed multiplication to stand in for.
fn gain_lore_count(text: &str) -> Option<CardQuery> {
    if find_ci(text, " to gain ").is_some() {
        return None;
    }
    let after_gain = after_any_word(text, &["gain "])?;
    let digits_end = after_gain.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    if &after_gain[..digits_end] != "1" {
        return None;
    }
    let rest = strip_word(after_gain[digits_end..].trim_start(), "lore")?;
    let after_for = strip_word(rest.trim_start(), "for")?.trim_start();
    let after_each = strip_word(after_for, "each")?.trim_start();
    counted_query(after_each)
}

/// The damage-dealing pattern: `deal `n` damage to chosen ...` or the
/// counted `deal damage to chosen ... equal to the number of characters you
/// have in play`, matched case-insensitively and only for a positive fixed
/// amount. The wording must end the clause: qualifiers the descriptor
/// cannot parse would be silently dropped, while a following sentence is a
/// separate clause the human encodes themselves.
fn deal_damage_pattern(text: &str) -> Option<(ChosenDescriptor, Box<ValueExpr>)> {
    // A purpose clause ("to deal 5 damage to ...") prices another effect;
    // drafting it unconditionally would encode a cost as an effect.
    if find_ci(text, " to deal ").is_some() {
        return None;
    }
    let after_deal = after_any_word(text, &["deal "])?;
    let trimmed = after_deal.trim_start();
    if let Some(rest) = strip_ci(trimmed, "damage to ") {
        let (chosen, tail) = object_descriptor(rest.trim_start())?;
        let counted = strip_ci(tail.trim(), "equal to the number of ")?.trim_start();
        let query = counted_query(counted)?;
        return Some((
            chosen,
            Box::new(ValueExpr::Count(Box::new(CountSource::Query(Box::new(query))))),
        ));
    }
    let digits_end = trimmed.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = trimmed[..digits_end].parse::<i32>().ok()?;
    if amount <= 0 {
        return None;
    }
    let rest = strip_ci(trimmed[digits_end..].trim_start(), "damage to ")?;
    let (chosen, tail) = object_descriptor(rest.trim_start())?;
    if !tail.trim().is_empty() {
        return None;
    }
    Some((chosen, Box::new(ValueExpr::Fixed(amount))))
}

/// The counted description a `the number of <description>` tail names:
/// `<qualifiers> <kind> you/opponents have in play`.
fn counted_query(text: &str) -> Option<CardQuery> {
    let (body, owner) = strip_suffix_ci(text, " you have in play")
        .map(|head| (head, PlayerRef::You))
        .or_else(|| {
            strip_suffix_ci(text, " opponents have in play").map(|head| (head, PlayerRef::Opponent))
        })?;
    let (words, rest) = object_words(body.trim());
    if !rest.is_empty() {
        return None;
    }
    descriptor_query(words, owner)
}

/// The damage-removal pattern: `remove up to `n` damage from chosen ...`,
/// matched case-insensitively and only for a positive amount, with the same
/// clause-boundary rule. "Remove all damage" does not match: no typed value
/// expression counts a character's current damage.
fn remove_damage_pattern(text: &str) -> Option<(ChosenDescriptor, i32)> {
    let after_remove = after_any_word(text, &["remove "])?;
    let after_up_to = strip_ci(after_remove.trim_start(), "up to ")?;
    let digits_end = after_up_to.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after_up_to[..digits_end].parse::<i32>().ok()?;
    if amount <= 0 {
        return None;
    }
    let rest = strip_ci(after_up_to[digits_end..].trim_start(), "damage from ")?;
    let (chosen, tail) = object_descriptor(rest.trim_start())?;
    if !tail.trim().is_empty() {
        return None;
    }
    Some((chosen, amount))
}

/// The banishing pattern: `banish chosen ...` or `banish all ...`, matched
/// case-insensitively and only as a complete clause. Narrowings parse into
/// the descriptor when the query language can express them (classifications,
/// damage state, strength or cost bounds); anything else refuses, so a
/// suggestion never widens the printed selection.
fn banish_pattern(text: &str) -> Option<ChosenDescriptor> {
    let after_banish = after_any_word(text, &["banish "])?;
    let after_banish = after_banish.trim_start();
    // The all-sweep reads through `parse_all` here and only here: the
    // committed corpus carries one all-matching banish precedent (Be
    // Prepared), so deal/exert/ready keep refusing "all" wording.
    let (chosen, rest) = parse_all(after_banish).or_else(|| object_descriptor(after_banish))?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(chosen)
}

/// The all-matching object descriptor an `all ...` wording names: every
/// matching object in play, either side's (Be Prepared's "Banish all
/// characters." encodes `AnyCharacter`, so the owner defaults to Any).
fn parse_all(text: &str) -> Option<(ChosenDescriptor, &str)> {
    let after_all = strip_word(text.trim_start(), "all")?.trim_start();
    let (words, rest) = object_words(after_all);
    let owner = words.owner.clone().unwrap_or(PlayerRef::Any);
    let query = descriptor_query(words, owner)?;
    Some((ChosenDescriptor { query, quantity: Quantity::AllMatching }, rest))
}

/// The exert pattern: `exert chosen ...` as effect wording. The `{E} —`
/// activated-cost notation never matches: it does not contain the word.
fn exert_pattern(text: &str) -> Option<ChosenDescriptor> {
    if find_ci(text, " to exert ").is_some() {
        return None;
    }
    let after_exert = after_any_word(text, &["exert "])?;
    let (chosen, rest) = object_descriptor(after_exert.trim_start())?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(chosen)
}

/// The ready pattern: `ready chosen ...` as effect wording.
fn ready_pattern(text: &str) -> Option<ChosenDescriptor> {
    if find_ci(text, " to ready ").is_some() {
        return None;
    }
    let after_ready = after_any_word(text, &["ready "])?;
    let (chosen, rest) = object_descriptor(after_ready.trim_start())?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(chosen)
}

/// The chosen-object keyword pattern: a `chosen ...` descriptor followed by
/// `gains <keyword>`. The tail after the keyword must be empty or a printed
/// duration: the double valued-keyword form ("and Resist +2") composes
/// through [`chosen_double_keyword_pattern`] instead, and any other tail —
/// a second keyword the valued pair cannot carry, a condition — refuses
/// rather than silently halving the wording.
fn chosen_keyword_pattern(text: &str) -> Option<(ChosenDescriptor, Keyword)> {
    let (_before, chosen, rest) = located_chosen(text)?;
    let after_gains = strip_any_word(rest.trim_start(), &["gains", "gain"])?.trim_start();
    let (keyword, tail) = keyword_at_with_rest(after_gains)?;
    let tail = tail.trim();
    if !matches!(
        tail,
        "" | "this turn" | "until the start of your next turn" | "during their next turn"
    ) {
        return None;
    }
    Some((chosen, keyword))
}

/// The chosen-object double valued-keyword pattern: a `chosen ...`
/// descriptor followed by `gains <valued keyword> and <valued keyword>` —
/// the committed charge shape, where one selection feeds two grants. Both
/// keywords must be the valued pair (Challenger/Resist) carrying their
/// printed `+N`; a mismatched or unvalued keyword refuses rather than
/// dropping a grant, and the tail follows the one-keyword pattern's
/// duration rule. Both print orders match; the grants keep the printed
/// order.
fn chosen_double_keyword_pattern(text: &str) -> Option<(ChosenDescriptor, Keyword, Keyword)> {
    let (_before, chosen, rest) = located_chosen(text)?;
    let after_gains = strip_any_word(rest.trim_start(), &["gains", "gain"])?.trim_start();
    let (keyword, after_first) = keyword_at_with_rest(after_gains)?;
    if !is_valued_grant(&keyword) {
        return None;
    }
    let after_and = strip_any_word(after_first.trim_start(), &["and"])?.trim_start();
    let (second, tail) = keyword_at_with_rest(after_and)?;
    if !is_valued_grant(&second) {
        return None;
    }
    let tail = tail.trim();
    if !matches!(
        tail,
        "" | "this turn" | "until the start of your next turn" | "during their next turn"
    ) {
        return None;
    }
    Some((chosen, keyword, second))
}

/// Whether a parsed keyword is one of the valued grants. Challenger and
/// Resist only ever parse with their positive printed `+N` (the bonus
/// parsers refuse anything else), so this is the valued-pair check the
/// double-grant pattern's typed holes require.
fn is_valued_grant(keyword: &Keyword) -> bool {
    matches!(keyword, Keyword::Challenger(_) | Keyword::Resist(_))
}

/// The draw pattern: an imperative or `you (may) draw` clause drawing a
/// fixed number of the controller's own cards. Third-person subjects ("its
/// player draws", "each player may draw") and per-object amounts ("for each
/// ...") never match, and a purpose clause ("pay 1 ⬡ to draw a card")
/// prices another effect.
fn draw_pattern(text: &str) -> Option<i32> {
    if find_ci(text, " to draw ").is_some() {
        return None;
    }
    // A counted quantifier ("for each character you have here, you may draw
    // a card") is not a fixed draw; the count has no template.
    if starts_with_for_each(text) {
        return None;
    }
    let position = find_ci(text, "draw ")?;
    // The verb must stand alone: "draws a card" carries no "draw " needle.
    if position != 0 && !text[..position].ends_with(' ') {
        return None;
    }
    let subject = text[..position].trim_end();
    if !subject.is_empty()
        && !ends_with_word_ci(subject, "you may")
        && !ends_with_word_ci(subject, "you")
    {
        return None;
    }
    let count = card_count(&text[position + "draw ".len()..])?;
    i32::try_from(count).ok()
}

/// The card count a draw or discard tail carries: `a card` is one, and a
/// printed number must agree in number ("2 cards"). The tail must end the
/// clause, so "for each ..." amounts refuse.
fn card_count(text: &str) -> Option<u32> {
    let trimmed = text.trim_start();
    if let Some(rest) = strip_word(trimmed, "a") {
        let rest = strip_word(rest.trim_start(), "card")?;
        if !rest.trim().is_empty() {
            return None;
        }
        return Some(1);
    }
    let digits_end = trimmed.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let count = trimmed[..digits_end].parse::<u32>().ok()?;
    let rest = strip_word(trimmed[digits_end..].trim_start(), "cards")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(count)
}

/// The pay-then-draw pattern: `you may banish them to draw a card(s)`, the
/// corpus's Chernabog's Followers shape — the source banished as the cost,
/// the draw the payoff. The "you may" is required (the committed spelling),
/// and "them" is the only pronoun with a committed instance: the Magic
/// Broom "banish this character to draw" wording stays a placeholder until
/// its own encoding is committed.
fn banish_then_draw_pattern(clause: &str) -> Option<EffectExpr> {
    if !starts_with_you_may(clause) {
        return None;
    }
    let after = strip_ci(clause.trim_start(), "you may banish them to draw ")?;
    let count = card_count(after)?;
    Some(EffectExpr::PayThen {
        cost: Box::new(CostExpr::BanishSource),
        effect: Box::new(EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::Fixed(i32::try_from(count).ok()?)),
            bind: None,
        }),
        bind_payment: None,
    })
}

/// The shuffle-then-draw pattern: `you may shuffle this card into your deck
/// to draw N cards`, the corpus's Genie shape — the source moves to the
/// deck's top, the deck shuffles, then the draw resolves. The source
/// reference is `Source` (the committed spelling; the canonicalizer does not
/// unify `MoveReferencedCards` references, so it is load-bearing).
fn shuffle_then_draw_pattern(clause: &str) -> Option<Vec<EffectExpr>> {
    if !starts_with_you_may(clause) {
        return None;
    }
    let after = strip_ci(clause.trim_start(), "you may shuffle this card into your deck to draw ")?;
    let count = card_count(after)?;
    Some(vec![
        EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::Source,
            expected_zone: None,
            destination: Zone::Deck,
            placement: Placement::Top,
            destination_owner: DestinationOwner::EffectController,
            reveal: false,
            enter_exerted: false,
            bind: None,
        },
        EffectExpr::Shuffle { zone: Zone::Deck, owner: ShuffleScope::Player(PlayerRef::You) },
        EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::Fixed(i32::try_from(count).ok()?)),
            bind: None,
        },
    ])
}

/// The cost-lore pattern: `gain lore equal to the cost of one of your items
/// in play`, the corpus's Magica shape — select one item, then gain lore
/// equal to its printed cost behind an existence guard (selecting from an
/// empty zone yields nothing, so the gain is conditional). The kind is
/// items only (the committed kind), and the binding name is the committed
/// spelling `item`: the canonicalizer renames `Select` binds positionally
/// but not the references inside `If`/`GainLore`, so the spelling is
/// load-bearing.
fn cost_lore_pattern(clause: &str) -> Option<Vec<EffectExpr>> {
    let after = strip_ci(clause.trim_start(), "gain lore equal to the cost of one of your ")?;
    let after = strip_word(after.trim_start(), "items")?;
    let rest = strip_ci(after.trim_start(), "in play")?;
    if !rest.trim().is_empty() {
        return None;
    }
    let query = CardQuery {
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
    };
    Some(vec![
        EffectExpr::Select {
            selection: Box::new(CardSelection {
                query: query.clone(),
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: BindingId::new(ITEM).ok()?,
        },
        EffectExpr::If {
            condition: ConditionExpr::Predicate(Predicate::CardExists(Box::new(query))),
            then_effect: Box::new(EffectExpr::GainLore {
                player: PlayerRef::You,
                amount: Box::new(ValueExpr::PrintedCost(Box::new(ReferenceExpr::Binding(
                    BindingId::new(ITEM).ok()?,
                )))),
                bind: None,
            }),
            else_effect: None,
        },
    ])
}

/// The lose-lore pattern: `each opponent loses `n` lore`, resolved once per
/// opponent because a bare opponent reference only ever reaches the first.
/// The wording must open the clause, so a compound clause never drops its
/// first half.
fn lose_lore_pattern(text: &str) -> Option<i32> {
    let text = text.trim_start();
    // "each opponent" must open the clause: a compound clause ("you gain 2
    // lore and each opponent loses 2 lore") drops its first half here, which
    // the and-split path handles instead.
    let after = strip_ci(text, "each opponent loses ")?.trim_start();
    let digits_end = after.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after[..digits_end].parse::<i32>().ok()?;
    if amount <= 0 {
        return None;
    }
    let rest = strip_word(after[digits_end..].trim_start(), "lore")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(amount)
}

/// The per-opponent discard pattern: `each opponent chooses and discards
/// `n` card(s)`, the shape the corpus's Sudden Chill carries.
fn per_player_discard_pattern(text: &str) -> Option<u32> {
    let position = find_ci(text, "each opponent chooses and discards ")?;
    let after = &text[position + "each opponent chooses and discards ".len()..];
    card_count(after)
}

/// The self-discard pattern: `choose and discard `n` card(s)`, the shape
/// the corpus's Ransack carries. A subject other than the controller never
/// matches ("the challenging character's player discards ...").
fn discard_self_pattern(text: &str) -> Option<u32> {
    let position = find_ci(text, "choose and discard ")?;
    let after = &text[position + "choose and discard ".len()..];
    card_count(after)
}

/// The reveal pattern: `reveal the top card/N cards of your deck`.
fn reveal_top_pattern(text: &str) -> Option<u32> {
    if find_ci(text, " to reveal ").is_some() {
        return None;
    }
    let after = after_any_word(text, &["reveal "])?;
    let (count, rest) = top_of_deck(after)?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(count)
}

/// The look-at pattern: `look at the top card/N cards of your deck`, the
/// first clause of the corpus's Develop Your Brain shape.
fn look_at_top_pattern(text: &str) -> Option<u32> {
    let after = after_any_word(text, &["look at the top "])?;
    let (count, rest) = top_count(after)?;
    let rest = strip_word(rest.trim_start(), "of")?.trim_start();
    let rest = strip_word(rest, "your deck")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(count)
}

/// The count a `card` / `` `n` cards `` tail carries, returning the rest.
fn top_count(text: &str) -> Option<(u32, &str)> {
    if let Some(rest) = strip_word(text, "card") {
        return Some((1, rest));
    }
    let digits_end = text.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let count = text[..digits_end].parse::<u32>().ok()?;
    let rest = strip_word(text[digits_end..].trim_start(), "cards")?;
    Some((count, rest))
}

/// The `the top <count> ... of your deck` tail, returning the count and the
/// text after "of your deck".
fn top_of_deck(text: &str) -> Option<(u32, &str)> {
    let after_the = strip_word(text.trim_start(), "the")?.trim_start();
    let after_top = strip_word(after_the, "top")?.trim_start();
    let (count, rest) = top_count(after_top)?;
    let rest = strip_word(rest.trim_start(), "of")?.trim_start();
    let rest = strip_word(rest, "your deck")?;
    Some((count, rest))
}

/// One committed move destination: zone, placement, destination owner, and
/// whether the card enters exerted.
type MoveDestination = (Zone, Placement, DestinationOwner, bool);

/// The family's taken-card destination: the effect controller's hand, on
/// top (Be Our Guest, Develop Your Brain).
const TAKEN_HAND: MoveDestination =
    (Zone::Hand, Placement::Top, DestinationOwner::EffectController, false);

/// The family's rest destination: the deck's bottom, the effect
/// controller's (Be Our Guest, Develop Your Brain).
const LOOKED_REST: MoveDestination =
    (Zone::Deck, Placement::Bottom, DestinationOwner::EffectController, false);

/// The look-at family: the corpus's look-at-top-N shapes, composed as a
/// whole because their middle clause states quantity optionality (an `UpTo`
/// selection over the looked group), not an `Optional` wrapper the clause
/// loop's mixed optional/mandatory rule describes. Three committed shapes
/// pin it: Be Our Guest and Ariel – Spectacular Singer (look, reveal a
/// card into hand, the rest to the bottom) and Develop Your Brain (look,
/// one to hand, the other to a stated destination). Any wording outside
/// these shapes declines, and the clause loop retries it clause by clause.
fn look_at_family(text: &str) -> Option<Vec<EffectExpr>> {
    let parts = clauses(text);
    let clauses: Vec<&str> =
        parts.iter().map(String::as_str).filter(|clause| !is_reminder_clause(clause)).collect();
    if clauses.len() < 2 {
        return None;
    }
    let count = look_at_head(clauses[0])?;
    match clauses.len() {
        // Be Our Guest / Ariel – Spectacular Singer: a revealed card joins
        // the hand, the rest goes to the deck's bottom.
        3 if starts_with_you_may(clauses[1]) => {
            let (quantity, kind) = reveal_clause(clauses[1])?;
            rest_clause(clauses[2])?;
            Some(vec![
                look_at_step(count)?,
                taken_select(quantity, kind)?,
                taken_reveal()?,
                taken_move(TAKEN_HAND)?,
                rest_move(LOOKED_REST, LOOKED)?,
            ])
        }
        // Develop Your Brain: one card joins the hand, the other goes to a
        // stated destination.
        2 => {
            let destination = put_one_clause(clauses[1])?;
            Some(vec![
                look_at_step(count)?,
                taken_select(Quantity::Exactly(1), KindFilter::Any)?,
                taken_move(TAKEN_HAND)?,
                rest_move(destination, LOOKED)?,
            ])
        }
        // Dig a Little Deeper: a counted few join the hand, the rest goes to
        // the deck's bottom. Only the mandatory wording composes — the
        // gaston/sisu "you may put one into your hand" wording encodes two
        // contradictory committed shapes and declines.
        3 => {
            let quantity = put_count_clause(clauses[1])?;
            rest_clause(clauses[2])?;
            Some(vec![
                look_at_step(count)?,
                taken_select(quantity, KindFilter::Any)?,
                taken_move(TAKEN_HAND)?,
                rest_move(LOOKED_REST, LOOKED)?,
            ])
        }
        _ => None,
    }
}

/// The family's opening clause: `look at the top <count> card(s) of your
/// deck` at the clause's start. A mid-text "you may look at ..." wording
/// declines here; only the clause-opening shape composes.
fn look_at_head(clause: &str) -> Option<u32> {
    let after = strip_ci(clause.trim_start(), "look at the top ")?;
    let (count, rest) = top_count(after)?;
    let rest = strip_word(rest.trim_start(), "of")?.trim_start();
    let rest = strip_word(rest, "your deck")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(count)
}

/// The reveal-and-take clause: `you may reveal <qty> <kind> card(s) and put
/// it/them into your hand`. The printed quantity is the selection's (an
/// `UpTo`, the committed corpus's shape), never an `Optional` wrapper; a bare
/// printed number without "up to" declines.
fn reveal_clause(clause: &str) -> Option<(Quantity, KindFilter)> {
    let after = strip_ci(clause.trim_start(), "you may reveal ")?;
    let after = after.trim_start();
    if let Some(rest) = strip_word(after, "a").or_else(|| strip_word(after, "an")) {
        let (kind, rest) = reveal_kind(rest.trim_start())?;
        let rest = strip_word(rest.trim_start(), "and put it into your hand")?;
        if !rest.trim().is_empty() {
            return None;
        }
        return Some((Quantity::UpTo(1), kind));
    }
    let after_up_to = strip_ci(after, "up to ")?;
    let digits_end = after_up_to.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let count: u32 = after_up_to[..digits_end].parse().ok()?;
    if count == 0 {
        return None;
    }
    let (kind, rest) = reveal_kind(after_up_to[digits_end..].trim_start())?;
    let rest = strip_word(rest.trim_start(), "and put them into your hand")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some((Quantity::UpTo(count), kind))
}

/// The kind word a reveal clause's `<qty> <kind> card(s)` tail names. The
/// committed corpus carries character (Be Our Guest) and song (Ariel);
/// item and action extend the same attested shape.
fn reveal_kind(rest: &str) -> Option<(KindFilter, &str)> {
    for (token, kind) in [
        ("character cards", KindFilter::Character),
        ("character card", KindFilter::Character),
        ("song cards", KindFilter::Song),
        ("song card", KindFilter::Song),
        ("item cards", KindFilter::Item),
        ("item card", KindFilter::Item),
        ("action cards", KindFilter::Action),
        ("action card", KindFilter::Action),
    ] {
        if let Some(rest) = strip_word(rest, token) {
            return Some((kind, rest));
        }
    }
    None
}

/// The rest clause: `put the rest on the bottom of your deck in any order`,
/// the committed corpus's exact wording (Be Our Guest, Ariel).
fn rest_clause(clause: &str) -> Option<()> {
    let rest =
        strip_ci(clause.trim_start(), "put the rest on the bottom of your deck in any order")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(())
}

/// Develop Your Brain's split clause: `put one into your hand and the other
/// <destination>`. The destination vocabulary is the committed corpus's:
/// the deck bottom, or the inkwell facedown and exerted — a move the corpus
/// spells Inkwell + Top + enter-exerted ("facedown" is implicit in the
/// zone), with the moved card's owner as destination (One Jump Ahead, the
/// corpus's only "your inkwell" encoding).
fn put_one_clause(clause: &str) -> Option<MoveDestination> {
    let after = strip_ci(clause.trim_start(), "put one into your hand and the other ")?;
    if let Some(rest) = strip_ci(after, "on the bottom of the deck") {
        if !rest.trim().is_empty() {
            return None;
        }
        return Some(LOOKED_REST);
    }
    if let Some(rest) = strip_ci(after, "into your inkwell facedown and exerted") {
        if !rest.trim().is_empty() {
            return None;
        }
        return Some((Zone::Inkwell, Placement::Top, DestinationOwner::CardOwner, true));
    }
    None
}

/// The counted put clause: `put <count> into your hand`, mandatory (the
/// "you may put ..." wording declines — see the family's third arm). The
/// count is a printed number or "one".
fn put_count_clause(clause: &str) -> Option<Quantity> {
    let after = strip_ci(clause.trim_start(), "put ")?;
    let after = after.trim_start();
    if let Some(rest) = strip_word(after, "one") {
        let rest = strip_word(rest.trim_start(), "into your hand")?;
        if !rest.trim().is_empty() {
            return None;
        }
        return Some(Quantity::Exactly(1));
    }
    let digits_end = after.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let count: u32 = after[..digits_end].parse().ok()?;
    if count == 0 {
        return None;
    }
    let rest = strip_word(after[digits_end..].trim_start(), "into your hand")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(Quantity::Exactly(count))
}

/// The family's `LookAt` step: the whole looked-at group, bound `looked`.
fn look_at_step(count: u32) -> Option<EffectExpr> {
    Some(EffectExpr::LookAt {
        from: RevealSource::TopOfDeck { count, owner: PlayerRef::You },
        quantity: Quantity::AllMatching,
        chooser: Chooser::default(),
        bind: BindingId::new(LOOKED).ok()?,
    })
}

/// The family's hand selection: cards taken out of the looked group,
/// private to the chooser, bound `taken` (the corpus's name for the group).
fn taken_select(quantity: Quantity, kind: KindFilter) -> Option<EffectExpr> {
    Some(EffectExpr::Select {
        selection: Box::new(CardSelection {
            query: deck_group_query(kind, LOOKED, None, None)?,
            quantity,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::PrivateToChooser,
            distinct_by: Distinctness::default(),
        }),
        bind: BindingId::new(TAKEN).ok()?,
    })
}

/// The family's reveal step: the taken group, shown publicly (Be Our Guest,
/// Ariel).
fn taken_reveal() -> Option<EffectExpr> {
    Some(EffectExpr::Reveal {
        from: RevealSource::Group(BindingId::new(TAKEN).ok()?),
        visibility: SelectionVisibility::default(),
        bind: None,
        per_player_bind: None,
    })
}

/// The move that carries the taken cards to a destination.
fn taken_move(destination: MoveDestination) -> Option<EffectExpr> {
    let (zone, placement, destination_owner, enter_exerted) = destination;
    Some(EffectExpr::MoveCards {
        selection: Box::new(CardSelection {
            query: deck_group_query(KindFilter::Any, TAKEN, None, None)?,
            quantity: Quantity::AllMatching,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        destination: zone,
        placement,
        destination_owner,
        enter_exerted,
        bind: None,
    })
}

/// The move that carries the looked-at or revealed rest — every looked or
/// revealed card that is not taken — to a destination. `rest_group` is the
/// group the rest is filtered from (`looked` for the look-at family,
/// `revealed` for the reveal-and-take family).
fn rest_move(destination: MoveDestination, rest_group: &str) -> Option<EffectExpr> {
    let (zone, placement, destination_owner, enter_exerted) = destination;
    Some(EffectExpr::MoveCards {
        selection: Box::new(CardSelection {
            query: deck_group_query(
                KindFilter::Any,
                rest_group,
                Some(GroupFilter { group: BindingId::new(TAKEN).ok()?, require_member: false }),
                None,
            )?,
            quantity: Quantity::AllMatching,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        destination: zone,
        placement,
        destination_owner,
        enter_exerted,
        bind: None,
    })
}

/// The family's deck query over a bound group: `filter_group` narrows the
/// looked-at or revealed group; `group` adds the taken group's membership
/// test the rest move carries; `cost` narrows by printed cost (the
/// reveal-and-take family's "with cost N or less" hole).
fn deck_group_query(
    card_type: KindFilter,
    filter_group: &str,
    group: Option<GroupFilter>,
    cost: Option<PrintedCostFilter>,
) -> Option<CardQuery> {
    Some(CardQuery {
        zone: Zone::Deck,
        owner: PlayerRef::You,
        card_type,
        not_card_type: None,
        classifications: None,
        name: None,
        inks: None,
        cost,
        keyword: None,
        state: None,
        stack_position: None,
        stat: None,
        group,
        filter_group: Some(BindingId::new(filter_group).ok()?),
        exclude: None,
        at_location: None,
        dynamic_cost: None,
    })
}

/// The reveal-and-take family: the corpus's reveal-top-N shapes, composed
/// as a whole because their middle clause states quantity optionality (an
/// `AnyNumber` selection over the revealed group), not an `Optional` wrapper
/// the clause loop's mixed optional/mandatory rule describes. Pinned by
/// Lucky – The 15th Puppy (GOOD AS NEW): reveal the top N, put each `<kind>`
/// card with cost `<n>` or less into hand, the rest to the deck's bottom. Any
/// wording outside this shape declines, and the clause loop retries it
/// clause by clause.
fn reveal_take_family(text: &str) -> Option<Vec<EffectExpr>> {
    let parts = clauses(text);
    let clauses: Vec<&str> =
        parts.iter().map(String::as_str).filter(|clause| !is_reminder_clause(clause)).collect();
    if clauses.len() != 3 {
        return None;
    }
    let count = reveal_head(clauses[0])?;
    let (kind, cost) = each_cost_clause(clauses[1])?;
    rest_clause(clauses[2])?;
    Some(vec![
        revealed_step(count)?,
        each_taken_select(kind, cost)?,
        taken_move(TAKEN_HAND)?,
        rest_move(LOOKED_REST, REVEALED)?,
    ])
}

/// The family's opening clause: `reveal the top <count> card(s) of your
/// deck` at the clause's start.
fn reveal_head(clause: &str) -> Option<u32> {
    let after = strip_ci(clause.trim_start(), "reveal the top ")?;
    let (count, rest) = top_count(after)?;
    let rest = strip_word(rest.trim_start(), "of")?.trim_start();
    let rest = strip_word(rest, "your deck")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(count)
}

/// The family's take clause: `you may put each <kind> card with cost <n> or
/// less into your hand`. The printed "each" states an `AnyNumber` selection
/// (the committed corpus's shape), never an `Optional` wrapper; the cost
/// qualifier is required (the committed shape), and a cost-less
/// `put each <kind> card` declines.
fn each_cost_clause(clause: &str) -> Option<(KindFilter, PrintedCostFilter)> {
    let after = strip_ci(clause.trim_start(), "you may put each ")?;
    let (kind, rest) = reveal_kind(after.trim_start())?;
    let (cost, rest) = cost_qualifier(rest.trim_start())?;
    let rest = strip_word(rest.trim_start(), "into your hand")?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some((kind, cost))
}

/// The family's `Reveal` step: the whole revealed group, bound `revealed`,
/// shown publicly (Lucky – The 15th Puppy).
fn revealed_step(count: u32) -> Option<EffectExpr> {
    Some(EffectExpr::Reveal {
        from: RevealSource::TopOfDeck { count, owner: PlayerRef::You },
        visibility: SelectionVisibility::default(),
        bind: Some(BindingId::new(REVEALED).ok()?),
        per_player_bind: None,
    })
}

/// The family's hand selection: the cost-narrowed kind taken out of the
/// revealed group, public and bound `taken` (Lucky – The 15th Puppy).
fn each_taken_select(kind: KindFilter, cost: PrintedCostFilter) -> Option<EffectExpr> {
    Some(EffectExpr::Select {
        selection: Box::new(CardSelection {
            query: deck_group_query(kind, REVEALED, None, Some(cost))?,
            quantity: Quantity::AnyNumber,
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        bind: BindingId::new(TAKEN).ok()?,
    })
}

/// The return-to-hand pattern, mirroring the corpus's encodings exactly:
/// `return chosen ... to ... hand` is an inline `MoveCards`
/// (Mother Knows Best), `return this card to your hand` references the
/// carrying card, and `return [a] <kind> card [named N] [with K] from your
/// discard` reads the discard pile (Do It Again, Part of Your World). A
/// purpose clause ("... to return ...") prices another effect and refuses.
fn return_pattern(text: &str) -> Option<EffectExpr> {
    if find_ci(text, " to return ").is_some() {
        return None;
    }
    let after_return = after_any_word(text, &["return "])?.trim_start();
    if let Some(rest) = strip_word(after_return, "this card") {
        let rest = hand_destination(rest.trim_start())?;
        if !rest.trim().is_empty() {
            return None;
        }
        return Some(EffectExpr::MoveReferencedCards {
            reference: ReferenceExpr::ThisCard,
            expected_zone: None,
            destination: Zone::Hand,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            reveal: false,
            enter_exerted: false,
            bind: None,
        });
    }
    if let Some((chosen, rest)) = chosen_with_quantity(after_return) {
        let rest = hand_destination(rest.trim_start())?;
        if !rest.trim().is_empty() {
            return None;
        }
        return Some(EffectExpr::MoveCards {
            selection: Box::new(CardSelection {
                query: chosen.query,
                quantity: chosen.quantity,
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            destination: Zone::Hand,
            placement: Placement::Top,
            destination_owner: DestinationOwner::CardOwner,
            enter_exerted: false,
            bind: None,
        });
    }
    // The unnamed discard-to-hand return: every committed instance (set 1
    // and set 2 alike) spells the destination owner CardOwner, so the
    // template emits that shape in both modes. The named wording refuses
    // inside `discard_return` — its committed encodings contradict.
    discard_return(after_return)
}

/// The hand destination a return wording states. Every corpus return lands
/// in the moved card's owner's hand.
fn hand_destination(text: &str) -> Option<&str> {
    let after_to = strip_word(text, "to")?.trim_start();
    for form in [
        "your hand",
        "their player's hand",
        "its player's hand",
        "its owner's hand",
        "their owner's hand",
    ] {
        if let Some(rest) = strip_word(after_to, form) {
            return Some(rest);
        }
    }
    None
}

/// `return [a|an] <kind> card [with <keyword>] from your discard to ...
/// hand` — the unnamed discard-to-hand return shape.
fn discard_return(text: &str) -> Option<EffectExpr> {
    let after_article = strip_word(text, "a").or_else(|| strip_word(text, "an"))?.trim_start();
    let (card_type, rest) = strip_word(after_article, "character card")
        .map(|rest| (KindFilter::Character, rest))
        .or_else(|| strip_word(after_article, "item card").map(|rest| (KindFilter::Item, rest)))
        .or_else(|| {
            strip_word(after_article, "action card").map(|rest| (KindFilter::Action, rest))
        })?;
    let mut rest = rest.trim_start();
    // A named discard return refuses in both modes: the committed corpus
    // spells the wording two contradictory ways — Captain Hook's flat
    // MoveCards over a CardOwner destination, Nick Wilde's bound Select plus
    // an EffectController move — and the flat shape no parseable committed
    // card carries. A hand round picks the shape per card; the template
    // must not guess.
    if strip_word(rest, "named").is_some() {
        return None;
    }
    let mut keyword = None;
    if let Some(after_with) = strip_word(rest, "with") {
        let tail = after_with.trim_start();
        let word_end = tail.find(|ch: char| !ch.is_ascii_alphabetic()).unwrap_or(tail.len());
        keyword = Some(keyword_kind(&tail[..word_end].to_ascii_lowercase())?);
        rest = tail[word_end..].trim_start();
    }
    let rest = strip_word(rest, "from")?.trim_start();
    let rest = strip_word(rest, "your discard")?.trim_start();
    let rest = hand_destination(rest)?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(EffectExpr::MoveCards {
        selection: Box::new(CardSelection {
            query: CardQuery {
                zone: Zone::Discard,
                owner: PlayerRef::You,
                card_type,
                not_card_type: None,
                classifications: None,
                name: None,
                inks: None,
                cost: None,
                keyword,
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
        }),
        destination: Zone::Hand,
        placement: Placement::Top,
        destination_owner: DestinationOwner::CardOwner,
        enter_exerted: false,
        bind: None,
    })
}

/// The duration a suggestion gets: turn-scoped when the wording says
/// "this turn", until the start of the controller's next turn for that
/// printed duration, the affected object's controller's next turn for
/// "during their next turn", and continuous while the source stays in play
/// otherwise.
fn duration_for(text: &str) -> Duration {
    if find_ci(text, "this turn").is_some() {
        Duration::ThisTurn
    } else if find_ci(text, "until the start of your next turn").is_some() {
        Duration::UntilStartOfNextTurn(PlayerRef::You)
    } else if find_ci(text, "during their next turn").is_some() {
        Duration::DuringNextTurnOfTargetController
    } else {
        Duration::IndefiniteWhileSourceInPlay
    }
}

// ASCII-case-insensitive matching only: the research texts' non-ASCII
// glyphs (¤, ◊, ⟳, ⬡) have no case, so ASCII folding is exact for this
// corpus and keeps every matcher on the original text.

/// The first offset where `needle` occurs, comparing ASCII letters
/// case-insensitively.
pub(crate) fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    for position in 0..=haystack.len() - needle.len() {
        if !haystack.is_char_boundary(position) {
            continue;
        }
        if haystack
            .get(position..position + needle.len())
            .is_some_and(|window| window.eq_ignore_ascii_case(needle))
        {
            return Some(position);
        }
    }
    None
}

/// The text with a case-insensitive `prefix` removed, if it starts there.
pub(crate) fn strip_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() < prefix.len() {
        return None;
    }
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&text[prefix.len()..])
    } else {
        None
    }
}

/// The text with a case-insensitive whole `word` removed, if it starts
/// there: the remainder must be empty or start with a space, so
/// "characters" never matches the "character" token.
pub(crate) fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let after = strip_ci(text, word)?;
    if after.is_empty() || after.starts_with(' ') {
        Some(after)
    } else {
        None
    }
}

/// The text with a case-insensitive whole `word` removed from its start,
/// accepting a following space, comma, or end of text: trigger prefixes end
/// at their comma boundary, so "whenever you play a song, ..." strips the
/// kind word before the comma.
pub(crate) fn strip_prefix_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let after = strip_ci(text, word)?;
    if after.is_empty() || after.starts_with([' ', ',']) {
        Some(after)
    } else {
        None
    }
}

/// Whether a clause opens with a trigger word: in effect position that is
/// unconsumed trigger text, which no effect pattern may match.
pub(crate) fn starts_with_trigger_word(clause: &str) -> bool {
    let trimmed = clause.trim_start();
    strip_ci(trimmed, "when ").is_some() || strip_ci(trimmed, "whenever ").is_some()
}

/// Whether a clause is a fully parenthetical reminder, which both paths
/// ignore: the engine generates reminder text from typed data.
pub(crate) fn is_reminder_clause(clause: &str) -> bool {
    let trimmed = clause.trim();
    trimmed.starts_with('(') && trimmed.ends_with(')')
}

/// Whether a clause opens with the printed optional marker.
pub(crate) fn starts_with_you_may(clause: &str) -> bool {
    strip_word(clause.trim_start(), "you may").is_some()
}

/// The modal header a printed effect text states a choice with: "Choose
/// one:", "Choose 2:", "Choose up to 3:", "Choose any number:". This is the
/// broad detector: it fires on the word "choose" anywhere, so it also
/// catches selection-quantity wordings ("choose up to 3 cards from ...")
/// that are not mode headers. The claimed mode-header family
/// ([`modal_choice_header`]) checks first; whatever it does not claim, this
/// detector refuses, because composing a choice's modes as a sequence would
/// silently resolve all of them. The collecting mode's collectors check this
/// too.
pub(crate) fn modal_header(text: &str) -> Option<&str> {
    let mut offset = 0;
    while let Some(position) = find_ci(&text[offset..], "choose") {
        let start = offset + position;
        let after = text[start + "choose".len()..].trim_start();
        let word = after.split(|ch: char| !ch.is_alphanumeric()).next().unwrap_or_default();
        if matches!(
            word.to_ascii_lowercase().as_str(),
            "one" | "any" | "up" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
        ) {
            return Some(&text[start..]);
        }
        offset = start + "choose".len();
    }
    None
}

/// The choice a claimed modal header states: exactly one mode, up to `n`
/// modes, or any number of modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ModalChoiceKind {
    /// "Choose one:" — exactly one mode resolves.
    One,
    /// "Choose up to N:" — up to `n` modes resolve.
    UpTo(u32),
    /// "Choose any number:" — any number of modes resolve.
    AnyNumber,
}

/// The claimed modal header a printed effect text opens with: the
/// colon-terminated "Choose one:", "Choose up to N:", or "Choose any
/// number:", optionally preceded by "you may ". Returns the choice kind,
/// whether the whole choice is optional, and the text after the header.
///
/// Unlike [`modal_header`], which fires on the word "choose" anywhere in
/// the text, a claimed header must head the effect text and end in a colon:
/// a selection-quantity wording ("choose up to 3 cards from chosen
/// opponent's discard") or an object-naming "Choose one of your characters"
/// is not a mode header and stays unclaimed.
pub(crate) fn modal_choice_header(text: &str) -> Option<(ModalChoiceKind, bool, &str)> {
    let trimmed = text.trim_start();
    let (optional, rest) = match strip_word(trimmed, "you may") {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    if let Some(rest) = strip_ci(rest, "choose one:") {
        return Some((ModalChoiceKind::One, optional, rest.trim_start()));
    }
    if let Some(rest) = strip_ci(rest, "choose any number:") {
        return Some((ModalChoiceKind::AnyNumber, optional, rest.trim_start()));
    }
    if let Some(rest) = strip_ci(rest, "choose up to ") {
        let digits_end = rest.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(rest.len());
        if digits_end > 0 {
            let count: u32 = rest[..digits_end].parse().ok()?;
            if count >= 1 {
                let after = rest[digits_end..].trim_start();
                if let Some(after) = strip_ci(after, ":") {
                    return Some((ModalChoiceKind::UpTo(count), optional, after.trim_start()));
                }
            }
        }
    }
    None
}

/// The modal choice a printed effect text states, when its header is one of
/// the claimed forms and every mode composes through the shared composer's
/// strict mode. All-or-nothing (task 2.2): any mode whose clauses do not all
/// compose refuses the whole ability — a partial choice would silently
/// narrow the printed options. The returned reminders are the parenthetical
/// clauses the mode compositions ignored.
pub(crate) fn modal_choice(text: &str) -> Option<(EffectExpr, Vec<String>)> {
    let (kind, optional, rest) = modal_choice_header(text)?;
    let mut bullets = rest.split('•');
    // The text between the header and the first bullet is not a mode.
    let before_first = bullets.next()?;
    if !before_first.trim().is_empty() {
        return None;
    }
    let mut modes = Vec::new();
    let mut reminders = Vec::new();
    for bullet in bullets {
        let bullet = bullet.trim();
        if bullet.is_empty() {
            return None;
        }
        // Every mode composes through the strict composer: a clause the
        // vocabulary cannot compose leaves `unconsumed` content, which is
        // the whole ability's refusal (a mode is never partially encoded).
        let mut composed = compose(bullet, true)?;
        if composed.steps.is_empty() || !composed.unconsumed.is_empty() {
            return None;
        }
        reminders.extend(composed.reminders);
        let mode = match composed.steps.len() {
            1 => composed.steps.remove(0),
            _ => EffectExpr::Sequence(composed.steps),
        };
        modes.push(mode);
    }
    if modes.is_empty() {
        return None;
    }
    let choice = match kind {
        ModalChoiceKind::One => {
            EffectExpr::ChooseOne { modes, bind_mode: None, chooser: Chooser::default() }
        }
        ModalChoiceKind::UpTo(count) => EffectExpr::ChooseModes {
            modes,
            quantity: Quantity::UpTo(count),
            chooser: Chooser::default(),
        },
        ModalChoiceKind::AnyNumber => EffectExpr::ChooseModes {
            modes,
            quantity: Quantity::AnyNumber,
            chooser: Chooser::default(),
        },
    };
    let choice = if optional {
        EffectExpr::Optional { effect: Box::new(choice), bind_outcome: None }
    } else {
        choice
    };
    Some((choice, reminders))
}

/// The first of `words` whose whole word starts the text, trimmed.
fn strip_any_word<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| strip_word(text, word).map(str::trim_start))
}

/// The text after the first printed occurrence of one of `words` (each
/// including its trailing space), at the start of the text or after a
/// space, so mid-word matches such as "targets" or "forgets" never fire.
/// Listing both inflections covers plural subjects ("gains"/"gain").
pub(crate) fn after_any_word<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        if let Some(rest) = strip_ci(text, word) {
            return Some(rest);
        }
        let spaced = format!(" {word}");
        let position = find_ci(text, &spaced)?;
        Some(&text[position + spaced.len()..])
    })
}

/// The text with a case-insensitive ASCII `suffix` removed, if it ends
/// there.
pub(crate) fn strip_suffix_ci<'a>(text: &'a str, suffix: &str) -> Option<&'a str> {
    let head_len = text.len().checked_sub(suffix.len())?;
    if !text.is_char_boundary(head_len) {
        return None;
    }
    let (head, tail) = text.split_at(head_len);
    if tail.eq_ignore_ascii_case(suffix) {
        Some(head)
    } else {
        None
    }
}

/// Whether the text ends with the whole case-insensitive `word`.
fn ends_with_word_ci(text: &str, word: &str) -> bool {
    if text.len() < word.len() {
        return false;
    }
    let start = text.len() - word.len();
    if !text.is_char_boundary(start) {
        return false;
    }
    let Some(tail) = text.get(start..) else { return false };
    tail.eq_ignore_ascii_case(word)
        && (start == 0 || !text[..start].ends_with(|ch: char| ch.is_ascii_alphanumeric()))
}

/// Whether the text ends with the case-insensitive `phrase` at a word
/// boundary.
fn ends_with_phrase_ci(text: &str, phrase: &str) -> bool {
    if text.len() < phrase.len() {
        return false;
    }
    let start = text.len() - phrase.len();
    if !text.is_char_boundary(start) {
        return false;
    }
    let Some(tail) = text.get(start..) else { return false };
    tail.eq_ignore_ascii_case(phrase) && (start == 0 || text[..start].ends_with(' '))
}

/// Builds the report printed for one card: one block per placeholder with
/// the suggested clause as canonical RON, or a no-suggestion line.
///
/// # Errors
///
/// Returns the `ron` error message when a suggestion cannot be serialised.
fn report(definition: &CardDefinition, drafts: &[Suggestion]) -> Result<String, String> {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(out, "{}: {}", definition.id.as_str(), definition.full_name());
    if drafts.is_empty() {
        let _ = writeln!(out, "\nno unencoded placeholders or action effects on this card");
    }
    for draft in drafts {
        let _ = writeln!(out, "\n{}", draft.source);
        let _ = writeln!(out, "  printed text: {}", draft.text);
        match &draft.clause {
            Some(clause) => {
                let _ = writeln!(out, "  suggested clause (canonical RON):");
                for line in rendered(clause)?.lines() {
                    let _ = writeln!(out, "    {line}");
                }
                // The grammar's canonical printed phrasing: what the
                // round-trip gate reads back. An uncovered shape omits the
                // line rather than paraphrasing.
                let printed = match clause {
                    SuggestedClause::Ability(ability) => {
                        crate::grammar_render::render_ability(ability).ok()
                    }
                    SuggestedClause::Effect(effect) => {
                        crate::grammar_render::render_effect_expr(effect).ok()
                    }
                };
                if let Some(printed) = printed {
                    let _ = writeln!(
                        out,
                        "  canonical text: {}",
                        crate::grammar_render::normalize_text(&printed)
                    );
                }
            }
            None => {
                let _ = writeln!(out, "  no suggestion: the printed text matches no draft pattern");
            }
        }
    }
    let _ = writeln!(out, "\ndrafts are suggestions only; nothing is written under cards/");
    Ok(out)
}

/// Serialises one suggested clause as canonical RON, so the output is
/// exactly the text a card file would carry.
///
/// # Errors
///
/// Returns the `ron` error message when the clause cannot be serialised.
fn rendered(clause: &SuggestedClause) -> Result<String, String> {
    match clause {
        SuggestedClause::Ability(ability) => to_canonical_ron(ability),
        SuggestedClause::Effect(effect) => to_canonical_ron(effect),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::DefaultHasher;
    use std::collections::BTreeSet;
    use std::hash::{Hash, Hasher};
    use std::path::{Path, PathBuf};

    use lorcana_core::expression::UnencodedAbilityKind;
    use lorcana_core::expression::{
        AmountSpec, KindFilter, ObjectRef, ObjectTarget, PlayerRef, TriggerExpr, ValueTiming,
    };
    use lorcana_core::schema::{CardKind, CardName, Ink, InkSet};

    use super::*;

    fn definition(abilities: Vec<AbilityExpr>, effects: Vec<EffectExpr>) -> CardDefinition {
        CardDefinition {
            id: "draft-test-card".parse::<CardDefinitionId>().expect("valid id"),
            name: CardName { name: "Draft Test Card".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amber]).expect("valid inks"),
            cost: 1,
            inkable: true,
            kind: CardKind::Character {
                version: "Test".to_owned(),
                strength: 1,
                willpower: 2,
                lore: 1,
            },
            classifications: vec![],
            text: String::new(),
            keywords: vec![],
            abilities,
            effects,
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn ability_placeholder(name: &str, kind: UnencodedAbilityKind, text: &str) -> AbilityExpr {
        AbilityExpr::Unencoded { name: name.to_owned(), kind, text: text.to_owned() }
    }

    fn effect_placeholder(text: &str) -> EffectExpr {
        EffectExpr::Unencoded { text: text.to_owned() }
    }

    fn real_cards_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    fn chosen_query(kind: KindFilter) -> CardQuery {
        CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::Any,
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
        }
    }

    /// The query target a "your other characters" static grants to: the
    /// committed corpus's owner-scoped, source-excluded shape.
    fn other_characters_target() -> StaticTarget {
        StaticTarget::Query(Box::new(CardQuery {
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
        }))
    }

    /// The inline selection a one-shot object effect targets after the
    /// Select+binding collapse.
    fn inline_selection(kind: KindFilter) -> Box<CardSelection> {
        Box::new(CardSelection {
            query: chosen_query(kind),
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        })
    }

    #[test]
    fn a_gets_plus_stat_wording_suggests_a_static_characteristic_modifier() {
        let card = definition(
            vec![ability_placeholder(
                "GETS STRONGER",
                UnencodedAbilityKind::Static,
                "gets +2 {S} this turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 1);
        let expected = SuggestedClause::Ability(AbilityExpr::Static(Box::new(StaticAbility {
            id: None,
            name: Some("GETS STRONGER".to_owned()),
            text: Some("gets +2 {S} this turn".to_owned()),
            condition: None,
            duration: Duration::ThisTurn,
            modifier: StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(2)),
            },
        })));
        assert_eq!(drafts[0].clause.as_ref(), Some(&expected));
    }

    #[test]
    fn a_gets_minus_stat_wording_suggests_a_subtract_modifier() {
        let card = definition(
            vec![ability_placeholder("GETS WEAKER", UnencodedAbilityKind::Static, "gets -1 {W}")],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Willpower,
                operation: ModifierOperation::Subtract,
                amount: Box::new(ValueExpr::Fixed(1)),
            }
        );
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
    }

    #[test]
    fn a_gains_keyword_wording_suggests_a_static_keyword_grant() {
        let card = definition(
            vec![ability_placeholder("SWIFT", UnencodedAbilityKind::Static, "gains Rush")],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::GrantKeyword { target: StaticTarget::Source, keyword: Keyword::Rush }
        );
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
    }

    #[test]
    fn a_gains_challenger_wording_suggests_a_valued_keyword_grant() {
        let card = definition(
            vec![ability_placeholder(
                "CHALLENGING",
                UnencodedAbilityKind::Static,
                "chosen character gains Challenger +3 this turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::GrantKeyword {
                target: StaticTarget::Source,
                keyword: Keyword::Challenger(3),
            }
        );
        assert_eq!(ability.duration, Duration::ThisTurn);
    }

    #[test]
    fn a_gains_resist_wording_suggests_a_valued_resist_grant() {
        // Set 2's Resist wording drafts through the same grant arm as
        // Challenger, value and duration included.
        let card = definition(
            vec![ability_placeholder(
                "TOUGH",
                UnencodedAbilityKind::Static,
                "Your other characters gain Resist +1. (Damage dealt to them is reduced by 1.)",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::GrantKeyword {
                target: other_characters_target(),
                keyword: Keyword::Resist(1),
            }
        );
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
    }

    #[test]
    fn an_unvalued_resist_wording_suggests_nothing() {
        // Like Challenger, Resist never drafts as a zero-valued grant.
        let card = definition(
            vec![ability_placeholder("TOUGHISH", UnencodedAbilityKind::Static, "gains Resist")],
            vec![],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].clause, None);
    }

    #[test]
    fn a_gains_support_wording_suggests_a_support_keyword_grant() {
        let card = definition(
            vec![ability_placeholder(
                "HELPING",
                UnencodedAbilityKind::Static,
                "Your other characters gain Support.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::GrantKeyword {
                target: other_characters_target(),
                keyword: Keyword::Support
            }
        );
        assert_eq!(ability.duration, Duration::IndefiniteWhileSourceInPlay);
    }

    #[test]
    fn a_plural_stat_wording_suggests_the_same_modifier() {
        let card = definition(
            vec![ability_placeholder(
                "TOGETHER",
                UnencodedAbilityKind::Static,
                "your other characters get +2 {S} until the start of your next turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(
            ability.modifier,
            StaticModifier::Characteristic {
                target: other_characters_target(),
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Add,
                amount: Box::new(ValueExpr::Fixed(2)),
            }
        );
        assert_eq!(ability.duration, Duration::UntilStartOfNextTurn(PlayerRef::You));
    }

    #[test]
    fn an_until_start_of_next_turn_wording_suggests_that_duration() {
        let card = definition(
            vec![ability_placeholder(
                "CHALLENGING LONGER",
                UnencodedAbilityKind::Static,
                "chosen character gains Challenger +3 until the start of your next turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(ability.duration, Duration::UntilStartOfNextTurn(PlayerRef::You));
    }

    #[test]
    fn a_stat_action_wording_suggests_a_chosen_character_modifier() {
        let card =
            definition(vec![], vec![effect_placeholder("chosen character gets +3 {L} this turn")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::ApplyModifier {
            target: ObjectRef::Select(inline_selection(KindFilter::Character)),
            characteristic: ModifierCharacteristic::Lore,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(3))),
            operation: ModifierOperation::Add,
            duration: Duration::ThisTurn,
            unless: None,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_chosen_damaged_stat_wording_narrows_the_selection() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Chosen damaged character gets +3 \u{a4} this turn.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::ApplyModifier { target, .. })) =
            &drafts[0].clause
        else {
            panic!("apply modifier expected");
        };
        let ObjectRef::Select(selection) = target else { panic!("inline selection expected") };
        assert_eq!(selection.query.state, Some(StateFilter::Damaged));
    }

    #[test]
    fn a_give_wording_suggests_a_chosen_modifier() {
        let card = definition(
            vec![],
            vec![effect_placeholder("you may give chosen character -1 \u{a4} this turn")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Optional { effect, .. })) = &drafts[0].clause
        else {
            panic!("optional modifier expected");
        };
        let EffectExpr::ApplyModifier { characteristic, operation, .. } = effect.as_ref() else {
            panic!("apply modifier expected");
        };
        assert_eq!(
            (*characteristic, *operation),
            (ModifierCharacteristic::Strength, ModifierOperation::Subtract)
        );
    }

    #[test]
    fn an_up_to_quantity_wording_suggests_an_up_to_selection() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Up to 2 chosen characters get -1 \u{a4} this turn. Draw a card.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        // A multi-clause composition keeps its binding: two clauses select
        // and act in printed order.
        let Some(EffectExpr::Select { selection, .. }) = clauses.first() else {
            panic!("select first expected");
        };
        assert_eq!(selection.quantity, Quantity::UpTo(2));
        // The draw composes after the modifier.
        assert!(
            matches!(clauses.last(), Some(EffectExpr::Draw { count, .. }) if **count == ValueExpr::Fixed(1))
        );
    }

    #[test]
    fn a_keyword_action_wording_suggests_a_chosen_character_keyword_grant() {
        let card =
            definition(vec![], vec![effect_placeholder("chosen character gains Ward this turn")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::GrantKeyword {
            target: ObjectRef::Select(inline_selection(KindFilter::Character)),
            keyword: Keyword::Ward,
            duration: Duration::ThisTurn,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_resist_action_wording_suggests_a_chosen_resist_grant() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "chosen character gains Resist +1 until the start of your next turn.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::GrantKeyword { target, keyword, duration })) =
            &drafts[0].clause
        else {
            panic!("grant expected");
        };
        let ObjectRef::Select(selection) = target else { panic!("inline selection expected") };
        assert_eq!(selection.query.card_type, KindFilter::Character);
        assert_eq!(keyword, &Keyword::Resist(1));
        assert_eq!(duration, &Duration::UntilStartOfNextTurn(PlayerRef::You));
    }

    #[test]
    fn a_your_characters_resist_wording_grants_to_all_yours() {
        // An all-characters grant targets an inline selection over every
        // your-character, the corpus's multi-target shape.
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Your characters gain Resist +2 until the start of your next turn. (Damage dealt to them is reduced by 2.)",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::GrantKeyword { target, keyword, duration })) =
            &drafts[0].clause
        else {
            panic!("grant expected");
        };
        let ObjectRef::Select(selection) = target else {
            panic!("inline selection target expected");
        };
        assert_eq!(selection.query.owner, PlayerRef::You);
        assert_eq!(selection.quantity, Quantity::AllMatching);
        assert_eq!(keyword, &Keyword::Resist(2));
        assert_eq!(duration, &Duration::UntilStartOfNextTurn(PlayerRef::You));
    }

    #[test]
    fn a_deal_damage_wording_suggests_a_chosen_character_damage_deal() {
        let card =
            definition(vec![], vec![effect_placeholder("Deal 1 damage to chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::DealDamage {
            target: ObjectTarget::Select(inline_selection(KindFilter::Character)),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
            source: None,
            bind: None,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_state_and_owner_narrowed_deal_wording_parses_the_filters() {
        // The exact triggered template drafts the whole ability, filters
        // included.
        let card = definition(
            vec![ability_placeholder(
                "DEAL",
                UnencodedAbilityKind::Triggered,
                "When you play this character, deal 1 damage to chosen damaged opposing character.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Triggered(ability))) = &drafts[0].clause
        else {
            panic!("triggered deal expected");
        };
        assert_eq!(ability.trigger, TriggerExpr::ThisCardPlayed);
        let EffectExpr::DealDamage { target, .. } = &ability.effect else {
            panic!("deal effect expected");
        };
        let ObjectTarget::Select(selection) = target else {
            panic!("inline selection expected");
        };
        assert_eq!(selection.query.owner, PlayerRef::Opponent);
        assert_eq!(selection.query.state, Some(StateFilter::Damaged));
    }

    #[test]
    fn a_count_deal_wording_suggests_a_counted_amount() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Deal damage to chosen character equal to the number of\ncharacters you have in play.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::DealDamage { amount, .. })) =
            &drafts[0].clause
        else {
            panic!("deal expected");
        };
        let AmountSpec::Exactly(value) = amount else {
            panic!("exactly amount expected");
        };
        let ValueExpr::Count(source) = value.as_ref() else {
            panic!("count amount expected");
        };
        let CountSource::Query(query) = source.as_ref() else {
            panic!("query count expected");
        };
        // "characters you have in play" is the YourCharacter selector.
        assert_eq!(query.owner, PlayerRef::You);
        assert_eq!(query.card_type, KindFilter::Character);
    }

    #[test]
    fn a_remove_damage_wording_suggests_an_up_to_damage_removal() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Remove up to 2 damage from chosen character.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::RemoveDamage {
            target: ObjectTarget::Select(inline_selection(KindFilter::Character)),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
            bind: None,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn an_owner_narrowed_remove_wording_targets_your_characters() {
        let card = definition(
            vec![ability_placeholder(
                "REMOVE",
                UnencodedAbilityKind::Triggered,
                "When you play this character, remove up to 1 damage from chosen character of yours.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Triggered(ability))) = &drafts[0].clause
        else {
            panic!("triggered remove expected");
        };
        let EffectExpr::RemoveDamage { target, .. } = &ability.effect else {
            panic!("remove effect expected");
        };
        let ObjectTarget::Select(selection) = target else {
            panic!("inline selection expected");
        };
        assert_eq!(selection.query.owner, PlayerRef::You);
    }

    #[test]
    fn a_banish_wording_suggests_a_chosen_character_banish() {
        let card = definition(vec![], vec![effect_placeholder("Banish chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::Banish {
            target: ObjectTarget::Select(inline_selection(KindFilter::Character)),
            bind: None,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn an_item_banish_wording_selects_items() {
        let card = definition(vec![], vec![effect_placeholder("you may banish chosen item")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Optional { effect, .. })) = &drafts[0].clause
        else {
            panic!("optional banish expected");
        };
        let EffectExpr::Banish { target, .. } = effect.as_ref() else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else { panic!("inline selection expected") };
        assert_eq!(selection.query.card_type, KindFilter::Item);
    }

    #[test]
    fn a_classification_banish_wording_parses_the_classification() {
        let card = definition(vec![], vec![effect_placeholder("Banish chosen Dragon character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Banish { target, .. })) = &drafts[0].clause
        else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else { panic!("inline selection expected") };
        let Some(classifications) = &selection.query.classifications else {
            panic!("classification filter expected");
        };
        assert_eq!(classifications.len(), 1);
        assert_eq!(classifications[0].as_str(), "Dragon");
    }

    #[test]
    fn a_stat_qualifier_banish_wording_parses_the_strength_filter() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Banish chosen character with 5 \u{a4} or more.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Banish { target, .. })) = &drafts[0].clause
        else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else { panic!("inline selection expected") };
        let Some(stat) = &selection.query.stat else {
            panic!("strength filter expected");
        };
        assert_eq!(stat.characteristic, Characteristic::Strength);
        assert_eq!(stat.op, ComparisonOp::GreaterOrEqual);
        assert_eq!(*stat.value, ValueExpr::Fixed(5));
    }

    #[test]
    fn a_state_narrowed_banish_wording_parses_the_state_filter() {
        let card = definition(vec![], vec![effect_placeholder("Banish chosen damaged character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Banish { target, .. })) = &drafts[0].clause
        else {
            panic!("banish expected");
        };
        let ObjectTarget::Select(selection) = target else { panic!("inline selection expected") };
        assert_eq!(selection.query.state, Some(StateFilter::Damaged));
    }

    #[test]
    fn an_exert_wording_suggests_a_chosen_character_exert() {
        let card = definition(vec![], vec![effect_placeholder("Exert chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::Exert {
            target: ObjectRef::Select(inline_selection(KindFilter::Character)),
            bind: None,
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn an_opposing_exert_wording_narrows_the_selection() {
        let card = definition(
            vec![ability_placeholder(
                "EXERT",
                UnencodedAbilityKind::Triggered,
                "When you play this character, exert chosen opposing character with 3 \u{a4} or less.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Triggered(ability))) = &drafts[0].clause
        else {
            panic!("triggered exert expected");
        };
        let EffectExpr::Exert { target, .. } = &ability.effect else {
            panic!("exert effect expected");
        };
        let ObjectRef::Select(selection) = target else { panic!("inline selection expected") };
        assert_eq!(selection.query.owner, PlayerRef::Opponent);
        let Some(stat) = &selection.query.stat else {
            panic!("strength filter expected");
        };
        assert_eq!(stat.op, ComparisonOp::LessOrEqual);
    }

    #[test]
    fn a_ready_wording_suggests_a_chosen_character_ready() {
        let card = definition(vec![], vec![effect_placeholder("Ready chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let expected = EffectExpr::Ready {
            target: ObjectRef::Select(inline_selection(KindFilter::Character)),
        };
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_draw_wording_suggests_a_player_draw() {
        for (text, count, optional) in [
            ("Draw a card.", 1, false),
            ("Draw 2 cards.", 2, false),
            ("you may draw a card", 1, true),
        ] {
            let card = definition(vec![], vec![effect_placeholder(text)]);
            let drafts = suggestions(&card);
            // A wholly optional wording wraps in Optional, the committed
            // corpus's shape; a plain imperative does not.
            let inner = match &drafts[0].clause {
                Some(SuggestedClause::Effect(EffectExpr::Optional { effect, .. })) if optional => {
                    Some(effect.as_ref())
                }
                Some(SuggestedClause::Effect(effect)) if !optional => Some(effect),
                _ => None,
            };
            let Some(EffectExpr::Draw { player, count: value, .. }) = inner else {
                panic!("draw expected for {text:?}");
            };
            assert_eq!(*player, PlayerRef::You);
            assert_eq!(**value, ValueExpr::Fixed(count), "for {text:?}");
        }
    }

    #[test]
    fn a_third_person_draw_wording_suggests_nothing() {
        let card = definition(
            vec![],
            vec![
                effect_placeholder("Its player draws a card."),
                effect_placeholder("That player draws 2 cards."),
                effect_placeholder("At the start of your turn, each player may draw a card."),
            ],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 3);
        assert!(drafts.iter().all(|draft| draft.clause.is_none()));
    }

    #[test]
    fn a_purpose_clause_draw_wording_suggests_nothing() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Whenever you play a character with 4 ¤ or more, you may pay 1 ⬡ to draw a card.",
            )],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].clause, None);
    }

    #[test]
    fn a_return_wording_mirrors_the_corpus_move() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Return chosen character of yours to your hand.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::MoveCards { selection, .. })) =
            &drafts[0].clause
        else {
            panic!("move expected");
        };
        // "chosen character of yours" narrows the corpus's AnyCharacter
        // shape to the controller's own characters.
        assert_eq!(selection.query.owner, PlayerRef::You);
        assert_eq!(selection.query.card_type, KindFilter::Character);
        assert_eq!(selection.quantity, Quantity::Exactly(1));
    }

    #[test]
    fn a_cost_qualifier_return_wording_parses_the_cost_filter() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "you may return chosen character or item with cost 3 or less to their player's hand.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Optional { effect, .. })) = &drafts[0].clause
        else {
            panic!("optional move expected");
        };
        let EffectExpr::MoveCards { selection, .. } = effect.as_ref() else {
            panic!("move expected");
        };
        assert_eq!(selection.query.card_type, KindFilter::Any);
        let Some(cost) = &selection.query.cost else {
            panic!("cost filter expected");
        };
        assert_eq!(cost.op, ComparisonOp::LessOrEqual);
        assert_eq!(cost.value, 3);
    }

    #[test]
    fn a_discard_return_wording_targets_the_discard() {
        // The pattern test uses the committed wording shape; the
        // trigger-led form declines (the quest prefix is trigger text).
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "you may return a character card from your discard to your hand.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Optional { effect, .. })) = &drafts[0].clause
        else {
            panic!("optional move expected");
        };
        let EffectExpr::MoveCards { selection, .. } = effect.as_ref() else {
            panic!("move expected");
        };
        assert_eq!(selection.query.zone, Zone::Discard);
        assert_eq!(selection.query.owner, PlayerRef::You);
        assert_eq!(selection.query.card_type, KindFilter::Character);
    }

    #[test]
    fn a_named_discard_return_wording_refuses_the_contradictory_shapes() {
        // Regression: the committed corpus spells a named discard return two
        // contradictory ways — captain-hook's flat MoveCards over a
        // CardOwner destination, nick-wilde's bound Select plus an
        // EffectController move — and the flat shape no parseable committed
        // card carries. The template refuses in both modes instead of
        // guessing one.
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "you may return an item card named Pawpsicle from your discard to your hand.",
            )],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].clause, None);
    }

    #[test]
    fn a_keyworded_discard_return_wording_carries_the_keyword_filter() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Return a character card with Support from your discard to your hand.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::MoveCards { selection, .. })) =
            &drafts[0].clause
        else {
            panic!("move expected");
        };
        assert_eq!(selection.query.keyword, Some(KeywordKind::Support));
    }

    #[test]
    fn an_unnamed_discard_return_composes_in_exact_mode() {
        // The exact template emits the shape the whole unnamed committed
        // corpus carries (Part of Your World): a flat CardOwner move over
        // the discard pile, one card.
        let effect = crate::draft_templates::exact_effect(
            "Return a character card from your discard to your hand.",
        )
        .expect("match");
        let EffectExpr::MoveCards { selection, destination_owner, .. } = effect else {
            panic!("move expected");
        };
        assert_eq!(selection.query.zone, Zone::Discard);
        assert_eq!(selection.query.owner, PlayerRef::You);
        assert_eq!(selection.query.card_type, KindFilter::Character);
        assert_eq!(selection.quantity, Quantity::Exactly(1));
        assert_eq!(destination_owner, DestinationOwner::CardOwner);
    }

    #[test]
    fn a_discard_return_then_remove_damage_composes_both_clauses() {
        // Brunos Return's wording: the unnamed discard return plus the
        // remove-damage clause, each matching its committed pattern, kept
        // as one sequence.
        let effect = crate::draft_templates::exact_effect(
            "Return a character card from your discard to your hand. Then remove up to 2 damage from chosen character.",
        )
        .expect("match");
        let EffectExpr::Sequence(steps) = effect else {
            panic!("sequence expected");
        };
        assert_eq!(steps.len(), 3);
        assert!(matches!(steps[0], EffectExpr::MoveCards { .. }));
        assert!(matches!(steps[1], EffectExpr::Select { .. }));
        assert!(matches!(steps[2], EffectExpr::RemoveDamage { .. }));
    }

    #[test]
    fn a_this_card_return_wording_references_the_source() {
        // The exact triggered template drafts the whole ability, and under a
        // banishment trigger "this card" references the triggering card.
        let card = definition(
            vec![ability_placeholder(
                "RETURN",
                UnencodedAbilityKind::Triggered,
                "When this character is banished in a challenge, return this card to your hand.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Triggered(ability))) = &drafts[0].clause
        else {
            panic!("triggered return expected");
        };
        let EffectExpr::MoveReferencedCards { reference, destination, .. } = &ability.effect else {
            panic!("referenced move expected");
        };
        assert_eq!(*reference, ReferenceExpr::TriggeringCard);
        assert_eq!(*destination, Zone::Hand);
    }

    #[test]
    fn a_purpose_clause_return_wording_suggests_nothing() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "return chosen character of yours to your hand to return another chosen character to their player's hand",
            )],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].clause, None);
    }

    #[test]
    fn the_dynamic_cost_qualifier_round_trips_through_the_return_clause() {
        use lorcana_core::expression::{Characteristic, ComparisonOp, DynamicCostFilter};
        // Magica – Thieving Sorceress's clause: the bound is the source's
        // current {S}, read at selection time (CR 4.6.2).
        let clause =
            "return chosen item with cost equal to or less than this character's {S} to its player's hand";
        let Some(effect) = return_pattern(clause) else {
            panic!("the dynamic-cost return clause parses");
        };
        let EffectExpr::MoveCards { selection, destination, destination_owner, .. } = &effect
        else {
            panic!("move expected");
        };
        assert_eq!(
            **selection,
            CardSelection {
                query: CardQuery {
                    zone: Zone::Play,
                    owner: PlayerRef::Any,
                    card_type: KindFilter::Item,
                    dynamic_cost: Some(DynamicCostFilter {
                        op: ComparisonOp::LessOrEqual,
                        of: ReferenceExpr::Source,
                        characteristic: Characteristic::Strength,
                    }),
                    ..CardQuery::new(Zone::Play, PlayerRef::Any, KindFilter::Item)
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }
        );
        assert_eq!(*destination, Zone::Hand);
        assert_eq!(*destination_owner, DestinationOwner::CardOwner);

        // The renderer states the comparison with its referenced operand,
        // and the canonical rendering re-parses to the same effect.
        let rendered = crate::grammar_render::render_effect_expr(&effect).expect("renders");
        assert_eq!(
            rendered,
            "Return chosen item with cost equal to or less than this character's {S} to their player's hand"
        );
        let reparsed = return_pattern(&rendered).expect("the rendering re-parses");
        assert_eq!(
            crate::grammar_render::render_effect_expr(&reparsed).expect("re-renders"),
            rendered,
            "the render/parse pair is stable"
        );
    }

    #[test]
    fn a_then_wording_suggests_draw_then_discard() {
        // ", then" sequences clauses in printed order, the corpus's Ransack
        // shape.
        let card = definition(
            vec![],
            vec![effect_placeholder("Draw 2 cards, then choose and discard 2 cards.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        assert!(
            matches!(&clauses[0], EffectExpr::Draw { count, .. } if **count == ValueExpr::Fixed(2))
        );
        let EffectExpr::Discard { selection, .. } = &clauses[1] else {
            panic!("discard second expected");
        };
        assert_eq!(selection.quantity, Quantity::Exactly(2));
        assert_eq!(selection.query.zone, Zone::Hand);
        assert_eq!(selection.query.owner, PlayerRef::You);
    }

    #[test]
    fn a_per_player_discard_wording_mirrors_the_corpus() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Each opponent chooses and discards a card. Draw a\ncard.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        let EffectExpr::ForEachPlayer { players, effect, .. } = &clauses[0] else {
            panic!("per-player discard first expected");
        };
        assert_eq!(players, &PerPlayerScope::AllOpponents);
        let EffectExpr::Discard { selection, .. } = effect.as_ref() else {
            panic!("discard expected");
        };
        assert_eq!(selection.query.owner, PlayerRef::Iterated);
        assert_eq!(selection.chooser, Chooser::Specific(PlayerRef::Iterated));
        assert!(matches!(&clauses[1], EffectExpr::Draw { .. }));
    }

    #[test]
    fn an_each_opponent_lose_lore_wording_iterates_opponents() {
        let card = definition(vec![], vec![effect_placeholder("Each opponent loses 2 lore.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::ForEachPlayer { players, effect, .. })) =
            &drafts[0].clause
        else {
            panic!("per-player lose lore expected");
        };
        assert_eq!(players, &PerPlayerScope::AllOpponents);
        let EffectExpr::LoseLore { player, amount, .. } = effect.as_ref() else {
            panic!("lose lore expected");
        };
        assert_eq!(player, &PlayerRef::Iterated);
        assert_eq!(amount.as_ref(), &ValueExpr::Fixed(2));
    }

    #[test]
    fn a_conditional_lose_lore_wording_suggests_nothing() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "When you play this character, each opponent with more lore than you loses 1 lore.",
            )],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].clause, None);
    }

    #[test]
    fn a_reveal_top_card_wording_suggests_a_reveal() {
        // The exact triggered template drafts the whole ability.
        let card = definition(
            vec![ability_placeholder(
                "REVEAL",
                UnencodedAbilityKind::Triggered,
                "When this character is banished, you may reveal the top card of your deck.",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Triggered(ability))) = &drafts[0].clause
        else {
            panic!("triggered reveal expected");
        };
        let EffectExpr::Optional { effect, .. } = &ability.effect else {
            panic!("optional reveal expected");
        };
        let EffectExpr::Reveal { from, .. } = effect.as_ref() else {
            panic!("reveal expected");
        };
        let RevealSource::TopOfDeck { count, owner } = from else {
            panic!("top-of-deck reveal expected");
        };
        assert_eq!(*count, 1);
        assert_eq!(*owner, PlayerRef::You);
    }

    #[test]
    fn a_look_at_wording_suggests_a_bound_look() {
        // The pattern test uses the bare look-at wording; the committed
        // Develop-Your-Brain shape (a follow-up "You may put one into your
        // hand") needs bound selections and declines.
        let card =
            definition(vec![], vec![effect_placeholder("Look at the top 3 cards of your deck.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::LookAt { from, quantity, bind, .. })) =
            &drafts[0].clause
        else {
            panic!("look expected");
        };
        let RevealSource::TopOfDeck { count, owner } = from else {
            panic!("top-of-deck look expected");
        };
        assert_eq!(*count, 3);
        assert_eq!(*owner, PlayerRef::You);
        assert_eq!(*quantity, Quantity::AllMatching);
        assert_eq!(bind.as_str(), "looked");
    }

    #[test]
    fn a_for_each_lore_wording_suggests_a_counted_gain() {
        let card = definition(
            vec![],
            vec![effect_placeholder(
                "Gain 1 lore for each damaged character opponents\nhave in play.",
            )],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::GainLore { amount, .. })) = &drafts[0].clause
        else {
            panic!("lore gain expected");
        };
        let ValueExpr::Count(source) = amount.as_ref() else {
            panic!("count amount expected");
        };
        let CountSource::Query(query) = source.as_ref() else {
            panic!("query count expected");
        };
        assert_eq!(query.owner, PlayerRef::Opponent);
        assert_eq!(query.state, Some(StateFilter::Damaged));
    }

    #[test]
    fn two_object_clauses_get_distinct_bindings() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Banish chosen character. Exert chosen character.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        // Multi-clause compositions keep explicit bindings, and each
        // selection gets its own name so the second cannot overwrite the
        // first before its effect runs.
        let Some(EffectExpr::Select { bind: first, .. }) = clauses.first() else {
            panic!("first select expected");
        };
        let Some(EffectExpr::Select { bind: second, .. }) = clauses.get(2) else {
            panic!("second select expected");
        };
        assert_eq!(first.as_str(), "chosen");
        assert_eq!(second.as_str(), "chosen_2");
    }

    #[test]
    fn a_for_each_stat_wording_suggests_nothing() {
        // A per-object amount must not become a fixed one; these drafted a
        // wrong fixed value before the guard existed.
        let card = definition(
            vec![],
            vec![
                effect_placeholder(
                    "Chosen character gets +1 ¤ this turn for each 1 damage on them.",
                ),
                effect_placeholder("This character gets +1 ◊ for each 1 damage on him."),
                effect_placeholder(
                    "This character gets -1 ◊ for each card in your opponents' hands.",
                ),
            ],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 3);
        assert!(drafts.iter().all(|draft| draft.clause.is_none()));
    }

    #[test]
    fn a_narrowed_wording_still_suggests_nothing() {
        // Qualifiers the query language cannot express refuse instead of
        // widening the printed selection.
        let card = definition(
            vec![],
            vec![
                effect_placeholder("banish chosen character who was challenged this turn"),
                effect_placeholder(
                    "banish chosen item of yours to deal 5 damage to chosen character",
                ),
                effect_placeholder("remove all damage from chosen character"),
                effect_placeholder(
                    "Deal 2 damage to chosen character of yours to deal 2 damage\nto another chosen character.",
                ),
                effect_placeholder(
                    "Return chosen character of yours to your hand to play a character with the same cost or less for free.",
                ),
                effect_placeholder("Banish chosen Villain of yours to banish chosen character."),
            ],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 6);
        assert!(drafts.iter().all(|draft| draft.clause.is_none()));
    }

    #[test]
    fn a_damage_wording_followed_by_a_draw_wording_suggests_both_clauses() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Deal 2 damage to chosen character. Draw a card.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        assert!(matches!(clauses.get(1), Some(EffectExpr::DealDamage { .. })));
        assert!(matches!(clauses.get(2), Some(EffectExpr::Draw { .. })));
    }

    #[test]
    fn a_snapshot_strength_symbol_stat_wording_suggests_braced_text() {
        // LorcanaJSON placeholder texts keep the source glyphs (¤ is
        // strength): the matcher stays tolerant, while the suggested
        // clause carries the engine's braced notation.
        let card = definition(
            vec![ability_placeholder(
                "WEAKENED",
                UnencodedAbilityKind::Static,
                "chosen character gets -2 ¤ this turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Ability(AbilityExpr::Static(ability))) = &drafts[0].clause else {
            panic!("static ability expected");
        };
        assert_eq!(ability.text.as_deref(), Some("chosen character gets -2 {S} this turn"));
        assert_eq!(
            ability.modifier,
            StaticModifier::Characteristic {
                target: StaticTarget::Source,
                characteristic: ModifierCharacteristic::Strength,
                operation: ModifierOperation::Subtract,
                amount: Box::new(ValueExpr::Fixed(2)),
            }
        );
    }

    #[test]
    fn a_snapshot_lore_symbol_stat_wording_suggests_the_modifier() {
        let card = definition(
            vec![],
            vec![effect_placeholder("chosen character gets +1 \u{25ca} this turn")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::ApplyModifier {
            characteristic,
            operation,
            ..
        })) = &drafts[0].clause
        else {
            panic!("apply modifier expected");
        };
        assert_eq!(
            (*characteristic, *operation),
            (ModifierCharacteristic::Lore, ModifierOperation::Add)
        );
    }

    #[test]
    fn braced_symbols_maps_every_set_two_glyph() {
        // Every stat glyph the pinned set-2 snapshot contains maps to its
        // braced convention; punctuation (em dashes, curly quotes) and
        // letters (Te Kā's ā) pass through untouched.
        let normalized = braced_symbols("gets +1 ¤ for 2 ⬡, then ⟳ to gain 1 ◊ — “q” ā");
        assert_eq!(normalized, "gets +1 {S} for 2 {I}, then {E} to gain 1 {L} — “q” ā");
    }

    #[test]
    fn the_willpower_glyph_maps_to_the_braced_convention() {
        // The set 3/4 research sources print the willpower glyph ⛉ where
        // the committed encodings carry {w} (the 2026-12-29 crosscheck
        // audit's pride-rock finding).
        assert_eq!(
            braced_symbols("Characters get +2 ⛉ while here."),
            "Characters get +2 {W} while here."
        );
    }

    #[test]
    fn a_parenthetical_reminder_with_internal_periods_stays_one_clause() {
        // The fang regression: a period inside a parenthetical reminder
        // does not end the clause, so the whole reminder stays one
        // fully-wrapped clause the generated-reminder rule ignores — the
        // old split left an unwrapped fragment that composed as nothing.
        let text = "Characters gain Ward while here. (Opponents can't choose them except to challenge. Only characters with Evasive can challenge them.)";
        let parts = clauses(text);
        assert_eq!(parts.len(), 2);
        assert!(is_reminder_clause(&parts[1]), "{:?}", parts[1]);
    }

    #[test]
    fn a_then_separator_inside_a_reminder_does_not_split_either() {
        // The paren-aware ", then" split keeps a separator printed inside a
        // reminder from dividing it: the reminder stays one clause.
        let parts = clauses("Draw a card. (You may discard a card, then draw a card.)");
        assert_eq!(parts.len(), 2);
        assert!(is_reminder_clause(&parts[1]), "{:?}", parts[1]);
    }

    #[test]
    fn the_printed_text_echo_renders_braced() {
        let card = definition(
            vec![ability_placeholder(
                "ECHOED",
                UnencodedAbilityKind::Static,
                "chosen character gets -2 ¤ this turn",
            )],
            vec![],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts[0].text, "chosen character gets -2 {S} this turn");
    }

    #[test]
    fn a_wording_matching_no_pattern_reports_no_suggestion() {
        let card = definition(
            vec![ability_placeholder(
                "BANISHER",
                UnencodedAbilityKind::Triggered,
                "banish every opposing character",
            )],
            vec![effect_placeholder("banish a chosen character")],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 2);
        assert!(drafts.iter().all(|draft| draft.clause.is_none()));
    }

    #[test]
    fn an_unknown_id_errors_naming_the_id() {
        let error = draft(&real_cards_dir(), "no-such-card").expect_err("unknown id");
        assert!(error.contains("no-such-card"), "error names the id: {error}");
    }

    #[test]
    fn drafting_never_writes_under_the_cards_directory() {
        let cards_dir = real_cards_dir();
        let before = file_hashes(&cards_dir);
        let output = draft(&cards_dir, "anna-heir-to-arendelle").expect("catalog card");
        let after = file_hashes(&cards_dir);
        assert_eq!(before, after, "no file under cards/ changes");
        // Set 1 is fully encoded, so the card reports the absence of
        // placeholders instead of suggestions.
        assert!(output.contains("no unencoded placeholders"), "output: {output}");
    }

    #[test]
    fn set_two_placeholder_texts_draft_at_or_above_the_pinned_floor() {
        // Coverage ratchet over the real pinned snapshot: every unencoded
        // placeholder text runs through the drafting core, and the matched
        // share may only grow. The unmatched lines print for the next
        // expansion pass.
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let snapshot = crate::snapshot::load_snapshot(&workspace.join("research").join("sets"), 2)
            .expect("pinned set-2 snapshot");
        let imported = crate::import_set::map_snapshot(&snapshot).expect("snapshot maps");
        let mut total = 0usize;
        let mut matched = 0usize;
        for card in &imported {
            for ability in &card.definition.abilities {
                if let AbilityExpr::Unencoded { kind, text, .. } = ability {
                    total += 1;
                    if ability_clause("X", *kind, text.as_str()).is_some() {
                        matched += 1;
                    } else {
                        println!("unmatched ability text: {text}");
                    }
                }
            }
            for effect in &card.definition.effects {
                if let EffectExpr::Unencoded { text } = effect {
                    total += 1;
                    if effect_clause(text.as_str()).is_some() {
                        matched += 1;
                    } else {
                        println!("unmatched effect text: {text}");
                    }
                }
            }
        }
        // The floor dropped from 101 to 87 when trigger-led placeholder
        // texts stopped drafting as bare effects (the 99-puppies lossy
        // shape): the exact triggered templates now cover the fully
        // matchable ones and the rest refuse honestly. It ratcheted to 89
        // with the on-play/quest families, and dropped to 88 with the
        // location templates: `chosen_keyword_pattern` then refused a
        // non-duration tail after the keyword, so the charge shape
        // ("Chosen character gains Challenger +2 and Resist +2 this
        // turn") no longer drafted as a lossy single-keyword grant that
        // silently halved the wording. The double valued-keyword pattern
        // restores it to 89: the charge wording composes as the
        // committed two-grant sequence over one shared selection.
        assert!(
            matched >= 89,
            "set-2 draft coverage regressed: {matched}/{total} placeholder texts matched"
        );
        println!("set-2 draft coverage: {matched}/{total} placeholder texts matched");
    }

    /// Hashes every file under `dir` recursively; additions, removals, and
    /// content changes all change the returned set.
    fn file_hashes(dir: &Path) -> BTreeSet<(PathBuf, u64)> {
        let mut hashes = BTreeSet::new();
        collect_hashes(dir, &mut hashes);
        hashes
    }

    fn collect_hashes(dir: &Path, hashes: &mut BTreeSet<(PathBuf, u64)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_hashes(&path, hashes);
            } else if let Ok(contents) = std::fs::read(&path) {
                let mut digest = DefaultHasher::new();
                contents.hash(&mut digest);
                hashes.insert((path, digest.finish()));
            }
        }
    }
}
