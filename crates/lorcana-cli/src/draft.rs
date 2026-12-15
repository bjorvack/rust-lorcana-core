//! Output-only ability drafting for one card.
//!
//! Suggested clauses are built from typed AST constructors for a small,
//! tested set of wording patterns and printed as command output; no command
//! writes drafts into card files.

use std::path::Path;

use lorcana_cards::format::to_canonical_ron;
use lorcana_core::expression::{
    AbilityExpr, BindingId, CardQuery, CardSelection, Chooser, Distinctness, Duration, EffectExpr,
    Keyword, KindFilter, ModifierCharacteristic, ModifierOperation, ObjectRef, PlayerRef, Quantity,
    SelectionVisibility, StaticAbility, StaticModifier, StaticTarget, ValueExpr, ValueTiming, Zone,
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
        text: Some(text.to_owned()),
        condition: None,
        duration: duration_for(text),
        modifier,
    }))))
}

/// The suggested effect for an `EffectExpr::Unencoded` placeholder: bind a
/// chosen character, then apply the parsed clause to that binding.
fn effect_clause(text: &str) -> Option<SuggestedClause> {
    let bind = BindingId::new(CHOSEN).ok()?;
    let effect = if let Some((amount, characteristic, operation)) = stat_pattern(text) {
        EffectExpr::ApplyModifier {
            target: ObjectRef::Binding(bind.clone()),
            characteristic,
            amount: ValueTiming::Resolved(Box::new(ValueExpr::Fixed(amount))),
            operation,
            duration: duration_for(text),
        }
    } else {
        EffectExpr::GrantKeyword {
            target: ObjectRef::Binding(bind.clone()),
            keyword: keyword_pattern(text)?,
            duration: duration_for(text),
        }
    };
    Some(SuggestedClause::Effect(EffectExpr::Sequence(vec![
        EffectExpr::Select { selection: Box::new(chosen_character_selection()), bind },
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

/// The stat pattern: `gets +N {S|W|L}` or `gets -N {S|W|L}`, matched
/// case-insensitively. The leading space in the search keeps "targets" or
/// "forgets" from matching the word "gets".
fn stat_pattern(text: &str) -> Option<(i32, ModifierCharacteristic, ModifierOperation)> {
    let lower = text.to_lowercase();
    let after_gets = if let Some(rest) = lower.strip_prefix("gets ") {
        rest
    } else {
        &lower[lower.find(" gets ")? + " gets ".len()..]
    };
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
    let characteristic = if symbol.starts_with("{s}") {
        ModifierCharacteristic::Strength
    } else if symbol.starts_with("{w}") {
        ModifierCharacteristic::Willpower
    } else if symbol.starts_with("{l}") {
        ModifierCharacteristic::Lore
    } else {
        return None;
    };
    Some((amount, characteristic, operation))
}

/// The keyword pattern: `gains <keyword>` for the five simple keywords,
/// matched case-insensitively.
fn keyword_pattern(text: &str) -> Option<Keyword> {
    let lower = text.to_lowercase();
    let after_gains = if let Some(rest) = lower.strip_prefix("gains ") {
        rest
    } else {
        &lower[lower.find(" gains ")? + " gains ".len()..]
    };
    let word_end =
        after_gains.find(|ch: char| !ch.is_ascii_alphabetic()).unwrap_or(after_gains.len());
    match &after_gains[..word_end] {
        "rush" => Some(Keyword::Rush),
        "evasive" => Some(Keyword::Evasive),
        "ward" => Some(Keyword::Ward),
        "bodyguard" => Some(Keyword::Bodyguard),
        "reckless" => Some(Keyword::Reckless),
        _ => None,
    }
}

/// The duration a suggestion gets: turn-scoped when the wording says
/// "this turn", continuous while the source stays in play otherwise.
fn duration_for(text: &str) -> Duration {
    if text.to_lowercase().contains("this turn") {
        Duration::ThisTurn
    } else {
        Duration::IndefiniteWhileSourceInPlay
    }
}

/// The one-chosen-character-in-play selection that action-effect suggestions
/// target, the same shape the engine's other chosen-character effects use.
fn chosen_character_selection() -> CardSelection {
    CardSelection {
        query: CardQuery {
            zone: Zone::Play,
            owner: PlayerRef::Any,
            card_type: KindFilter::Character,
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
    use lorcana_core::expression::{BindingId, ObjectRef, ValueTiming};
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
                selection: Box::new(chosen_character_selection()),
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
                selection: Box::new(chosen_character_selection()),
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
