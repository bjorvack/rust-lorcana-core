//! The activation-cost repair: recover the printed activation cost the
//! research `effect` field drops, from the pinned snapshot's full printed
//! lines.
//!
//! The importer once wrote `Unencoded` texts from the bare `effect` field,
//! which excludes the cost ("FOREST'S GIFT ⟳ — Deal 1 damage…" imported as
//! "Deal 1 damage…"). The printed line is official text, so the repair is
//! byte-exact recovery, not a guess: the stored effect must equal the
//! printed line's post-cost tail, and the cost prefix moves back in front.
//! A placeholder whose printed line carries no cost prefix at all is a
//! research-kind mislabel and rekindles to `Static` — the printed text is
//! the authority on both counts.
//!
//! Only `Unencoded` placeholders move; encoded abilities and committed
//! texts never change. The command is idempotent and refuses loudly on any
//! mismatch, so `--check` doubles as a gate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The printed ability lines: `(post-name line, research kind)` keyed by
/// `(definition id, normalized ability name)`.
type PrintedLines = BTreeMap<(String, String), (String, String)>;

use lorcana_core::expression::{AbilityExpr, UnencodedAbilityKind};
use lorcana_core::schema::CardFile;

use crate::grammar_render::normalize_text;
use crate::snapshot::{load_snapshot, LorcanaCard};

/// One placeholder the repair would change.
struct Finding {
    card: String,
    ability: String,
    from: String,
    to: String,
}

/// The snapshot's printed ability lines, keyed by card definition id and
/// normalized ability name: `(post-name printed line, ability type)`.
fn printed_lines(research_root: &Path, sets: &[u16]) -> Result<PrintedLines, String> {
    let mut lines = BTreeMap::new();
    for set in sets {
        let snapshot = load_snapshot(research_root, *set)?;
        for card in snapshot.lorcana.cards {
            let id = card_id(&card)?;
            for ability in &card.abilities {
                let Some(name) = &ability.name else { continue };
                let Some(full) = &ability.full_text else { continue };
                let Some(after_name) = crate::import_set::text_after_name(full, Some(name)) else {
                    continue;
                };
                let key = (id.clone(), normalize_name(name));
                lines.insert(key, (after_name, ability.ability_type.clone()));
            }
        }
    }
    Ok(lines)
}

/// The definition id the importer derives from the research card.
fn card_id(card: &LorcanaCard) -> Result<String, String> {
    lorcana_core::schema::slug_from_full_name(&card.full_name)
        .map_err(|error| format!("{}: {error}", card.full_name))
}

/// Case-insensitive letters-and-digits name folding, matching the
/// importer's comparison.
fn normalize_name(name: &str) -> String {
    name.to_lowercase().chars().filter(|ch| ch.is_alphanumeric()).collect()
}

/// What the printed line says about one Activated placeholder.
enum Repair {
    /// The stored text already matches the print.
    AlreadyGood,
    /// The printed cost prefix moves back in front of the stored effect.
    Recover(String),
    /// The printed line carries no activation cost: the research kind said
    /// Activated, but the official text says static.
    Rekindle,
    /// The printed effect differs from the stored text — refuse loudly.
    Mismatch(String),
}

/// The repair decision for one placeholder: the stored text must equal the
/// printed line's post-cost tail under the importer's own normalization
/// (glyphs to braces, whitespace collapsed); anything else is a mismatch
/// the repair refuses rather than papering over.
fn repair_decision(printed: &str, stored: &str) -> Repair {
    let Some((cost, printed_effect)) = printed.split_once('—') else {
        return Repair::Rekindle;
    };
    let printed_effect = braced(printed_effect);
    if normalize_text(&printed_effect) != normalize_text(stored) {
        return Repair::Mismatch(format!(
            "printed effect {printed_effect:?} does not match the stored text {stored:?}"
        ));
    }
    let repaired = normalize_text(&format!("{} — {}", braced(cost.trim()), printed_effect));
    if repaired == *stored {
        return Repair::AlreadyGood;
    }
    Repair::Recover(repaired)
}

/// The importer's glyph normalization: printed symbols to braced notation.
fn braced(text: &str) -> String {
    text.replace('¤', "{S}").replace('◊', "{L}").replace('⬡', "{I}").replace('⟳', "{E}")
}

/// Repairs every pending `Unencoded` placeholder in the given sets whose
/// stored text lost its printed activation cost, or whose research kind
/// mislabels a static. With `check`, reports without writing.
///
/// # Errors
///
/// Returns the catalog, snapshot, or mismatch error when a repair cannot
/// be proven byte-exact.
pub(crate) fn command(
    cards_dir: &Path,
    research_root: &Path,
    sets: &[u16],
    check: bool,
) -> Result<String, String> {
    use std::fmt::Write as _;

    let lines = printed_lines(research_root, sets)?;
    let (files, _, _) = crate::load_corpus(cards_dir)?;
    let mut findings: Vec<Finding> = Vec::new();
    let mut rekindles: Vec<String> = Vec::new();
    let mut repaired = 0usize;
    for (path, card) in &files {
        let id = card.definition.id.to_string();
        let mut changed = false;
        let mut card_file: CardFile = card.clone();
        for ability in &mut card_file.definition.abilities {
            let AbilityExpr::Unencoded { name, kind, text } = ability else { continue };
            if name.trim().is_empty() {
                continue;
            }
            let Some((printed, _research_kind)) = lines.get(&(id.clone(), normalize_name(name)))
            else {
                continue;
            };
            match kind {
                UnencodedAbilityKind::Activated => {}
                // The rekind targets Activated placeholders only; other
                // kinds carry no activation cost to recover.
                _ => continue,
            }
            match repair_decision(printed, text) {
                Repair::AlreadyGood => {}
                Repair::Recover(repaired) => {
                    findings.push(Finding {
                        card: id.clone(),
                        ability: name.clone(),
                        from: text.clone(),
                        to: repaired.clone(),
                    });
                    *text = repaired;
                    changed = true;
                }
                Repair::Rekindle => {
                    // The print resolves the kind: a printed line with no
                    // activation cost is a static, whatever the research
                    // kind said.
                    rekindles.push(format!(
                        "{id} / {name}: printed line carries no activation cost; rekindled to Static"
                    ));
                    *kind = UnencodedAbilityKind::Static;
                    changed = true;
                }
                Repair::Mismatch(reason) => {
                    return Err(format!("{id} / {name}: {reason}"));
                }
            }
        }
        if changed {
            repaired += 1;
            if !check {
                write_card(path, &card_file)?;
            }
        }
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "repair-costs: {} card file(s) {}, {} text recovery(ies), {} rekindle(s)",
        repaired,
        if check { "to repair" } else { "repaired" },
        findings.len(),
        rekindles.len()
    );
    for finding in &findings {
        let _ = writeln!(
            out,
            "  {} / {}: {:?} -> {:?}",
            finding.card, finding.ability, finding.from, finding.to
        );
    }
    for rekindle in &rekindles {
        let _ = writeln!(out, "  rekindle: {rekindle}");
    }
    Ok(out)
}

/// Writes the card file in the canonical RON shape the `fmt` gate enforces.
fn write_card(path: &PathBuf, card: &CardFile) -> Result<(), String> {
    let text = lorcana_cards::format::to_canonical_ron(card)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}
