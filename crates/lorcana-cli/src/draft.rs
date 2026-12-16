//! Output-only ability drafting for one card.
//!
//! Suggested clauses are built from typed AST constructors for a small,
//! tested set of wording patterns and printed as command output; no command
//! writes drafts into card files.

use std::path::Path;

use lorcana_cards::format::to_canonical_ron;
use lorcana_core::expression::{
    AbilityExpr, AmountSpec, BindingId, CardQuery, CardSelection, Chooser, Distinctness, Duration,
    EffectExpr, Keyword, KindFilter, ModifierCharacteristic, ModifierOperation, ObjectRef,
    ObjectTarget, PlayerRef, Quantity, SelectionVisibility, StaticAbility, StaticModifier,
    StaticTarget, ValueExpr, ValueTiming, Zone,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};

/// The binding every action-effect suggestion establishes for its chosen
/// character, so the modifier clause references a selection instead of
/// guessing a target from the printed text.
const CHOSEN: &str = "chosen";

/// One placeholder's drafting verdict: where the clause lives, the printed
/// text, and the typed suggestion when a pattern matched.
struct Suggestion {
    /// The ability's printed name, or "action effect" for a definition-level
    /// effect placeholder.
    source: String,
    /// The placeholder's printed rules text.
    text: String,
    /// The suggested typed clause, when a pattern matched.
    clause: Option<SuggestedClause>,
}

/// A suggested clause for one placeholder.
#[derive(Debug, Eq, PartialEq)]
enum SuggestedClause {
    /// A whole ability replacing an `AbilityExpr::Unencoded` placeholder.
    Ability(AbilityExpr),
    /// An effect clause replacing an `EffectExpr::Unencoded` placeholder.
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
                text: text.clone(),
                clause: ability_clause(name, text),
            });
        }
    }
    for effect in &definition.effects {
        if let EffectExpr::Unencoded { text } = effect {
            drafts.push(Suggestion {
                source: "action effect".to_owned(),
                text: text.clone(),
                clause: effect_clause(text),
            });
        }
    }
    drafts
}

/// The suggested ability for an `AbilityExpr::Unencoded` placeholder: a
/// static ability carrying the parsed modifier. A triggered or activated
/// placeholder gets the same static starting point because its trigger or
/// cost cannot be inferred from the printed text; the report names the
/// declared kind so the mismatch stays visible.
fn ability_clause(name: &str, text: &str) -> Option<SuggestedClause> {
    let modifier = static_modifier(text)?;
    Some(SuggestedClause::Ability(AbilityExpr::Static(Box::new(StaticAbility {
        id: None,
        name: Some(name.to_owned()),
        // The suggestion must be paste-ready in the engine's notation; the
        // placeholder itself keeps the source's printed glyphs.
        text: Some(braced_symbols(text)),
        condition: None,
        duration: duration_for(text),
        modifier,
    }))))
}

/// The engine's braced stat, ink, and exert notation for the research
/// sources' printed glyphs, pinned against the set 1 encodings (Stolen
/// Scimitar, Eye of the Fates). Applied only to rendered suggestions; the
/// report echoes the placeholder's printed text verbatim.
fn braced_symbols(text: &str) -> String {
    text.replace('¤', "{S}").replace('◊', "{L}").replace('⬡', "{I}").replace('⟳', "{E}")
}

/// The suggested effect for an `EffectExpr::Unencoded` placeholder. Effects
/// on game objects bind a chosen character (or item) first and reference
/// that binding, because inline selections inside damage effects do not
/// resolve yet; player-level effects need no selection.
fn effect_clause(text: &str) -> Option<SuggestedClause> {
    if let Some(amount) = gain_lore_pattern(text) {
        return Some(SuggestedClause::Effect(EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(amount)),
            bind: None,
        }));
    }
    let bind = BindingId::new(CHOSEN).ok()?;
    let banish_kind = banish_pattern(text);
    let effect = if let Some((amount, characteristic, operation)) = stat_pattern(text) {
        EffectExpr::ApplyModifier {
            target: ObjectRef::Binding(bind.clone()),
            characteristic,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(amount))),
            operation,
            duration: duration_for(text),
        }
    } else if let Some(keyword) = keyword_pattern(text) {
        EffectExpr::GrantKeyword {
            target: ObjectRef::Binding(bind.clone()),
            keyword,
            duration: duration_for(text),
        }
    } else if let Some(amount) = deal_damage_pattern(text) {
        EffectExpr::DealDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind.clone()))),
            amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(amount))),
            source: None,
            bind: None,
        }
    } else if let Some(amount) = remove_damage_pattern(text) {
        EffectExpr::RemoveDamage {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind.clone()))),
            amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(amount))),
            bind: None,
        }
    } else if banish_kind.is_some() {
        EffectExpr::Banish {
            target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(bind.clone()))),
            bind: None,
        }
    } else {
        return None;
    };
    let kind = banish_kind.unwrap_or(KindFilter::Character);
    Some(SuggestedClause::Effect(EffectExpr::Sequence(vec![
        EffectExpr::Select { selection: Box::new(chosen_selection(kind)), bind },
        effect,
    ])))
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

/// The text after the first printed occurrence of one of `words` (each
/// including its trailing space), at the start of the text or after a
/// space, so mid-word matches such as "targets" or "forgets" never fire.
/// Listing both inflections covers plural subjects ("gains"/"gain").
fn after_any_word<'a>(lower: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        let spaced = format!(" {word}");
        if let Some(rest) = lower.strip_prefix(word) {
            return Some(rest);
        }
        let position = lower.find(&spaced)?;
        Some(&lower[position + spaced.len()..])
    })
}

/// The stat pattern: `gets +N {S|W|L}` or `gets -N {S|W|L}`, matched
/// case-insensitively; `get` accepts plural subjects. The snapshot's
/// printed symbols (¤ is strength, ◊ is lore) match too, so imported
/// placeholders draft before hand-normalization.
fn stat_pattern(text: &str) -> Option<(i32, ModifierCharacteristic, ModifierOperation)> {
    let lower = text.to_lowercase();
    let after_gets = after_any_word(&lower, &["gets ", "get "])?;
    let signed = after_gets.trim_start();
    let digits = signed.strip_prefix(['+', '-'])?;
    let operation =
        if signed.starts_with('-') { ModifierOperation::Subtract } else { ModifierOperation::Add };
    let digits_end = digits.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = digits[..digits_end].parse::<i32>().ok()?;
    let symbol = digits[digits_end..].trim_start();
    let characteristic = if symbol.starts_with("{s}") || symbol.starts_with('¤') {
        ModifierCharacteristic::Strength
    } else if symbol.starts_with("{w}") {
        ModifierCharacteristic::Willpower
    } else if symbol.starts_with("{l}") || symbol.starts_with('◊') {
        ModifierCharacteristic::Lore
    } else {
        return None;
    };
    Some((amount, characteristic, operation))
}

/// The keyword pattern: `gains <keyword>` for the simple keywords,
/// matched case-insensitively; `gain` accepts plural subjects. Challenger
/// carries its printed `+N` bonus.
fn keyword_pattern(text: &str) -> Option<Keyword> {
    let lower = text.to_lowercase();
    let after_gains = after_any_word(&lower, &["gains ", "gain "])?;
    let word_end =
        after_gains.find(|ch: char| !ch.is_ascii_alphabetic()).unwrap_or(after_gains.len());
    match &after_gains[..word_end] {
        "rush" => Some(Keyword::Rush),
        "evasive" => Some(Keyword::Evasive),
        "ward" => Some(Keyword::Ward),
        "bodyguard" => Some(Keyword::Bodyguard),
        "reckless" => Some(Keyword::Reckless),
        "support" => Some(Keyword::Support),
        "challenger" => challenger_bonus(&after_gains[word_end..]),
        _ => None,
    }
}

/// Challenger's printed `+N` bonus; a Challenger grant only suggests with
/// one, so an unparsed bonus never becomes a zero-bonus suggestion.
fn challenger_bonus(rest: &str) -> Option<Keyword> {
    let digits = rest.trim_start().strip_prefix('+')?;
    let digits_end = digits.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = digits[..digits_end].parse::<i32>().ok()?;
    if amount > 0 {
        Some(Keyword::Challenger(amount))
    } else {
        None
    }
}

/// The damage-dealing pattern: `deal <n> damage to chosen character`,
/// matched case-insensitively and only for a positive amount. The wording
/// must end the sentence: qualifiers such as "of yours" or a state filter
/// would be silently dropped, while a following sentence is a separate
/// clause the human encodes themselves.
fn deal_damage_pattern(text: &str) -> Option<i32> {
    let lower = text.to_lowercase();
    // A purpose clause ("to deal 5 damage to ...") prices another effect;
    // drafting it unconditionally would encode a cost as an effect.
    if lower.contains(" to deal ") {
        return None;
    }
    let after_deal = after_any_word(&lower, &["deal "])?;
    let digits_end = after_deal.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after_deal[..digits_end].parse::<i32>().ok()?;
    let tail = after_deal[digits_end..].trim_start();
    let rest = tail.strip_prefix("damage to chosen character")?;
    if amount > 0 && (rest.is_empty() || rest.starts_with('.')) {
        Some(amount)
    } else {
        None
    }
}

/// The damage-removal pattern: `remove up to <n> damage from chosen
/// character`, matched case-insensitively and only for a positive amount,
/// with the same sentence-boundary rule. "Remove all damage" does not
/// match: no typed value expression counts a character's current damage.
fn remove_damage_pattern(text: &str) -> Option<i32> {
    let lower = text.to_lowercase();
    let after_remove = after_any_word(&lower, &["remove "])?;
    let after_up_to = after_remove.strip_prefix("up to ")?;
    let digits_end = after_up_to.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after_up_to[..digits_end].parse::<i32>().ok()?;
    let tail = after_up_to[digits_end..].trim_start();
    let rest = tail.strip_prefix("damage from chosen character")?;
    if amount > 0 && (rest.is_empty() || rest.starts_with('.')) {
        Some(amount)
    } else {
        None
    }
}

/// The banishing pattern: `banish chosen character` or `banish chosen
/// item`, matched case-insensitively and only as a complete sentence.
/// Narrowings ("chosen damaged character", "chosen Dragon character",
/// "chosen character who was challenged this turn") do not match, so a
/// suggestion never widens the printed selection.
fn banish_pattern(text: &str) -> Option<KindFilter> {
    let lower = text.to_lowercase();
    let after_banish = after_any_word(&lower, &["banish "])?;
    let after_chosen = after_banish.strip_prefix("chosen ")?;
    let word_end =
        after_chosen.find(|ch: char| !ch.is_ascii_alphabetic()).unwrap_or(after_chosen.len());
    let after_kind = &after_chosen[word_end..];
    if !after_kind.is_empty() && !after_kind.starts_with('.') {
        return None;
    }
    match &after_chosen[..word_end] {
        "character" => Some(KindFilter::Character),
        "item" => Some(KindFilter::Item),
        _ => None,
    }
}

/// The lore-gain pattern: `gain <n> lore`, matched case-insensitively and
/// only for a positive amount that ends the sentence; the printed gain is
/// always the controller's. "Gain 1 lore for each ..." does not match: a
/// per-object amount must not become a fixed one.
fn gain_lore_pattern(text: &str) -> Option<i32> {
    let lower = text.to_lowercase();
    // A purpose clause ("...to gain 2 lore") prices another effect; drafting
    // it unconditionally would encode a cost as an effect.
    if lower.contains(" to gain ") {
        return None;
    }
    let after_gain = after_any_word(&lower, &["gain "])?;
    let digits_end = after_gain.find(|ch: char| !ch.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let amount = after_gain[..digits_end].parse::<i32>().ok()?;
    let tail = after_gain[digits_end..].trim_start();
    let rest = tail.strip_prefix("lore")?;
    if amount > 0 && (rest.is_empty() || rest.starts_with('.')) {
        Some(amount)
    } else {
        None
    }
}

/// The duration a suggestion gets: turn-scoped when the wording says
/// "this turn", until the start of the controller's next turn for that
/// printed duration, and continuous while the source stays in play
/// otherwise.
fn duration_for(text: &str) -> Duration {
    let lower = text.to_lowercase();
    if lower.contains("this turn") {
        Duration::ThisTurn
    } else if lower.contains("until the start of your next turn") {
        Duration::UntilStartOfNextTurn(PlayerRef::You)
    } else {
        Duration::IndefiniteWhileSourceInPlay
    }
}

/// The one-chosen-in-play selection that object-effect suggestions target,
/// the same shape the engine's other chosen-object effects use.
fn chosen_selection(kind: KindFilter) -> CardSelection {
    CardSelection {
        query: CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: kind,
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
            keyword: None,
        },
        quantity: Quantity::Exactly(1),
        chooser: Chooser::default(),
        visibility: SelectionVisibility::default(),
        distinct_by: Distinctness::default(),
    }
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
        AmountSpec, BindingId, KindFilter, ObjectRef, ObjectTarget, PlayerRef, ValueTiming,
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
                target: StaticTarget::Source,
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
                target: StaticTarget::Source,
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
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::ApplyModifier {
                target: ObjectRef::Binding(chosen),
                characteristic: ModifierCharacteristic::Lore,
                amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(3))),
                operation: ModifierOperation::Add,
                duration: Duration::ThisTurn,
            },
        ]);
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_keyword_action_wording_suggests_a_chosen_character_keyword_grant() {
        let card =
            definition(vec![], vec![effect_placeholder("chosen character gains Ward this turn")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::GrantKeyword {
                target: ObjectRef::Binding(chosen),
                keyword: Keyword::Ward,
                duration: Duration::ThisTurn,
            },
        ]);
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_deal_damage_wording_suggests_a_chosen_character_damage_deal() {
        let card =
            definition(vec![], vec![effect_placeholder("Deal 1 damage to chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(chosen))),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(1))),
                source: None,
                bind: None,
            },
        ]);
        assert_eq!(effect, &expected);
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
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(chosen))),
                amount: AmountSpec::UpTo(Box::new(ValueExpr::Fixed(2))),
                bind: None,
            },
        ]);
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_banish_wording_suggests_a_chosen_character_banish() {
        let card = definition(vec![], vec![effect_placeholder("Banish chosen character.")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(chosen))),
                bind: None,
            },
        ]);
        assert_eq!(effect, &expected);
    }

    #[test]
    fn an_item_banish_wording_selects_items() {
        let card = definition(vec![], vec![effect_placeholder("you may banish chosen item")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        let Some(EffectExpr::Select { selection, .. }) = clauses.first() else {
            panic!("select first expected");
        };
        assert_eq!(selection.query.card_type, KindFilter::Item);
    }

    #[test]
    fn a_gain_lore_wording_suggests_a_player_lore_gain() {
        let card = definition(vec![], vec![effect_placeholder("Gain 1 lore.")]);
        let drafts = suggestions(&card);
        // A player-level gain targets no game object, so it carries no
        // selection to bind.
        let expected = SuggestedClause::Effect(EffectExpr::GainLore {
            player: PlayerRef::You,
            amount: Box::new(ValueExpr::Fixed(1)),
            bind: None,
        });
        assert_eq!(drafts[0].clause.as_ref(), Some(&expected));
    }

    #[test]
    fn a_damage_wording_followed_by_another_clause_still_suggests_the_deal() {
        let card = definition(
            vec![],
            vec![effect_placeholder("Deal 2 damage to chosen character. Draw a card.")],
        );
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(effect)) = &drafts[0].clause else {
            panic!("effect expected");
        };
        let chosen = BindingId::new(CHOSEN).expect("valid binding");
        let expected = EffectExpr::Sequence(vec![
            EffectExpr::Select {
                selection: Box::new(chosen_selection(KindFilter::Character)),
                bind: chosen.clone(),
            },
            EffectExpr::DealDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(chosen))),
                amount: AmountSpec::Exactly(Box::new(ValueExpr::Fixed(2))),
                source: None,
                bind: None,
            },
        ]);
        assert_eq!(effect, &expected);
    }

    #[test]
    fn a_narrowed_wording_still_suggests_nothing() {
        let card = definition(
            vec![],
            vec![
                effect_placeholder("deal 1 damage to chosen damaged opposing character"),
                effect_placeholder("banish chosen Dragon character"),
                effect_placeholder("banish chosen character who was challenged this turn"),
                effect_placeholder(
                    "banish chosen item of yours to deal 5 damage to chosen character",
                ),
                effect_placeholder("remove all damage from chosen character"),
                effect_placeholder("remove up to 2 damage from chosen character of yours"),
                effect_placeholder(
                    "return another chosen character of yours to your hand to gain 2 lore",
                ),
                effect_placeholder("gain 1 lore for each damaged character opponents have in play"),
            ],
        );
        let drafts = suggestions(&card);
        assert_eq!(drafts.len(), 8);
        assert!(drafts.iter().all(|draft| draft.clause.is_none()));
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
        let card =
            definition(vec![], vec![effect_placeholder("chosen character gets +1 ◊ this turn")]);
        let drafts = suggestions(&card);
        let Some(SuggestedClause::Effect(EffectExpr::Sequence(clauses))) = &drafts[0].clause else {
            panic!("sequence effect expected");
        };
        let Some(EffectExpr::ApplyModifier { characteristic, operation, .. }) = clauses.get(1)
        else {
            panic!("apply modifier expected");
        };
        assert_eq!(
            (*characteristic, *operation),
            (ModifierCharacteristic::Lore, ModifierOperation::Add)
        );
    }

    #[test]
    fn a_wording_matching_no_pattern_reports_no_suggestion() {
        let card = definition(
            vec![ability_placeholder(
                "BANISHER",
                UnencodedAbilityKind::Triggered,
                "banish all opposing characters",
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
