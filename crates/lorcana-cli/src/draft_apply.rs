//! Template-assisted encoding: report, apply, propose, approve, and the
//! accuracy gate.
//!
//! `draft --set N` reports what the exact templates can encode across a set;
//! `draft --apply` (with an id or a set) writes exactly those matches into
//! card files and moves their coverage entries to `Encoded`. Everything the
//! templates cannot reproduce exactly stays an `Unencoded` placeholder for
//! hand rounds — or, through the assisted tier, for review: `draft
//! --propose` derives a reviewable proposal per refusing placeholder (the
//! owning family, the filled holes, the typed encoding, the unconsumed
//! remainder) and writes nothing, while `draft --approve` writes exactly one
//! reviewed proposal after the drift check, the re-derivation comparison,
//! the partial-composition refusal, and the registry's own validation. The oracle tests pin every template
//! to the committed set 1 and 2 hand encodings: a template that would write
//! a different encoding than a human chose is a test failure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_core::expression::{AbilityExpr, EffectExpr, UnencodedAbilityKind};
#[cfg(test)]
use lorcana_core::expression::{
    AbilityId, BindingId, CardQuery, CardSelection, ConditionExpr, CountSource, ModifierOperation,
    NameMatchMode, ObjectRef, ObjectTarget, Predicate, ReferenceExpr, StaticAbility,
    StaticModifier, StaticTarget, ValueExpr, ValueTiming,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardFile};
use serde::{Deserialize, Serialize};

use crate::draft::{braced_symbols, draft as draft_report, is_reminder_clause};
use crate::draft_templates::{CollectRefusal, Collected};
use crate::triage_abilities::{classify, classify_effect, is_location, Classification};

/// What applying one card did.
pub(crate) enum Applied {
    /// Nothing matched; the card was not touched.
    Nothing,
    /// The written ability names, in printed order.
    Written(Vec<String>),
}

/// One reviewable proposal: the typed encoding the owning family's grammar
/// composed for one refusing placeholder, plus everything a reviewer needs
/// to weigh it — the family, the filled holes, the unconsumed remainder,
/// and the ignored reminders (design D2).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Proposal {
    /// The definition id of the card carrying the placeholder.
    pub card: String,
    /// The printed ability name; `None` for the card's action effect.
    pub ability: Option<String>,
    /// The triage family whose grammar structured the wording (design D4:
    /// triage is the single authority on family membership).
    pub family: String,
    /// The owning change triage names for the family.
    pub owner: Option<String>,
    /// The placeholder text the proposal was derived from, verbatim: the
    /// approval's drift check compares the card's current text against this.
    pub placeholder: String,
    /// The typed holes the family grammar filled from the printed text
    /// (numbers, classifications, names, filters): a quick-scan digest;
    /// the full canonical encoding rides in `encoding`.
    pub holes: Vec<String>,
    /// The non-reminder clauses the composition did not consume, in printed
    /// order: the near-miss qualifier the reviewer weighs at review. The
    /// approval's write path refuses a remainder carrying such text — a
    /// partial composition reviews, it never writes — and its
    /// re-derivation gate refuses a remainder that has drifted from what
    /// the grammar leaves unconsumed: a blanked remainder beside a
    /// non-empty re-derived one is drift, never a complete-composition
    /// claim.
    pub remainder: Vec<String>,
    /// The reminder clauses the grammar ignored — safe to ignore, under the
    /// apply tier's reminder rules.
    pub reminders: Vec<String>,
    /// The composed encoding, in typed form.
    pub encoding: Encoding,
}

/// The composed clause of a proposal: an ability or an action effect.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) enum Encoding {
    /// A triggered, static, or activated ability.
    Ability(AbilityExpr),
    /// An action effect.
    Effect(EffectExpr),
}

/// The proposal artifact one `--propose --out` run writes: every proposal,
/// in deterministic order. Refusals ride in the report, not the artifact —
/// the artifact is the set of proposals a reviewer can approve.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Artifact {
    /// The proposals, sorted by (card, ability).
    pub proposals: Vec<Proposal>,
}

/// One refusal the propose run records: the placeholder, the typed reason,
/// and the printed clause the reason names (task 1.3).
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct RefusalRow {
    card: String,
    ability: String,
    reason: String,
    clause: String,
}

/// The parsed `draft` invocation: the selection (`id` or `--set`), the one
/// write path, and the write path's own arguments.
#[derive(Debug)]
struct DraftRequest {
    set: Option<u16>,
    id: Option<String>,
    ability: Option<String>,
    apply: bool,
    propose: bool,
    approve: Option<String>,
    out: Option<String>,
}

/// Parses and validates the `draft` arguments: one write path at a time,
/// `--out` only with `--propose`, and an ability name only with `--approve`
/// and a card id.
///
/// # Errors
///
/// Returns an error message when the arguments are invalid.
fn parse_draft_args(args: &[String]) -> Result<DraftRequest, String> {
    let mut request = DraftRequest {
        set: None,
        id: None,
        ability: None,
        apply: false,
        propose: false,
        approve: None,
        out: None,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--apply" => request.apply = true,
            "--propose" => request.propose = true,
            "--approve" => {
                index += 1;
                let value = args.get(index).ok_or("--approve requires a proposal artifact path")?;
                request.approve = Some(value.clone());
            }
            "--out" => {
                index += 1;
                let value = args.get(index).ok_or("--out requires a path")?;
                request.out = Some(value.clone());
            }
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                request.set = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--set expects a number, found {value:?}"))?,
                );
            }
            other => {
                if request.id.is_some() {
                    if request.approve.is_some() && request.ability.is_none() {
                        request.ability = Some(other.to_owned());
                    } else {
                        return Err(format!("unexpected draft argument {other:?}"));
                    }
                } else {
                    request.id = Some(other.to_owned());
                }
            }
        }
        index += 1;
    }
    let write_paths = usize::from(request.apply)
        + usize::from(request.propose)
        + usize::from(request.approve.is_some());
    if write_paths > 1 {
        return Err("draft takes one write path: --apply, --propose, or --approve".to_owned());
    }
    if request.out.is_some() && !request.propose {
        return Err("--out requires --propose".to_owned());
    }
    if request.approve.is_some() && request.set.is_some() {
        return Err("draft --approve takes a proposal artifact, not --set".to_owned());
    }
    if request.ability.is_some() && (request.approve.is_none() || request.id.is_none()) {
        return Err("an ability name requires --approve with a card id".to_owned());
    }
    Ok(request)
}

/// Runs the `draft` command extensions:
/// `[id | --set N] [--apply | --propose [--out <path>] | --approve <artifact> [id [ability]]]`.
///
/// Without a write flag this is the per-card suggestion report (`draft
/// <id>`, unchanged) or a per-set template report. `--apply` writes the
/// exact template matches into card files and moves their coverage entries
/// to `Encoded`; `--propose` derives the assisted tier's reviewable
/// proposals and writes nothing (`--out` names an artifact outside
/// `cards/`); `--approve` writes exactly one reviewed proposal after the
/// drift check, the re-derivation comparison, the partial-composition
/// refusal, and the registry's own validation. The three write flags are
/// mutually exclusive: template
/// apply and proposal approval are the two enumerable write paths.
///
/// # Errors
///
/// Returns an error message when arguments are invalid, the catalog or
/// coverage matrix fails to load, or a write fails.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let DraftRequest { set, id, ability, apply, propose, approve, out } = parse_draft_args(args)?;
    let out_path = out.as_deref().map(Path::new);
    match (id.as_deref(), set) {
        (Some(id), None) => {
            if let Some(artifact) = approve.as_deref() {
                run_approve(cards_dir, Path::new(artifact), Some(id), ability.as_deref())?;
                Ok(0)
            } else if apply {
                let applied = apply_card(cards_dir, id)?;
                match applied {
                    Applied::Nothing => println!("{id}: no exact template match; nothing written"),
                    Applied::Written(names) => {
                        println!("{id}: applied {} ability placeholder(s):", names.len());
                        for name in names {
                            println!("  + {name}");
                        }
                        if placeholders_left(cards_dir, id)? == 0 {
                            flip_coverage(cards_dir, &[id.to_owned()])?;
                        }
                    }
                }
                Ok(0)
            } else if propose {
                run_propose(cards_dir, Some(id), None, out_path)
            } else {
                println!("{}", draft_report(cards_dir, id)?);
                Ok(0)
            }
        }
        (Some(_), Some(_)) => Err("draft takes an id or --set, not both".to_owned()),
        (None, Some(set)) => {
            if apply {
                apply_set(cards_dir, set)
            } else if propose {
                run_propose(cards_dir, None, Some(set), out_path)
            } else {
                report_set(cards_dir, set)
            }
        }
        (None, None) => {
            if let Some(artifact) = approve.as_deref() {
                run_approve(cards_dir, Path::new(artifact), None, None)?;
                Ok(0)
            } else if propose {
                Err("--propose requires a card id or --set N".to_owned())
            } else {
                Err("draft requires a card id or --set N".to_owned())
            }
        }
    }
}

/// The per-set template report: matched, applied, and manual shares, with
/// the unmatched worklist grouped by normalized wording (task 2.4).
fn report_set(cards_dir: &Path, set: u16) -> Result<i32, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let matrix = crate::load_matrix(&coverage_path(cards_dir, set))?;
    let mut cards = 0usize;
    let mut cards_with_placeholders = 0usize;
    let mut abilities = 0usize;
    let mut matched = 0usize;
    let mut fully_matched_cards = 0usize;
    let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &matrix.entries {
        let Some(definition) = definition_of(&registry, &entry.id) else { continue };
        cards += 1;
        let (card_abilities, card_matched, refusals) = tally(definition);
        if card_abilities == 0 {
            continue;
        }
        cards_with_placeholders += 1;
        abilities += card_abilities;
        matched += card_matched;
        if card_matched == card_abilities {
            fully_matched_cards += 1;
        }
        for text in refusals {
            *unmatched.entry(text).or_default() += 1;
        }
    }
    println!("set {set} template report");
    println!("  cards: {cards} ({cards_with_placeholders} with placeholders)");
    println!(
        "  ability placeholders: {abilities}; exactly matched: {matched} ({}%)",
        percent(matched, abilities)
    );
    println!(
        "  cards fully encoded by templates: {fully_matched_cards} of {cards_with_placeholders} ({}%)",
        percent(fully_matched_cards, cards_with_placeholders)
    );
    println!("  unmatched wordings (occurrences):");
    let mut rows: Vec<(&String, &usize)> = unmatched.iter().collect();
    rows.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    for (text, count) in rows {
        println!("    {count:3} × {text}");
    }
    Ok(0)
}

/// Applies the exact template matches to every set card in id order: one
/// catalog build for the whole run, card files rendered before anything is
/// written, then the coverage entries of cards left without placeholders.
fn apply_set(cards_dir: &Path, set: u16) -> Result<i32, String> {
    let matrix = crate::load_matrix(&coverage_path(cards_dir, set))?;
    let mut ids: Vec<String> = matrix.entries.iter().map(|entry| entry.id.clone()).collect();
    ids.sort();
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let mut applied_cards = 0usize;
    let mut applied_abilities = 0usize;
    let mut manual_cards = 0usize;
    let mut encoded_ids = Vec::new();
    for id in &ids {
        let applied = apply_registry_card(&registry, cards_dir, id)?;
        match applied {
            Applied::Nothing => manual_cards += 1,
            Applied::Written(names) => {
                applied_cards += 1;
                applied_abilities += names.len();
                println!("{id}: {} applied", names.len());
                if placeholders_left(cards_dir, id)? == 0 {
                    encoded_ids.push(id.clone());
                }
            }
        }
    }
    // One reload proves the whole written catalog still parses together.
    crate::load_catalog(cards_dir)?;
    flip_coverage(cards_dir, &encoded_ids)?;
    println!(
        "set {set}: {applied_cards} cards updated ({applied_abilities} abilities), \
         {manual_cards} cards left manual"
    );
    Ok(0)
}

/// Applies the exact template matches to one card. All output is rendered
/// before anything is written; a file carrying comments is refused, because
/// the canonical renderer would silently drop them.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, the id is
/// unknown, or rendering or writing fails.
pub(crate) fn apply_card(cards_dir: &Path, id: &str) -> Result<Applied, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    apply_registry_card(&registry, cards_dir, id)
}

/// The transform behind [`apply_card`], over a caller-held registry so a
/// set-wide apply builds the catalog once.
fn apply_registry_card(
    registry: &lorcana_cards::registry::CardRegistry,
    cards_dir: &Path,
    id: &str,
) -> Result<Applied, String> {
    let definition_id =
        id.parse::<CardDefinitionId>().map_err(|_| format!("invalid card id: {id}"))?;
    let definition =
        registry.definition(&definition_id).ok_or_else(|| format!("unknown card id: {id}"))?;
    let mut abilities = Vec::new();
    let mut matched_names = Vec::new();
    for ability in &definition.abilities {
        match ability {
            AbilityExpr::Unencoded { name, kind, text } => {
                match crate::draft_templates::exact_ability(name, *kind, text) {
                    Some(replacement) => {
                        matched_names.push(name.clone());
                        abilities.push(replacement);
                    }
                    None => abilities.push(ability.clone()),
                }
            }
            other => abilities.push(other.clone()),
        }
    }
    let mut effects = Vec::new();
    for effect in &definition.effects {
        match effect {
            EffectExpr::Unencoded { text } => match crate::draft_templates::exact_effect(text) {
                Some(replacement) => {
                    matched_names.push("action effect".to_owned());
                    effects.push(replacement);
                }
                None => effects.push(effect.clone()),
            },
            other => effects.push(other.clone()),
        }
    }
    if matched_names.is_empty() {
        return Ok(Applied::Nothing);
    }
    let path = cards_dir.join(format!("{id}.ron"));
    let mut file = lorcana_cards::loader::load_card_file(&path)
        .map_err(|diagnostic| diagnostic.to_string())?;
    file.definition.abilities = abilities;
    file.definition.effects = effects;
    let rendered = lorcana_cards::format::to_canonical_ron(&file)
        .map_err(|error| format!("cannot render {id}: {error}"))?;
    if rendered.contains("//") {
        return Err(format!("{}: refusing to drop comments from a card file", path.display()));
    }
    // The canonical layout ends without a trailing newline; the formatter
    // --check enforces exactly this text.
    std::fs::write(&path, rendered)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(Applied::Written(matched_names))
}

/// The placeholder count a card still carries, read back from disk so the
/// coverage flip reflects what was actually written.
fn placeholders_left(cards_dir: &Path, id: &str) -> Result<usize, String> {
    let path = cards_dir.join(format!("{id}.ron"));
    let file = lorcana_cards::loader::load_card_file(&path)
        .map_err(|diagnostic| diagnostic.to_string())?;
    Ok(file
        .definition
        .abilities
        .iter()
        .filter(|ability| matches!(ability, AbilityExpr::Unencoded { .. }))
        .count())
}

/// Moves `Pending` coverage entries for `ids` to `Encoded` across every
/// per-set matrix. The matrices carry a hand-written header comment, so the
/// status field is edited in place instead of re-rendering the file; the
/// canonical entry layout is one field per line. A card that just lost its
/// last placeholder has at least one `Pending` entry, so fewer flips than
/// ids means the parse matched nothing — a reformatted matrix, say — and
/// the error makes that loud instead of silently keeping stale statuses.
fn flip_coverage(cards_dir: &Path, ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let sets_dir = cards_dir.join("sets");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| name.to_string_lossy().ends_with("-coverage.ron"))
        })
        .collect();
    paths.sort();
    let mut total_flipped = 0usize;
    for path in paths {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let mut current: Option<String> = None;
        let mut lines = Vec::new();
        let mut flipped = 0usize;
        for line in text.lines() {
            let mut line = line.to_owned();
            if let Some(rest) = line.trim_start().strip_prefix("id: ") {
                let name = rest.trim().trim_end_matches(',').trim_matches('"');
                current = ids.iter().find(|id| id.as_str() == name).cloned();
            } else if line.trim_start().starts_with("status: Pending") && current.is_some() {
                line = line.replacen("Pending", "Encoded", 1);
                flipped += 1;
            }
            lines.push(line);
        }
        if flipped == 0 {
            continue;
        }
        total_flipped += flipped;
        let mut text = lines.join("\n");
        text.push('\n');
        std::fs::write(&path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    if total_flipped < ids.len() {
        return Err(format!(
            "coverage flip matched {} of {} expected Pending entries under {} — \
             a matrix may not be in the canonical one-field-per-line layout",
            total_flipped,
            ids.len(),
            sets_dir.display()
        ));
    }
    println!("coverage: {total_flipped} entr(ies) moved to Encoded");
    Ok(())
}

fn coverage_path(cards_dir: &Path, set: u16) -> PathBuf {
    cards_dir.join("sets").join(format!("set-{set}-coverage.ron"))
}

fn definition_of<'a>(
    registry: &'a lorcana_cards::registry::CardRegistry,
    id: &str,
) -> Option<&'a CardDefinition> {
    let definition_id = id.parse::<CardDefinitionId>().ok()?;
    registry.definition(&definition_id)
}

/// One card's placeholder tally: total, exactly matched, and the refused
/// wordings (glyph-normalized, whitespace-collapsed).
fn tally(definition: &CardDefinition) -> (usize, usize, Vec<String>) {
    let mut total = 0usize;
    let mut matched = 0usize;
    let mut refusals = Vec::new();
    for ability in &definition.abilities {
        if let AbilityExpr::Unencoded { name, kind, text } = ability {
            total += 1;
            if crate::draft_templates::exact_ability(name, *kind, text).is_some() {
                matched += 1;
            } else {
                refusals.push(collapse_text(&braced_symbols(text)));
            }
        }
    }
    for effect in &definition.effects {
        if let EffectExpr::Unencoded { text } = effect {
            total += 1;
            if crate::draft_templates::exact_effect(text).is_some() {
                matched += 1;
            } else {
                refusals.push(collapse_text(&braced_symbols(text)));
            }
        }
    }
    (total, matched, refusals)
}

fn collapse_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn percent(part: usize, whole: usize) -> u64 {
    if whole == 0 {
        return 0;
    }
    u64::try_from(part * 100 / whole).unwrap_or(0)
}

// ── The assisted tier: proposals and approval ────────────────────────────
//
// The exact tier refuses every placeholder it cannot reproduce byte-exactly;
// the assisted tier turns each refusal into a reviewable proposal (design
// D2) or a typed refusal (task 1.3), and writes a card only through an
// explicit approval that re-validates everything (design D3).

/// What the derivation found: the proposals, the typed refusals, and the
/// count of exact-tier matches `draft --apply` owns.
struct Derivation {
    proposals: Vec<Proposal>,
    refusals: Vec<RefusalRow>,
    skipped: usize,
}

/// The assisted tier's derivation over one card or one set: every
/// placeholder the exact tier refuses, routed through the triage to its
/// owning family's collecting composer (design D4). Proposals carry the
/// family, the filled holes, the typed encoding, and the unconsumed
/// remainder; refusals name their reason and the clause they name.
/// Deterministic (design D1): same catalog, same proposals.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load or the id is
/// unknown.
fn derive_proposals(
    cards_dir: &Path,
    id: Option<&str>,
    set: Option<u16>,
) -> Result<Derivation, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let membership = crate::triage_abilities::set_membership(cards_dir)?;
    let mut definitions: Vec<&CardDefinition> = registry.definitions().collect();
    definitions.sort_by_key(|definition| definition.id.as_str());
    let mut proposals: Vec<Proposal> = Vec::new();
    let mut refusals: Vec<RefusalRow> = Vec::new();
    let mut skipped = 0usize;
    let mut card_found = id.is_none();
    for definition in definitions {
        if let Some(id) = id {
            if definition.id.as_str() != id {
                continue;
            }
            card_found = true;
        } else if let Some(set) = set {
            let printed =
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&set));
            if !printed {
                continue;
            }
        }
        for ability in &definition.abilities {
            let AbilityExpr::Unencoded { name, kind, text } = ability else {
                continue;
            };
            route_ability(
                definition,
                name,
                *kind,
                text,
                &mut proposals,
                &mut refusals,
                &mut skipped,
            )?;
        }
        for effect in &definition.effects {
            let EffectExpr::Unencoded { text } = effect else {
                continue;
            };
            route_effect(definition, text, &mut proposals, &mut refusals, &mut skipped)?;
        }
    }
    if !card_found {
        return Err(format!("unknown card id: {}", id.unwrap_or_default()));
    }
    proposals
        .sort_by(|left, right| (&left.card, &left.ability).cmp(&(&right.card, &right.ability)));
    refusals.sort();
    Ok(Derivation { proposals, refusals, skipped })
}

/// The `--propose` report: the derivation printed for review, plus the
/// optional artifact write. Nothing under `cards/` is written: `--out` must
/// name an artifact outside the catalog.
///
/// # Errors
///
/// Returns an error message when the derivation fails, an encoding fails
/// to render, or the artifact write fails.
fn run_propose(
    cards_dir: &Path,
    id: Option<&str>,
    set: Option<u16>,
    out: Option<&Path>,
) -> Result<i32, String> {
    let Derivation { proposals, refusals, skipped } = derive_proposals(cards_dir, id, set)?;
    match (id, set) {
        (Some(id), _) => println!("{id} assisted proposals"),
        (None, Some(set)) => println!("set {set} assisted proposals"),
        (None, None) => println!("assisted proposals"),
    }
    if proposals.is_empty() {
        println!("  no proposals: every refusing placeholder is a typed refusal");
    }
    for proposal in &proposals {
        println!();
        println!(
            "  {} — {} [family: {}]",
            proposal.card,
            proposal.ability.as_deref().unwrap_or("(action effect)"),
            proposal.family
        );
        println!("    printed text: {}", collapse_text(&proposal.placeholder));
        println!("    holes: {}", join_or_none(&proposal.holes, "; "));
        println!("    remainder: {}", join_or_none(&proposal.remainder, " | "));
        println!("    reminders: {}", join_or_none(&proposal.reminders, " | "));
        println!("    proposed encoding (canonical RON):");
        for line in encoding_ron(&proposal.encoding)?.lines() {
            println!("      {line}");
        }
    }
    if !refusals.is_empty() {
        println!();
        println!("  refusals:");
        for refusal in &refusals {
            println!(
                "    {} — {}: {} — \"{}\"",
                refusal.card,
                refusal.ability,
                refusal.reason,
                collapse_text(&refusal.clause)
            );
        }
    }
    println!();
    println!(
        "  summary: {} proposal(s), {} refusal(s), {} exact-tier match(es) left to --apply",
        proposals.len(),
        refusals.len(),
        skipped
    );
    if let Some(out) = out {
        refuse_catalog_artifact(cards_dir, out)?;
        let rendered = lorcana_cards::format::to_canonical_ron(&Artifact { proposals })
            .map_err(|error| format!("cannot render the proposal artifact: {error}"))?;
        std::fs::write(out, rendered)
            .map_err(|error| format!("cannot write {}: {error}", out.display()))?;
        println!("  artifact: written to {}", out.display());
    }
    Ok(0)
}

/// Routes one ability placeholder: the triage first (design D4), then the
/// owning family's collecting composer. A `TemplateHit` is the exact tier's
/// — `draft --apply` writes those, the propose tier counts and skips them.
fn route_ability(
    definition: &CardDefinition,
    name: &str,
    kind: UnencodedAbilityKind,
    text: &str,
    proposals: &mut Vec<Proposal>,
    refusals: &mut Vec<RefusalRow>,
    skipped: &mut usize,
) -> Result<(), String> {
    match classify(name, kind, text, is_location(definition)) {
        Classification::TemplateHit => {
            *skipped += 1;
            Ok(())
        }
        Classification::Grammar { family, owner: Some(owner) } => record_collection(
            definition,
            Some(name),
            family,
            owner,
            text,
            crate::draft_templates::collect_ability(name, kind, text),
            Encoding::Ability,
            proposals,
            refusals,
        ),
        Classification::Grammar { .. } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: name.to_owned(),
                reason: "triage owns no family for this wording".to_owned(),
                clause: text.to_owned(),
            });
            Ok(())
        }
        Classification::Primitive { owner } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: name.to_owned(),
                reason: format!("the wording needs an engine primitive ({owner})"),
                clause: text.to_owned(),
            });
            Ok(())
        }
        Classification::Interpretation { reason } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: name.to_owned(),
                reason: format!("the wording needs a recorded decision ({reason})"),
                clause: text.to_owned(),
            });
            Ok(())
        }
    }
}

/// Routes one action-effect placeholder: the same triage-first routing as
/// [`route_ability`], over the effect classifier and composer.
fn route_effect(
    definition: &CardDefinition,
    text: &str,
    proposals: &mut Vec<Proposal>,
    refusals: &mut Vec<RefusalRow>,
    skipped: &mut usize,
) -> Result<(), String> {
    match classify_effect(text) {
        Classification::TemplateHit => {
            *skipped += 1;
            Ok(())
        }
        Classification::Grammar { family, owner: Some(owner) } => record_collection(
            definition,
            None,
            family,
            owner,
            text,
            crate::draft_templates::collect_effect(text),
            Encoding::Effect,
            proposals,
            refusals,
        ),
        Classification::Grammar { .. } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: "(action effect)".to_owned(),
                reason: "triage owns no family for this wording".to_owned(),
                clause: text.to_owned(),
            });
            Ok(())
        }
        Classification::Primitive { owner } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: "(action effect)".to_owned(),
                reason: format!("the wording needs an engine primitive ({owner})"),
                clause: text.to_owned(),
            });
            Ok(())
        }
        Classification::Interpretation { reason } => {
            refusals.push(RefusalRow {
                card: definition.id.to_string(),
                ability: "(action effect)".to_owned(),
                reason: format!("the wording needs a recorded decision ({reason})"),
                clause: text.to_owned(),
            });
            Ok(())
        }
    }
}

/// Files one collection outcome: a proposal when the composing produced an
/// encoding, a typed refusal when the grammar refused or no clause composed
/// (the remainder then names the clauses the vocabulary could not express).
#[allow(clippy::too_many_arguments)] // one argument per routing fact: the slot, the outcome, and the two sinks
fn record_collection<T>(
    definition: &CardDefinition,
    ability: Option<&str>,
    family: &str,
    owner: &str,
    text: &str,
    collected: Result<Collected<T>, CollectRefusal>,
    wrap: impl FnOnce(T) -> Encoding,
    proposals: &mut Vec<Proposal>,
    refusals: &mut Vec<RefusalRow>,
) -> Result<(), String> {
    let card = definition.id.to_string();
    let ability_label = ability.unwrap_or("(action effect)").to_owned();
    match collected {
        Err(refusal) => {
            refusals.push(RefusalRow {
                card,
                ability: ability_label,
                reason: refusal.reason().to_owned(),
                clause: refusal.clause().to_owned(),
            });
        }
        Ok(collected) => {
            if let Some(encoding) = collected.encoding {
                let mut proposal = Proposal {
                    card: definition.id.to_string(),
                    ability: ability.map(str::to_owned),
                    family: family.to_owned(),
                    owner: Some(owner.to_owned()),
                    placeholder: text.to_owned(),
                    holes: Vec::new(),
                    remainder: collected.remainder,
                    reminders: collected.reminders,
                    encoding: wrap(encoding),
                };
                proposal.holes = holes_of(
                    &proposal.encoding,
                    &proposal.placeholder,
                    proposal.ability.as_deref(),
                )?;
                proposals.push(proposal);
            } else {
                refusals.push(RefusalRow {
                    card: definition.id.to_string(),
                    ability: ability_label,
                    reason: "the vocabulary composed no clause of this placeholder".to_owned(),
                    // Name the clauses the vocabulary could not compose; a
                    // reminder-only remainder still names the full text, so
                    // the refusal never carries an empty clause.
                    clause: if collected.remainder.is_empty() {
                        text.to_owned()
                    } else {
                        collected.remainder.join(" ")
                    },
                });
            }
        }
    }
    Ok(())
}

/// The assisted tier's write path: one reviewed proposal, written verbatim
/// after the drift check, the re-derivation comparison, the
/// partial-composition refusal, and the registry's per-file validation. The
/// coverage entry moves `Pending` → `Encoded` only
/// when the write removed the card's last placeholder, and the entry's
/// `interpretation` field records the assisted tier when it carries none —
/// never `Verified`: status is the coverage tooling's derivation from
/// evidence, not the writer's to grant (design D3).
///
/// # Errors
///
/// Returns an error message when the artifact fails to load or select, the
/// placeholder drifted, the grammar no longer composes the reviewed
/// encoding or leaves a different remainder, the remainder carries
/// non-reminder text, validation fails, or a write fails.
fn run_approve(
    cards_dir: &Path,
    artifact_path: &Path,
    id: Option<&str>,
    ability: Option<&str>,
) -> Result<(), String> {
    let text = std::fs::read_to_string(artifact_path)
        .map_err(|error| format!("cannot read {}: {error}", artifact_path.display()))?;
    let artifact: Artifact = ron::from_str(&text).map_err(|error| {
        format!("cannot parse proposal artifact {}: {error}", artifact_path.display())
    })?;
    let proposal = select_proposal(&artifact.proposals, id, ability)?;
    let card = proposal.card.clone();
    let definition_id = card
        .parse::<CardDefinitionId>()
        .map_err(|_| format!("proposal names an invalid card id: {card}"))?;
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let definition =
        registry.definition(&definition_id).ok_or_else(|| format!("unknown card id: {card}"))?;
    // The placeholder slot: the proposal names the ability (or the action
    // effect); the drift check compares the stored text against the text
    // the proposal was derived from.
    let (kind, slot_text) = locate_slot(definition, proposal)?;
    if slot_text != proposal.placeholder {
        return Err(format!(
            "{card}: the placeholder drifted since the proposal was derived\n  proposed from: {}\n  the card now carries: {}",
            collapse_text(&proposal.placeholder),
            collapse_text(&slot_text)
        ));
    }
    check_rederivation(definition, proposal, kind, &slot_text)?;
    // The partial-composition gate: the write is unreachable while the
    // remainder carries non-reminder text — the proposal reviews, it does
    // not write.
    check_partial_composition(proposal)?;
    let path = cards_dir.join(format!("{card}.ron"));
    let rendered = build_candidate(&card, &path, proposal)?;
    validate_candidate(&card, &path, &rendered)?;
    // The canonical layout ends without a trailing newline; the formatter
    // --check enforces exactly this text.
    std::fs::write(&path, rendered)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    println!(
        "{card}: approved proposal written ({} placeholder replaced)",
        proposal.ability.as_deref().unwrap_or("(action effect)")
    );
    // One reload proves the written catalog still parses together.
    crate::load_catalog(cards_dir)?;
    if placeholders_left(cards_dir, &card)? == 0 {
        flip_coverage(cards_dir, std::slice::from_ref(&card))?;
    }
    record_interpretation(cards_dir, &card, &proposal.family)?;
    Ok(())
}

/// Locates the placeholder slot the proposal names: the ability by printed
/// name, or the card's single action-effect placeholder.
///
/// # Errors
///
/// Returns an error message when the card no longer carries the slot, or
/// carries more than one candidate for it.
fn locate_slot(
    definition: &CardDefinition,
    proposal: &Proposal,
) -> Result<(Option<UnencodedAbilityKind>, String), String> {
    let card = &proposal.card;
    if let Some(name) = proposal.ability.as_deref() {
        let mut slots = definition.abilities.iter().filter_map(|ability| match ability {
            AbilityExpr::Unencoded { name: slot, kind, text } if slot == name => {
                Some((*kind, text.as_str()))
            }
            _ => None,
        });
        let Some((kind, slot_text)) = slots.next() else {
            return Err(format!("{card}: the card no longer carries the placeholder {name:?}"));
        };
        if slots.next().is_some() {
            return Err(format!(
                "{card}: the placeholder {name:?} appears more than once; the approve path writes one"
            ));
        }
        return Ok((Some(kind), slot_text.to_owned()));
    }
    let mut slots = definition.effects.iter().filter_map(|effect| match effect {
        EffectExpr::Unencoded { text } => Some(text.as_str()),
        _ => None,
    });
    let Some(slot_text) = slots.next() else {
        return Err(format!("{card}: the card no longer carries an action-effect placeholder"));
    };
    if slots.next().is_some() {
        return Err(format!(
            "{card}: the card carries more than one action-effect placeholder; the approve path writes one"
        ));
    }
    Ok((None, slot_text.to_owned()))
}

/// The re-derivation gate (design D1): the current grammar must still route
/// the wording to an owning family, compose exactly the reviewed encoding,
/// and leave exactly the remainder the artifact records — a grammar that
/// moved, or an artifact that was edited, since the proposal was derived
/// refuses rather than writing something the reviewer did not see.
///
/// # Errors
///
/// Returns an error message when the triage no longer routes the wording,
/// the collection refuses, the composed encoding differs from the reviewed
/// one, or the re-derived remainder differs from the artifact's.
fn check_rederivation(
    definition: &CardDefinition,
    proposal: &Proposal,
    kind: Option<UnencodedAbilityKind>,
    slot_text: &str,
) -> Result<(), String> {
    let card = &proposal.card;
    match (proposal.ability.as_deref(), &proposal.encoding) {
        (Some(name), Encoding::Ability(proposed)) => {
            let Some(kind) = kind else {
                return Err(format!("{card}: the placeholder slot lost its kind"));
            };
            check_reroute(&classify(name, kind, slot_text, is_location(definition)), card)?;
            let collected = crate::draft_templates::collect_ability(name, kind, slot_text)
                .map_err(|refusal| {
                    format!(
                        "{card}: the grammar no longer composes this placeholder: {}",
                        refusal.reason()
                    )
                })?;
            if collected.encoding.as_ref() != Some(proposed) {
                return Err(grammar_drifted(card));
            }
            check_remainder_rederivation(card, &proposal.remainder, &collected.remainder)?;
            Ok(())
        }
        (None, Encoding::Effect(proposed)) => {
            check_reroute(&classify_effect(slot_text), card)?;
            let collected =
                crate::draft_templates::collect_effect(slot_text).map_err(|refusal| {
                    format!(
                        "{card}: the grammar no longer composes this placeholder: {}",
                        refusal.reason()
                    )
                })?;
            if collected.encoding.as_ref() != Some(proposed) {
                return Err(grammar_drifted(card));
            }
            check_remainder_rederivation(card, &proposal.remainder, &collected.remainder)?;
            Ok(())
        }
        _ => {
            Err(format!("{card}: the proposal's encoding kind does not match the placeholder kind"))
        }
    }
}

/// The re-derivation gate's remainder comparison: the artifact's recorded
/// remainder is not trusted — re-derivation must still leave exactly what
/// the artifact states. Both sides normalize the same way (every clause
/// collapsed, so whitespace is not drift), and the propose tier's own
/// reminder classification decides the one shape that passes without
/// equality: an artifact remainder of solely parenthetical reminders is the
/// complete-composition claim — everything left is engine-regenerable
/// reminder text — that `check_partial_composition` already adjudicates. A
/// blanked remainder beside a re-derived remainder is drift, never that
/// claim: the artifact was hand-edited or derived under an older grammar,
/// and the write refuses rather than composing past the reviewer's record.
///
/// # Errors
///
/// Returns a drift-style error naming the card, the artifact's remainder,
/// and the re-derived remainder.
fn check_remainder_rederivation(
    card: &str,
    artifact_remainder: &[String],
    rederived_remainder: &[String],
) -> Result<(), String> {
    let artifact: Vec<String> =
        artifact_remainder.iter().map(String::as_str).map(collapse_text).collect();
    let rederived: Vec<String> =
        rederived_remainder.iter().map(String::as_str).map(collapse_text).collect();
    let carries_blocking_clause = artifact.iter().any(|clause| !is_reminder_clause(clause));
    if (!artifact.is_empty() && !carries_blocking_clause) || artifact == rederived {
        return Ok(());
    }
    Err(format!(
        "{card}: the proposal's remainder has drifted since it was derived; re-run `draft --propose` and review the new proposal\n  the artifact carries: {}\n  the grammar now leaves: {}",
        join_or_none(&artifact, " | "),
        join_or_none(&rederived, " | ")
    ))
}

/// The grammar-drift refusal shared by both re-derivation arms.
fn grammar_drifted(card: &str) -> String {
    format!(
        "{card}: the grammar has drifted since the proposal was derived; re-run `draft --propose` and review the new proposal"
    )
}

/// The partial-composition gate: the write path writes complete encodings
/// only. A proposal whose remainder carries clause text that is not
/// reminder text is reviewed material — the propose report lists the
/// partial composition and its remainder — never a write: the unconsumed
/// clauses name the behavior the encoding does not carry, and writing it
/// would silently drop them. The card stays `Unencoded` for a hand round.
/// The classification is the propose tier's own (design D2): a fully
/// parenthetical clause is a reminder the engine generates from typed data,
/// safe to ignore.
///
/// # Errors
///
/// Returns an error message naming the unconsumed clause text when the
/// remainder carries non-reminder text.
fn check_partial_composition(proposal: &Proposal) -> Result<(), String> {
    let card = &proposal.card;
    let unconsumed: Vec<&str> = proposal
        .remainder
        .iter()
        .map(String::as_str)
        .filter(|clause| !is_reminder_clause(clause))
        .collect();
    if unconsumed.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{card}: refusing to write a partial composition — the proposal's remainder \
         carries unconsumed clause(s) the encoding does not compose: {}; the card \
         stays Unencoded",
        unconsumed
            .iter()
            .map(|clause| format!("{:?}", collapse_text(clause)))
            .collect::<Vec<_>>()
            .join(" | ")
    ))
}

/// The candidate file: the proposal's encoding replaces the placeholder
/// slot, rendered in the oracle's canonical form. The canonical layout ends
/// without a trailing newline; the formatter `--check` enforces exactly
/// this text. Comments would be dropped by the rendering, so a card file
/// carrying any is refused rather than silently rewritten.
///
/// # Errors
///
/// Returns an error message when the card file fails to load or render, or
/// carries comments the canonical form would drop.
fn build_candidate(card: &str, path: &Path, proposal: &Proposal) -> Result<String, String> {
    let mut file =
        lorcana_cards::loader::load_card_file(path).map_err(|diagnostic| diagnostic.to_string())?;
    if let Some(name) = proposal.ability.as_deref() {
        let Encoding::Ability(replacement) = &proposal.encoding else {
            return Err(format!(
                "{card}: the proposal's encoding kind does not match the placeholder kind"
            ));
        };
        let mut replaced = false;
        file.definition.abilities = std::mem::take(&mut file.definition.abilities)
            .into_iter()
            .map(|ability| {
                if replaced {
                    return ability;
                }
                match &ability {
                    AbilityExpr::Unencoded { name: slot, .. } if slot == name => {
                        replaced = true;
                        replacement.clone()
                    }
                    _ => ability,
                }
            })
            .collect();
        if !replaced {
            return Err(format!("{card}: the card no longer carries the placeholder {name:?}"));
        }
    } else {
        let Encoding::Effect(replacement) = &proposal.encoding else {
            return Err(format!(
                "{card}: the proposal's encoding kind does not match the placeholder kind"
            ));
        };
        let mut replaced = false;
        file.definition.effects = std::mem::take(&mut file.definition.effects)
            .into_iter()
            .map(|effect| {
                if replaced {
                    return effect;
                }
                if matches!(effect, EffectExpr::Unencoded { .. }) {
                    replaced = true;
                    replacement.clone()
                } else {
                    effect
                }
            })
            .collect();
        if !replaced {
            return Err(format!("{card}: the card no longer carries an action-effect placeholder"));
        }
    }
    let rendered = lorcana_cards::format::to_canonical_ron(&file)
        .map_err(|error| format!("cannot render {card}: {error}"))?;
    if rendered.contains("//") {
        return Err(format!("{card}: refusing to drop comments from a card file"));
    }
    Ok(rendered)
}

/// The registry's per-file validation runs on the rendered text before the
/// write, so a failed gate leaves the placeholder untouched (the
/// proposed-encoding contract's single gated path). Unencoded placeholders
/// are tolerated exactly as the registry's lenient build tolerates them:
/// they are the catalog's own input shape, not a failure of the encoding
/// this write replaced the slot with.
///
/// # Errors
///
/// Returns an error message when the rendered text fails to re-parse or a
/// non-placeholder validation diagnostic fires.
fn validate_candidate(card: &str, path: &Path, rendered: &str) -> Result<(), String> {
    let parsed: CardFile = ron::from_str(rendered)
        .map_err(|error| format!("cannot re-parse the rendered {card}: {error}"))?;
    let mut diagnostics =
        lorcana_cards::semantic::validate_kind_semantics(path, &parsed.definition);
    diagnostics.extend(lorcana_cards::semantic::validate_references(path, &parsed.definition));
    diagnostics.extend(lorcana_cards::semantic::validate_authoring_shape(path, &parsed.definition));
    // The registry's lenient rule (registry.rs `build_with`): an unencoded
    // placeholder is data the loader carries, never a refusal of the write.
    diagnostics.retain(|diagnostic| {
        diagnostic.code != lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility
    });
    if diagnostics.is_empty() {
        return Ok(());
    }
    let rendered_diagnostics: Vec<String> = diagnostics.iter().map(ToString::to_string).collect();
    Err(format!(
        "{card}: registry validation refuses the approved encoding:\n{}",
        rendered_diagnostics.join("\n")
    ))
}

/// The re-derivation's triage gate: the placeholder must still route to an
/// owning family, or the approval refuses naming the new route.
fn check_reroute(class: &Classification, card: &str) -> Result<(), String> {
    match class {
        Classification::TemplateHit => Err(format!(
            "{card}: the exact tier now matches this placeholder; `draft --apply` owns it"
        )),
        Classification::Grammar { owner: Some(_), .. } => Ok(()),
        Classification::Grammar { .. } => {
            Err(format!("{card}: triage owns no family for this wording anymore"))
        }
        Classification::Primitive { owner } => {
            Err(format!("{card}: the wording needs an engine primitive ({owner})"))
        }
        Classification::Interpretation { reason } => {
            Err(format!("{card}: the wording needs a recorded decision ({reason})"))
        }
    }
}

/// Selects the one proposal an `--approve` invocation names: the artifact's
/// only proposal, or the one for a card — and, when the card carries
/// several, the one whose printed ability name (or `"(action effect)"`)
/// matches.
fn select_proposal<'a>(
    proposals: &'a [Proposal],
    id: Option<&str>,
    ability: Option<&str>,
) -> Result<&'a Proposal, String> {
    if ability.is_some() && id.is_none() {
        return Err("an ability name requires a card id".to_owned());
    }
    let candidates: Vec<&Proposal> = match (id, ability) {
        (None, None) => proposals.iter().collect(),
        (Some(id), None) => proposals.iter().filter(|proposal| proposal.card == id).collect(),
        (Some(id), Some(want)) => proposals
            .iter()
            .filter(|proposal| {
                proposal.card == id
                    && proposal.ability.as_deref().unwrap_or("(action effect)") == want
            })
            .collect(),
        (None, Some(_)) => Vec::new(),
    };
    match candidates.len() {
        0 => Err(match id {
            Some(id) => format!("the proposal artifact carries no proposal for {id}"),
            None => "the proposal artifact carries no proposals".to_owned(),
        }),
        1 => Ok(candidates[0]),
        many => Err(match id {
            Some(id) => format!(
                "the proposal artifact carries {many} proposals for {id}; name the ability too (or \"(action effect)\")"
            ),
            None => format!("the proposal artifact carries {many} proposals; name the card"),
        }),
    }
}

/// Records the assisted tier in the coverage matrix's `interpretation`
/// field — the provenance note the proposed-encoding contract names — for
/// every entry of the card that carries none. The entry's status is the
/// coverage tooling's to derive; this writes the note only, never a status.
/// In-place line edit, under the same canonical-layout rule as
/// [`flip_coverage`].
///
/// # Errors
///
/// Returns an error message when a matrix cannot be read, the card has no
/// entry, or an entry carries no canonical `interpretation` line to record
/// into.
fn record_interpretation(cards_dir: &Path, id: &str, family: &str) -> Result<(), String> {
    let note = format!(
        "Assisted tier: `draft --approve` wrote this encoding from a reviewed proposal (family: {family})."
    );
    let quoted =
        ron::to_string(&note).map_err(|error| format!("cannot encode the note: {error}"))?;
    let sets_dir = cards_dir.join("sets");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| name.to_string_lossy().ends_with("-coverage.ron"))
        })
        .collect();
    paths.sort();
    let mut entry_seen = false;
    let mut interpretation_seen = false;
    for path in &paths {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let mut current: Option<String> = None;
        let mut lines = Vec::new();
        let mut changed = false;
        for line in text.lines() {
            let mut line = line.to_owned();
            if let Some(rest) = line.trim_start().strip_prefix("id: ") {
                let name = rest.trim().trim_end_matches(',').trim_matches('"');
                current = (name == id).then(|| id.to_owned());
                if current.is_some() {
                    entry_seen = true;
                }
            } else if current.is_some() {
                if line.trim_start().starts_with("interpretation:") {
                    interpretation_seen = true;
                }
                if line.trim_start().starts_with("interpretation: None") {
                    line = line.replacen(
                        "interpretation: None",
                        &format!("interpretation: Some({quoted})"),
                        1,
                    );
                    changed = true;
                }
            }
            lines.push(line);
        }
        if changed {
            let mut text = lines.join("\n");
            text.push('\n');
            std::fs::write(path, text)
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        }
    }
    if !entry_seen {
        return Err(format!(
            "coverage: no entry for {id} under {} — the assisted tier cannot be recorded",
            sets_dir.display()
        ));
    }
    if !interpretation_seen {
        return Err(format!(
            "coverage: entry {id} carries no canonical `interpretation` line — a matrix may not be in the canonical one-field-per-line layout"
        ));
    }
    Ok(())
}

/// The proposal artifact must live outside `cards/`: `--propose` writes no
/// file under the catalog (the read-only requirement), so an `--out` inside
/// it is refused rather than becoming a third write path.
fn refuse_catalog_artifact(cards_dir: &Path, out: &Path) -> Result<(), String> {
    let Ok(cards_dir) = cards_dir.canonicalize() else {
        return Ok(());
    };
    let parent =
        out.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if let Ok(parent) = parent.canonicalize() {
        if parent.starts_with(cards_dir) {
            return Err(format!(
                "--out {} lives under cards/: the proposal artifact must live outside the catalog",
                out.display()
            ));
        }
    }
    Ok(())
}

/// The keys whose values are typed holes, mapped to the label the report
/// prints: the numbers, classifications, names, and filters the family
/// grammar reads from the printed text.
const HOLE_KEYS: &[(&str, &str)] = &[
    ("amount", "amount"),
    ("at_location", "at-location"),
    ("card_type", "kind"),
    ("classification", "classification"),
    ("classifications", "classification"),
    ("count", "count"),
    ("keyword", "keyword"),
    ("keywords", "keyword"),
    ("name", "name"),
    ("not_card_type", "not-kind"),
    ("owner", "owner"),
    ("state", "state"),
    ("zone", "zone"),
];

/// The typed holes the composed encoding carries, as `label: value` digest
/// entries: a quick scan for the reviewer, since the full canonical encoding
/// rides in the proposal. Derived from the rendered canonical text — the
/// RON value parse drops enum variant names (`Character` parses as an
/// unnamed unit), so the text is the only form carrying the classification
/// and filter names. The ability's own name echo (recorded verbatim in the
/// proposal) is skipped.
///
/// # Errors
///
/// Returns an error message when the encoding fails to render.
fn holes_of(
    encoding: &Encoding,
    placeholder: &str,
    ability: Option<&str>,
) -> Result<Vec<String>, String> {
    let rendered = encoding_ron(encoding)?;
    let mut holes = Vec::new();
    collect_text_holes(&rendered, placeholder, ability, &mut holes);
    holes.sort();
    holes.dedup();
    Ok(holes)
}

/// Scans the rendered encoding, recording every hole-like key's value.
fn collect_text_holes(
    rendered: &str,
    placeholder: &str,
    ability: Option<&str>,
    holes: &mut Vec<String>,
) {
    let mut cursor = 0;
    while let Some((label, value_start)) = next_hole_key(rendered, cursor) {
        let span = value_span(rendered, value_start);
        push_hole_values(span, label, placeholder, ability, holes);
        cursor = value_start + span.len();
    }
}

/// The next hole-like key occurrence at or after `from`: a key starting a
/// value position (the input start, or after whitespace, `(`, `[`, or `,`)
/// and followed by `": "`. Quoted spans are skipped — a name's text is
/// never a key. The byte comparisons keep mid-character positions out of
/// the `str` slicing.
fn next_hole_key(rendered: &str, from: usize) -> Option<(&'static str, usize)> {
    let bytes = rendered.as_bytes();
    let mut index = from;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = skip_quoted(rendered, index);
            }
            b' ' | b'\t' | b'\r' | b'\n' | b'(' | b'[' | b',' => index += 1,
            _ => {
                for (hole_key, label) in HOLE_KEYS {
                    let key_bytes = hole_key.as_bytes();
                    let starts = index + key_bytes.len() <= bytes.len()
                        && bytes[index..index + key_bytes.len()] == *key_bytes
                        && bytes[index + key_bytes.len()..].starts_with(b": ");
                    let boundary = index == 0
                        || (!bytes[index - 1].is_ascii_alphanumeric() && bytes[index - 1] != b'_');
                    if starts && boundary {
                        return Some((label, index + key_bytes.len() + 2));
                    }
                }
                index += 1;
            }
        }
    }
    None
}

/// Skips the quoted span starting at the opening quote, returning the index
/// just after the closing quote (or the end of input).
fn skip_quoted(rendered: &str, from: usize) -> usize {
    let bytes = rendered.as_bytes();
    let mut index = from + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return index + 1,
            _ => index += 1,
        }
    }
    bytes.len()
}

/// The value span starting at `start`: everything up to a depth-0 `,`,
/// `)`, `]`, or newline (the input end closes it too). Quoted spans and
/// nested brackets and parens are tracked, so `Resolved(Fixed(2))` stays
/// one span. The delimiters are ASCII, so the slice never splits a
/// character.
fn value_span(rendered: &str, start: usize) -> &str {
    let bytes = rendered.as_bytes();
    let mut depth = 0usize;
    let mut index = start;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = skip_quoted(rendered, index);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            b',' | b'\n' if depth == 0 => break,
            _ => {}
        }
        index += 1;
    }
    &rendered[start..index.min(bytes.len())]
}

/// Normalizes one captured value span into digest entries: quoted strings
/// and bare tokens pass through as-is; bracketed lists contribute one entry
/// per element; compound values (`Resolved(Fixed(2))`, `Some(Source)`)
/// contribute their first quoted string, number, or identifier — the value
/// the grammar filled. The ability's own echo is skipped: the proposal
/// records the printed name and text verbatim.
fn push_hole_values(
    span: &str,
    label: &str,
    placeholder: &str,
    ability: Option<&str>,
    holes: &mut Vec<String>,
) {
    let span = span.trim();
    if let Some(list) = span.strip_prefix('[').and_then(|list| list.strip_suffix(']')) {
        for element in list.split(',') {
            push_hole_values(element, label, placeholder, ability, holes);
        }
        return;
    }
    let Some(value) = normalize_hole_value(span) else {
        return;
    };
    // `None` carries no hole, and the ability's own echo records nothing
    // the reviewer has not already read in the proposal.
    if value == "None" || value == placeholder || ability.is_some_and(|name| value == name) {
        return;
    }
    holes.push(format!("{label}: {value}"));
}

/// The display form of one captured value span: `None` when the span
/// carries nothing to record.
fn normalize_hole_value(span: &str) -> Option<String> {
    let span = span.trim();
    if span.starts_with('"') {
        return unquote_hole_string(span);
    }
    if !span.is_empty()
        && span.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
    {
        return Some(span.to_owned());
    }
    // An Option wrapper carries its payload, not the wrapper: the hole is
    // what the grammar filled, not how the field is typed.
    if let Some(inner) = span.strip_prefix("Some(").and_then(|inner| inner.strip_suffix(')')) {
        return normalize_hole_value(inner);
    }
    // A compound value: the first quoted string, else the first number
    // (sign included), else the first identifier.
    first_quoted(span).or_else(|| first_number(span)).or_else(|| first_identifier(span))
}

/// The unquoted, minimally unescaped text of a quoted span.
fn unquote_hole_string(span: &str) -> Option<String> {
    let inner = span.strip_prefix('"')?.strip_suffix('"')?;
    let mut unescaped = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            unescaped.push(characters.next().unwrap_or('\\'));
        } else {
            unescaped.push(character);
        }
    }
    Some(unescaped)
}

/// The first quoted string inside a compound value.
fn first_quoted(span: &str) -> Option<String> {
    let opening = span.find('"')?;
    let bytes = span.as_bytes();
    let mut index = opening + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return unquote_hole_string(&span[opening..=index]),
            _ => index += 1,
        }
    }
    None
}

/// The first number inside a compound value, sign included.
fn first_number(span: &str) -> Option<String> {
    let bytes = span.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = if index > 0 && bytes[index - 1] == b'-' { index - 1 } else { index };
            let mut end = index;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return Some(span[start..end].to_owned());
        }
        index += 1;
    }
    None
}

/// The first identifier inside a compound value.
fn first_identifier(span: &str) -> Option<String> {
    let bytes = span.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_alphabetic() || bytes[index] == b'_' {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            return Some(span[start..index].to_owned());
        }
        index += 1;
    }
    None
}

/// The proposal's encoding rendered in canonical RON — the form the report
/// prints and the approval writes.
fn encoding_ron(encoding: &Encoding) -> Result<String, String> {
    match encoding {
        Encoding::Ability(ability) => lorcana_cards::format::to_canonical_ron(ability),
        Encoding::Effect(effect) => lorcana_cards::format::to_canonical_ron(effect),
    }
}

/// The report's `(none)` placeholder for an empty list.
fn join_or_none(items: &[String], separator: &str) -> String {
    if items.is_empty() {
        "(none)".to_owned()
    } else {
        items.join(separator)
    }
}

/// The oracle equality: semantic equality after canonical form. The
/// committed corpus spells identical semantics two ways — a one-shot
/// selection as an inline `Select` target or as a `Select` + binding pair,
/// and the ability's own card as `Source` or `ThisCard` — so both sides are
/// normalized (inline selections expanded, bindings renamed positionally,
/// the self-reference unified) before comparison. Printed text still must
/// agree after whitespace collapse.
#[cfg(test)]
fn oracle_equal(produced: &AbilityExpr, committed: &AbilityExpr) -> bool {
    let normalize = |ability: &AbilityExpr| match ability {
        AbilityExpr::Triggered(triggered) => {
            let mut copy = triggered.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            copy.effect = canonical_effect(copy.effect.clone());
            AbilityExpr::Triggered(copy)
        }
        AbilityExpr::Static(static_ability) => {
            let mut copy = static_ability.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            unify_static_name_modes(&mut copy);
            AbilityExpr::Static(copy)
        }
        AbilityExpr::Activated(activated) => {
            let mut copy = activated.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            copy.effect = canonical_effect(copy.effect.clone());
            // The id is local identity, not behavior: the corpus carries
            // legacy derivations (i_m_late vs the from_name rule), so both
            // sides normalize to the name-derived id when the names match.
            if let Some(name) = &copy.name {
                if let Ok(derived) = AbilityId::from_name(name) {
                    copy.id = derived;
                }
            }
            AbilityExpr::Activated(copy)
        }
        other => other.clone(),
    };
    normalize(produced) == normalize(committed)
}

/// The name-match modes the committed corpus spells two ways: "your
/// characters named X" statics encode the name filter as `PrintedName`
/// (hera-queen-of-the-gods) and as `AnyName` (jetsam-ursulas-baby). No
/// committed card carries `also_named` entries, so both spell the same
/// effective filter over the current corpus; both sides normalize to
/// `PrintedName`, which the templates emit. Static conditions and targets
/// are the only carriers — a triggered selection's name filter keeps its
/// committed mode.
#[cfg(test)]
fn unify_static_name_modes(ability: &mut StaticAbility) {
    let rename_query = |query: &mut CardQuery| {
        if let Some(name) = &mut query.name {
            name.mode = NameMatchMode::PrintedName;
        }
    };
    let rename_target = |target: &mut StaticTarget| {
        if let StaticTarget::Query(query) = target {
            rename_query(query.as_mut());
        }
    };
    if let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = &mut ability.condition {
        rename_query(query.as_mut());
    }
    match &mut ability.modifier {
        StaticModifier::Characteristic { target, .. }
        | StaticModifier::GrantKeyword { target, .. }
        | StaticModifier::GrantKeywords { target, .. }
        | StaticModifier::GrantAbility { target, .. }
        | StaticModifier::Prevent { target, .. }
        | StaticModifier::GrantPermission { target, .. }
        | StaticModifier::SingingCost { target, .. } => rename_target(target),
        StaticModifier::PreventChallenge { challenger, protected } => {
            rename_query(challenger.as_mut());
            rename_target(protected);
        }
        StaticModifier::PaymentReduction { amount, .. } => {
            if let ValueExpr::Count(source) = amount.as_mut() {
                if let CountSource::Query(query) = source.as_mut() {
                    rename_query(query.as_mut());
                }
            }
        }
        _ => {}
    }
}

/// The canonical effect form the oracle compares: inline selections
/// expanded into `Select` + binding pairs with positional names, and the
/// ability's own card referenced as `ThisCard` throughout.
#[cfg(test)]
fn canonical_effect(effect: EffectExpr) -> EffectExpr {
    let mut renames: BTreeMap<String, String> = BTreeMap::new();
    let mut counter = 0usize;
    let steps = canonical_step(effect, &mut renames, &mut counter);
    let _ = &renames;
    match steps.as_slice() {
        [one] => one.clone(),
        _ => EffectExpr::Sequence(steps),
    }
}

/// Canonicalizes one effect into zero or more steps: an inline selection
/// becomes a `Select` step plus a bound effect; container effects recurse.
#[cfg(test)]
#[allow(clippy::too_many_lines)] // one expansion arm per effect family
fn canonical_step(
    effect: EffectExpr,
    renames: &mut BTreeMap<String, String>,
    counter: &mut usize,
) -> Vec<EffectExpr> {
    let _ = renames; // the rename map fills as Select steps pass
    match effect {
        EffectExpr::Sequence(steps) => vec![EffectExpr::Sequence(
            steps.into_iter().flat_map(|step| canonical_step(step, renames, counter)).collect(),
        )],
        EffectExpr::Optional { effect: inner, bind_outcome } => {
            let steps = canonical_step(*inner, renames, counter).into_iter().collect::<Vec<_>>();
            let effect = match steps.as_slice() {
                [one] => one.clone(),
                _ => EffectExpr::Sequence(steps),
            };
            vec![EffectExpr::Optional { effect: Box::new(effect), bind_outcome }]
        }
        EffectExpr::Select { selection, bind } => {
            let canonical = next_binding(counter);
            renames.insert(bind.as_str().to_owned(), canonical.clone());
            let _ = renames;
            vec![EffectExpr::Select { selection, bind: BindingId::new(&canonical).unwrap() }]
        }
        other => {
            let rewritten = rewrite_shallow(other, renames);
            expand_inline_target(rewritten, renames, counter)
        }
    }
}

#[cfg(test)]
fn next_binding(counter: &mut usize) -> String {
    let name = if *counter == 0 { "chosen".to_owned() } else { format!("chosen_{}", *counter + 1) };
    *counter += 1;
    name
}

/// Splits an effect carrying an inline selection into the committed
/// binding pair shape, using the next positional binding name.
#[cfg(test)]
#[allow(clippy::too_many_lines)] // one expansion arm per effect family
fn expand_inline_target(
    effect: EffectExpr,
    _renames: &mut BTreeMap<String, String>,
    counter: &mut usize,
) -> Vec<EffectExpr> {
    let inline_selection = |reference: &ObjectRef| match reference {
        ObjectRef::Select(selection) => Some(selection.as_ref().clone()),
        _ => None,
    };
    match effect {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::ApplyModifier {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        characteristic,
                        amount,
                        operation,
                        duration,
                        unless,
                    },
                ];
            }
            vec![EffectExpr::ApplyModifier {
                target,
                characteristic,
                amount,
                operation,
                duration,
                unless,
            }]
        }
        EffectExpr::DealDamage { target, amount, source, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::DealDamage {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        amount,
                        source,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::DealDamage { target, amount, source, bind }]
        }
        EffectExpr::RemoveDamage { target, amount, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::RemoveDamage {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        amount,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::RemoveDamage { target, amount, bind }]
        }
        EffectExpr::Banish { target, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::Banish {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::Banish { target, bind }]
        }
        EffectExpr::Exert { target, bind } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::Exert {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::Exert { target, bind }]
        }
        EffectExpr::Ready { target } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::Ready {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                    },
                ];
            }
            vec![EffectExpr::Ready { target }]
        }
        EffectExpr::GrantKeyword { target, keyword, duration } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::GrantKeyword {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        keyword,
                        duration,
                    },
                ];
            }
            vec![EffectExpr::GrantKeyword { target, keyword, duration }]
        }
        EffectExpr::MoveCards {
            selection,
            destination,
            placement,
            destination_owner,
            enter_exerted,
            bind,
        } => {
            // The corpus spells a selected-card return two ways: an inline
            // `MoveCards` over the selection, and a `Select` step plus a
            // `MoveReferencedCards` bound to it (befuddle). Both move the
            // selected cards, so the canonical form is the pair.
            // A bound query group stays whole: it filters an earlier
            // binding instead of selecting anew.
            if selection.query.group.is_none() {
                let name = next_binding(counter);
                return vec![
                    select_step(*selection.clone(), &name),
                    EffectExpr::MoveReferencedCards {
                        reference: ReferenceExpr::Binding(BindingId::new(&name).unwrap()),
                        expected_zone: None,
                        destination,
                        placement,
                        destination_owner,
                        reveal: false,
                        enter_exerted,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::MoveCards {
                selection,
                destination,
                placement,
                destination_owner,
                enter_exerted,
                bind,
            }]
        }
        other => vec![other],
    }
}

#[cfg(test)]
fn select_step(selection: CardSelection, bind: &str) -> EffectExpr {
    EffectExpr::Select { selection: Box::new(selection), bind: BindingId::new(bind).unwrap() }
}

/// The reference rewrite for one effect: `Source` unifies to `ThisCard`
/// (both spellings of the ability's own card), bound references and bound
/// query groups follow the positional rename.
#[cfg(test)]
fn rewrite_shallow(effect: EffectExpr, renames: &BTreeMap<String, String>) -> EffectExpr {
    let rename_reference = |reference: &ObjectRef| match reference {
        ObjectRef::Source => ObjectRef::ThisCard,
        ObjectRef::Binding(name) => ObjectRef::Binding(
            BindingId::new(renames.get(name.as_str()).unwrap_or(&name.as_str().to_owned()))
                .unwrap(),
        ),
        other => other.clone(),
    };
    match effect {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } => {
            // The two signed-amount spellings are arithmetically identical
            // (adding a negative and subtracting a positive move the value
            // the same way), so the canonical form unifies them.
            let (operation, amount) = unify_signed_amount(operation, amount);
            EffectExpr::ApplyModifier {
                target: rename_reference(&target),
                characteristic,
                amount,
                operation,
                duration,
                unless,
            }
        }
        EffectExpr::DealDamage { target, amount, source, bind } => EffectExpr::DealDamage {
            target: rename_object_target(&target, renames),
            amount,
            source,
            bind,
        },
        EffectExpr::RemoveDamage { target, amount, bind } => EffectExpr::RemoveDamage {
            target: rename_object_target(&target, renames),
            amount,
            bind,
        },
        EffectExpr::Banish { target, bind } => {
            EffectExpr::Banish { target: rename_object_target(&target, renames), bind }
        }
        EffectExpr::Exert { target, bind } => {
            EffectExpr::Exert { target: rename_reference(&target), bind }
        }
        EffectExpr::Ready { target } => EffectExpr::Ready { target: rename_reference(&target) },
        EffectExpr::GrantKeyword { target, keyword, duration } => {
            EffectExpr::GrantKeyword { target: rename_reference(&target), keyword, duration }
        }
        other => other,
    }
}

#[cfg(test)]
fn rename_object_target(target: &ObjectTarget, renames: &BTreeMap<String, String>) -> ObjectTarget {
    match target {
        ObjectTarget::Referenced(reference) => {
            ObjectTarget::Referenced(Box::new(match reference.as_ref() {
                ObjectRef::Source => ObjectRef::ThisCard,
                ObjectRef::Binding(name) => ObjectRef::Binding(
                    BindingId::new(renames.get(name.as_str()).unwrap_or(&name.as_str().to_owned()))
                        .unwrap(),
                ),
                other => other.clone(),
            }))
        }
        ObjectTarget::Select(selection) => ObjectTarget::Select(selection.clone()),
    }
}

/// The canonical signed amount: `Add` with a negative value and `Subtract`
/// with the positive magnitude are the same modifier, so both spell as
/// `Subtract` of a positive amount.
#[cfg(test)]
fn unify_signed_amount(
    operation: ModifierOperation,
    amount: ValueTiming,
) -> (ModifierOperation, ValueTiming) {
    let ValueTiming::Resolved(value) = &amount else { return (operation, amount) };
    let ValueExpr::Fixed(fixed) = value.as_ref() else { return (operation, amount) };
    match (operation, *fixed) {
        (ModifierOperation::Add, negative) if negative < 0 => (
            ModifierOperation::Subtract,
            ValueTiming::Resolved(Box::new(ValueExpr::Fixed(-negative))),
        ),
        (ModifierOperation::Subtract, negative) if negative < 0 => {
            (ModifierOperation::Add, ValueTiming::Resolved(Box::new(ValueExpr::Fixed(-negative))))
        }
        _ => (operation, amount),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_cards::coverage::Status;
    use lorcana_core::expression::UnencodedAbilityKind;
    use std::collections::BTreeSet;

    fn real_cards_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    /// Definition id → the set numbers that print it, from the per-set
    /// printings files paired with their manifests.
    fn set_membership(cards_dir: &Path) -> BTreeMap<String, BTreeSet<u16>> {
        let (_, manifests, printings_files) = crate::load_corpus(cards_dir).expect("corpus");
        let set_by_stem: BTreeMap<String, u16> = manifests
            .iter()
            .filter_map(|(path, manifest)| {
                let stem = path.file_stem()?.to_string_lossy().to_string();
                Some((stem, manifest.number.get()))
            })
            .collect();
        let mut membership: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
        for (path, printings) in &printings_files {
            let stem = path.file_stem().expect("printings stem").to_string_lossy().to_string();
            // The printings file's stem is its manifest's stem plus
            // "-printings"; the manifest carries the set number.
            let Some(set) = set_by_stem.get(stem.strip_suffix("-printings").unwrap_or(&stem))
            else {
                continue;
            };
            for printing in &printings.printings {
                membership.entry(printing.definition.to_string()).or_default().insert(*set);
            }
        }
        membership
    }

    /// The unencoded kind a committed ability maps back to.
    fn demoted_kind(ability: &AbilityExpr) -> Option<UnencodedAbilityKind> {
        match ability {
            AbilityExpr::Triggered(_) => Some(UnencodedAbilityKind::Triggered),
            AbilityExpr::Static(_) => Some(UnencodedAbilityKind::Static),
            AbilityExpr::Activated(_) => Some(UnencodedAbilityKind::Activated),
            AbilityExpr::Replacement(_) => Some(UnencodedAbilityKind::Replacement),
            AbilityExpr::Unencoded { .. } => None,
        }
    }

    /// The parse oracle: whenever the grammar claims a match on a committed
    /// ability or action effect in any configured set, the produced encoding
    /// must equal the hand encoding. A mismatch names the card and both
    /// shapes.
    #[test]
    fn the_parse_oracle_reproduces_the_committed_encodings() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let mut failures = Vec::new();
        let mut checked = 0usize;
        for definition in registry.definitions() {
            for ability in &definition.abilities {
                let Some(kind) = demoted_kind(ability) else { continue };
                let text = ability_text(ability);
                let Some(text) = text else { continue };
                let Some(name) = ability_name(ability) else { continue };
                let Some(produced) = crate::draft_templates::exact_ability(name, kind, text) else {
                    continue;
                };
                checked += 1;
                if !oracle_equal(&produced, ability) {
                    failures.push(format!(
                        "{} / {name}\n  template: {produced:?}\n  committed: {ability:?}",
                        definition.id
                    ));
                }
            }
            // An action's printed line survives encoding on the definition,
            // so the oracle re-parses it against the committed effects. A
            // placeholder effect has no committed encoding to equal yet and
            // skips, as does a printed line the grammar does not cover.
            let encoded = !definition.effects.is_empty()
                && definition
                    .effects
                    .iter()
                    .all(|effect| !matches!(effect, EffectExpr::Unencoded { .. }));
            if !encoded || definition.text.trim().is_empty() {
                continue;
            }
            let Some(produced) = crate::draft_templates::exact_effect(&definition.text) else {
                continue;
            };
            checked += 1;
            let committed = match definition.effects.as_slice() {
                [one] => one.clone(),
                many => EffectExpr::Sequence(many.to_vec()),
            };
            if canonical_effect(produced.clone()) != canonical_effect(committed.clone()) {
                failures.push(format!(
                    "{} (effect)\n  template: {produced:?}\n  committed: {committed:?}",
                    definition.id
                ));
            }
        }
        assert!(checked >= 50, "oracle ran against only {checked} shapes; corpus changed?");
        assert!(
            failures.is_empty(),
            "{} grammar encoding(s) differ from the committed hand encoding:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// Task 2.1's Set 3 clause: the encoded Set 3 locations re-derive
    /// unchanged. The generic oracle enforces "claimed ⇒ equal" and skips an
    /// unclaimed committed shape silently, so these five while-here
    /// precedents get a two-way pin: the extended grammar must still claim
    /// each wording, and its encoding must equal the committed hand encoding.
    #[test]
    fn the_set_three_location_precedents_rederive_unchanged() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        for (card_id, name) in [
            // "Characters gain Evasive while here." — the single-keyword
            // grant the keyword chain emits as `GrantKeyword`.
            ("rls-legacy-solar-galleon", "THIS IS OUR SHIP"),
            // "Characters gain Rush while here." — same shape, reminder
            // parenthetical included.
            ("jolly-roger-hooks-ship", "LOOK ALIVE, YOU SWABS!"),
            // "Characters get +1 {L} while here." — the while-here stat
            // modifier over the source-scoped query.
            ("the-sorcerers-tower-wondrous-workspace", "MAGICAL POWER"),
            // "Characters can't be challenged while here." — the while-here
            // challenge prevention; the committed `AnyCharacter` challenger
            // deserializes to the query the template emits.
            ("tianas-palace-jazz-restaurant", "NIGHT OUT"),
            // "Characters gain Resist +1 while here." — the valued keyword
            // grant.
            ("mauis-place-of-exile-hidden-island", "ISOLATED"),
        ] {
            let definition = registry
                .definitions()
                .find(|definition| definition.id.to_string() == card_id)
                .unwrap_or_else(|| panic!("{card_id} is in the catalog"));
            let committed = definition
                .abilities
                .iter()
                .find(|ability| ability_name(ability) == Some(name))
                .unwrap_or_else(|| panic!("{card_id} / {name} is committed"));
            let text = ability_text(committed).expect("printed text");
            let kind = demoted_kind(committed).expect("demotable kind");
            let produced = crate::draft_templates::exact_ability(name, kind, text).unwrap_or_else(|| {
                panic!("{card_id} / {name}: the grammar no longer claims this committed location shape")
            });
            assert!(
                oracle_equal(&produced, committed),
                "{card_id} / {name} re-derives differently:\n  template: {produced:?}\n  committed: {committed:?}"
            );
        }
    }

    /// Task 2.1's mode-header precedent: the five mode-header cards task 1.0
    /// committed re-derive unchanged through the new templates. The generic
    /// oracle enforces "claimed ⇒ equal" and skips an unclaimed committed
    /// shape silently, so these five get a two-way pin: the grammar must
    /// still claim each wording, and its encoding must equal the committed
    /// hand encoding.
    #[test]
    fn the_mode_header_precedents_rederive_unchanged() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        for (card_id, name) in [
            // "{E}, 2 {I} — Choose one: • Chosen character gains Evasive ..."
            // — the chosen-keyword and chosen-stat modes under one choice.
            ("mauis-fish-hook", "SHAPESHIFT"),
            // "When you play this character and whenever he banishes another
            // character in a challenge during your turn, you may choose one:
            // ..." — the pronoun challenge-banish trigger, the turn-scoped
            // condition, and the you-may wrapper.
            ("simba-fighting-prince", "STEP DOWN OR FIGHT"),
            // "At the start of your turn, you may choose one: • This character
            // gets +1 {L} this turn. • This character gains Challenger +2 this
            // turn. ..." — the self-modifier modes, the valued keyword's
            // duration tail included.
            ("camilo-madrigal-prankster", "MANY FORMS"),
            // "2 {I}, Banish this item — Choose one: ..." — the
            // source-banishment cost and the anaphoric quest ban.
            ("the-plank", "WALK!"),
        ] {
            let definition = registry
                .definitions()
                .find(|definition| definition.id.to_string() == card_id)
                .unwrap_or_else(|| panic!("{card_id} is in the catalog"));
            let committed = definition
                .abilities
                .iter()
                .find(|ability| ability_name(ability) == Some(name))
                .unwrap_or_else(|| panic!("{card_id} / {name} is committed"));
            let text = ability_text(committed).expect("printed text");
            let kind = demoted_kind(committed).expect("demotable kind");
            let produced = crate::draft_templates::exact_ability(name, kind, text).unwrap_or_else(|| {
                panic!("{card_id} / {name}: the grammar no longer claims this committed mode header")
            });
            assert!(
                oracle_equal(&produced, committed),
                "{card_id} / {name} re-derives differently:\n  template: {produced:?}\n  committed: {committed:?}"
            );
        }
        // make-the-potion is an action: the printed line lives on the
        // definition and the committed effect is its only entry, so the pin
        // re-parses the definition text against the committed effects.
        let definition = registry
            .definitions()
            .find(|definition| definition.id.to_string() == "make-the-potion")
            .unwrap_or_else(|| panic!("make-the-potion is in the catalog"));
        let produced =
            crate::draft_templates::exact_effect(&definition.text).unwrap_or_else(|| {
                panic!("make-the-potion: the grammar no longer claims this committed mode header")
            });
        let committed = match definition.effects.as_slice() {
            [one] => one.clone(),
            many => EffectExpr::Sequence(many.to_vec()),
        };
        assert_eq!(
            canonical_effect(produced.clone()),
            canonical_effect(committed.clone()),
            "make-the-potion re-derives differently:\n  template: {produced:?}\n  committed: {committed:?}"
        );
    }

    /// Task 1.2's charge pin: the committed double valued-keyword grant
    /// re-derives unchanged. The generic oracle enforces "claimed ⇒ equal"
    /// and skips an unclaimed committed shape silently, so this one gets a
    /// two-way pin like the location precedents: the grammar must still
    /// claim the wording, and its encoding must equal the committed hand
    /// encoding. Charge is an action: the printed line lives on the
    /// definition and the committed effect is its only entry, so the pin
    /// re-parses the definition text against the committed effects.
    #[test]
    fn the_charge_double_grant_rederives_unchanged() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let definition = registry
            .definitions()
            .find(|definition| definition.id.to_string() == "charge")
            .unwrap_or_else(|| panic!("charge is in the catalog"));
        let produced =
            crate::draft_templates::exact_effect(&definition.text).unwrap_or_else(|| {
                panic!("charge: the grammar no longer claims this committed double grant")
            });
        let committed = match definition.effects.as_slice() {
            [one] => one.clone(),
            many => EffectExpr::Sequence(many.to_vec()),
        };
        assert_eq!(
            canonical_effect(produced.clone()),
            canonical_effect(committed.clone()),
            "charge re-derives differently:\n  template: {produced:?}\n  committed: {committed:?}"
        );
    }

    /// Task 2.1's location-family pin: the three committed while-here
    /// triggered abilities render through the `EventAtLocation` arm and
    /// re-parse to the committed encoding — the round-trip gate counts the
    /// location family covered like any other covered shape.
    #[test]
    fn the_location_family_round_trips_through_the_renderer() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        for (card_id, name) in [
            // the-bayou: quests while here + the optional draw-then-discard.
            ("the-bayou-mysterious-swamp", "SHOW ME THE WAY"),
            // motunui: banished while here + the inkwell move.
            ("motunui-island-paradise", "REINCARNATION"),
            // kuzco's palace: challenged-and-banished while here + the
            // banisher retarget.
            ("kuzcos-palace-home-of-the-emperor", "CITY WALLS"),
        ] {
            let definition = registry
                .definitions()
                .find(|definition| definition.id.to_string() == card_id)
                .unwrap_or_else(|| panic!("{card_id} is in the catalog"));
            let committed = definition
                .abilities
                .iter()
                .find(|ability| ability_name(ability) == Some(name))
                .unwrap_or_else(|| panic!("{card_id} / {name} is committed"));
            let rendered = crate::grammar_render::render_ability(committed)
                .unwrap_or_else(|error| panic!("{card_id} / {name} must render: {error}"));
            let normalized = crate::grammar_render::normalize_text(&rendered);
            let kind = demoted_kind(committed).expect("demotable kind");
            let reparsed = crate::draft_templates::exact_ability(name, kind, &normalized)
                .unwrap_or_else(|| {
                    panic!("{card_id} / {name}: rendered text does not re-parse: {rendered}")
                });
            let reparsed = with_stored_text(reparsed, committed.text().unwrap_or_default());
            assert!(
                oracle_equal(&reparsed, committed),
                "{card_id} / {name} round-trips differently:\n  rendered: {rendered}\n  roundtrip: {reparsed:?}\n  committed: {committed:?}"
            );
        }
    }

    /// Task 3.1's Sets 1/2 side: the committed natural-language modals —
    /// "banish her or return...", "either 2 cards or 1 action card", "Put
    /// it on either the top or the bottom ..." — have no header-form
    /// precedent, and the grammar synthesizes no `or`/`either` choice, so
    /// they stay unclaimed. The generic oracle enforces "claimed ⇒ equal"
    /// only; this pin makes the unclaimed side explicit, so a future
    /// synthesis must face these encodings head-on.
    #[test]
    fn the_natural_language_modals_stay_unclaimed() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        for (card_id, name) in [
            // "banish her or return another chosen character of yours ..."
            ("madam-mim-fox", "CHASING THE RABBIT"),
            ("madam-mim-purple-dragon", "I WIN, I WIN!"),
            ("madam-mim-snake", "JUST YOU WAIT"),
            // "each opponent chooses and discards either 2 cards or 1 action card"
            ("lucifer-cunning-cat", "MOUSE CATCHER"),
            // "look at the top card ... Put it on either the top or the bottom ..."
            ("yzma-alchemist", "YOU'RE EXCUSED"),
            ("merlin-squirrel", "LOOK BEFORE YOU LEAP"),
        ] {
            let definition = registry
                .definitions()
                .find(|definition| definition.id.to_string() == card_id)
                .unwrap_or_else(|| panic!("{card_id} is in the catalog"));
            let ability = definition
                .abilities
                .iter()
                .find(|ability| ability_name(ability) == Some(name))
                .unwrap_or_else(|| panic!("{card_id} / {name} is committed"));
            let text = ability_text(ability).expect("printed text");
            let kind = demoted_kind(ability).expect("demotable kind");
            assert!(
                crate::draft_templates::exact_ability(name, kind, text).is_none(),
                "{card_id} / {name}: the grammar claims a natural-language modal \
                 it has no precedent to pin"
            );
        }
    }

    fn ability_text(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.text.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.text.as_deref(),
            AbilityExpr::Activated(activated) => activated.text.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.text.as_deref(),
            AbilityExpr::Unencoded { text, .. } => Some(text),
        }
    }

    fn ability_name(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.name.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.name.as_deref(),
            AbilityExpr::Activated(activated) => activated.name.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.name.as_deref(),
            AbilityExpr::Unencoded { name, .. } => Some(name),
        }
    }

    /// The grammar round-trip: every committed ability (and action effect)
    /// the renderer covers must re-parse to the same typed encoding. The
    /// printed text is display data and is carried through unchanged; the
    /// semantic comparison is the oracle's canonical form.
    #[test]
    fn rendered_shapes_round_trip_to_the_committed_encoding() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let mut covered = 0usize;
        let mut failures = Vec::new();
        for definition in registry.definitions() {
            for ability in &definition.abilities {
                let Some(kind) = demoted_kind(ability) else { continue };
                let Some(name) = ability_name(ability) else { continue };
                let Ok(rendered) = crate::grammar_render::render_ability(ability) else {
                    // Outside the grammar's covered subset: skipped, never
                    // paraphrased.
                    continue;
                };
                covered += 1;
                // The full pipeline: render, normalize, parse.
                let normalized = crate::grammar_render::normalize_text(&rendered);
                let Some(reparsed) = crate::draft_templates::exact_ability(name, kind, &normalized)
                else {
                    failures.push(format!(
                        "{} / {name}: rendered text does not re-parse: {rendered}",
                        definition.id
                    ));
                    continue;
                };
                // Rendering produces canonical phrasing; the printed line is
                // display data and is carried through unchanged.
                let reparsed = with_stored_text(reparsed, ability.text().unwrap_or_default());
                if !oracle_equal(&reparsed, ability) {
                    failures.push(format!(
                        "{} / {name}\n  rendered:  {rendered}\n  roundtrip: {reparsed:?}\n  committed: {ability:?}",
                        definition.id
                    ));
                }
            }
            for effect in &definition.effects {
                let Ok(rendered) = crate::grammar_render::render_effect_expr(effect) else {
                    continue;
                };
                covered += 1;
                let Some(reparsed) = crate::draft_templates::exact_effect(&rendered) else {
                    failures.push(format!(
                        "{} (effect): rendered text does not re-parse: {rendered}",
                        definition.id
                    ));
                    continue;
                };
                if canonical_effect(reparsed.clone()) != canonical_effect(effect.clone()) {
                    failures.push(format!(
                        "{} (effect)\n  rendered:  {rendered}\n  roundtrip: {reparsed:?}\n  committed: {effect:?}",
                        definition.id
                    ));
                }
            }
        }
        assert!(covered >= 100, "round-trip covered only {covered} shapes; the grammar shrank?");
        assert!(
            failures.is_empty(),
            "{} rendered shape(s) do not round-trip:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// The re-parsed ability with the committed printed text restored.
    fn with_stored_text(mut ability: AbilityExpr, text: &str) -> AbilityExpr {
        let stored = (!text.is_empty()).then(|| text.to_owned());
        match &mut ability {
            AbilityExpr::Triggered(triggered) => triggered.text = stored,
            AbilityExpr::Static(static_ability) => static_ability.text = stored,
            AbilityExpr::Activated(activated) => activated.text = stored,
            AbilityExpr::Replacement(replacement) => replacement.text = stored,
            AbilityExpr::Unencoded { .. } => {}
        }
        ability
    }

    /// Copies the committed cards tree into a temporary directory.
    fn copy_cards(cards_dir: &Path, destination: &Path) {
        for entry in std::fs::read_dir(cards_dir).expect("cards dir") {
            let entry = entry.expect("cards dir entry");
            let target = destination.join(entry.file_name());
            if entry.path().is_dir() {
                std::fs::create_dir_all(&target).expect("copy dir");
                copy_cards(&entry.path(), &target);
            } else if entry.path().extension().is_some_and(|ext| ext == "ron") {
                std::fs::copy(entry.path(), &target).expect("copy file");
            }
        }
    }

    /// Rewrites one card's abilities as placeholders in the copy, the input
    /// shape `import-set` produces before encoding.
    fn demote_abilities(destination: &Path, definition: &CardDefinition) {
        let abilities: Vec<AbilityExpr> = definition
            .abilities
            .iter()
            .map(|ability| AbilityExpr::Unencoded {
                name: ability_name(ability).unwrap_or_default().to_owned(),
                kind: demoted_kind(ability).expect("demotable kind"),
                text: ability_text(ability).unwrap_or_default().to_owned(),
            })
            .collect();
        let path = destination.join(format!("{}.ron", definition.id));
        let mut file = lorcana_cards::loader::load_card_file(&path).expect("card file");
        file.definition.abilities = abilities;
        let rendered = lorcana_cards::format::to_canonical_ron(&file).expect("render");
        std::fs::write(&path, rendered).expect("write demoted card");
    }

    fn temp_cards_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lorcana-draft-apply-{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp cards dir");
        dir
    }

    /// Spec scenario: applied template equals hand encoding. A committed
    /// set 1 card is demoted to placeholders in a copy, `apply_card` runs,
    /// and the reloaded card must equal the committed one; its coverage
    /// entry moves to `Encoded`.
    #[test]
    fn applied_template_equals_the_hand_encoding_on_a_copy() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        // The first set 1 card, in id order, whose every ability the
        // templates reproduce exactly.
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return false;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_some()
                    })
            })
            .unwrap_or_else(|| panic!("no fully templated set 1 card"));
        let committed_abilities = target.abilities.clone();
        let destination = temp_cards_dir("e2e");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        let id = target.id.to_string();
        let Applied::Written(names) = apply_card(&destination, &id).expect("apply") else {
            panic!("apply wrote nothing for {id}");
        };
        assert_eq!(names.len(), committed_abilities.len());
        let (reloaded, _) = crate::load_catalog(&destination).expect("reloaded catalog");
        let reloaded_definition = reloaded.definition(&target.id).expect("reloaded definition");
        assert_eq!(reloaded_definition.abilities.len(), committed_abilities.len());
        for (produced, committed) in reloaded_definition.abilities.iter().zip(&committed_abilities)
        {
            assert!(oracle_equal(produced, committed), "{id}: {produced:?} != {committed:?}");
        }
        // The coverage entry reflects the encoding: no placeholder remains,
        // so the entry is at least Encoded. A Verified entry stays Verified
        // — only tests move cards forward, never backward.
        let matrix = crate::load_matrix(&coverage_path(&destination, 1)).expect("coverage matrix");
        let entry = matrix.entries.iter().find(|entry| entry.id == id).expect("coverage entry");
        assert_ne!(entry.status, Status::Pending);
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// Spec scenario: unmatched wording is untouched. A card whose wording
    /// matches no template keeps its placeholders and its file bytes.
    #[test]
    fn unmatched_wording_is_untouched() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return true;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_none()
                    })
            })
            .unwrap_or_else(|| panic!("no fully unmatched set 1 card"));
        let destination = temp_cards_dir("unmatched");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        let path = destination.join(format!("{}.ron", target.id));
        let before = std::fs::read_to_string(&path).expect("read before");
        let id = target.id.to_string();
        assert!(matches!(apply_card(&destination, &id).expect("apply"), Applied::Nothing));
        let after = std::fs::read_to_string(&path).expect("read after");
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// The set report runs read-only over the committed set-3 matrix and
    /// prints the matched/applied/manual shares.
    #[test]
    fn report_set_prints_the_template_shares_for_set_three() {
        let cards_dir = real_cards_dir();
        // report_set writes nothing: assert it succeeds over the committed
        // tree and that the tree is unchanged afterwards.
        let before = hash_tree(&cards_dir);
        let exit = report_set(&cards_dir, 3).expect("report");
        assert_eq!(exit, 0);
        assert_eq!(before, hash_tree(&cards_dir), "report mode wrote nothing");
    }

    /// Walks the cards tree, hashing every `.ron` file, so a report run's
    /// write-nothing guarantee is checkable.
    fn walk_ron_hashes(dir: &Path, hashes: &mut BTreeSet<(PathBuf, u64)>) {
        for entry in std::fs::read_dir(dir).expect("cards tree").flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_ron_hashes(&path, hashes);
            } else if path.extension().is_some_and(|ext| ext == "ron") {
                let bytes = std::fs::read(&path).expect("read");
                let hash: u64 = bytes.iter().map(|byte| u64::from(*byte)).sum();
                hashes.insert((path, hash));
            }
        }
    }

    /// Hashes every `.ron` file under the cards tree.
    fn hash_tree(cards_dir: &Path) -> BTreeSet<(PathBuf, u64)> {
        let mut hashes = BTreeSet::new();
        walk_ron_hashes(cards_dir, &mut hashes);
        hashes
    }

    /// Set-wide apply writes every fully matched card, flips their coverage
    /// entries, and the written catalog still loads.
    #[test]
    fn apply_set_writes_flips_and_leaves_a_loadable_catalog() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        // The first set-1 card, in id order, whose every ability the
        // templates reproduce exactly.
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return false;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_some()
                    })
            })
            .expect("a fully templated set-1 card");
        let committed_abilities = target.abilities.clone();

        let destination = temp_cards_dir("apply-set");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        // The demoted card's entry reads Verified in the committed matrix;
        // demotion means the copy's entry is Pending again.
        let matrix_path = coverage_path(&destination, 1);
        let matrix_text = std::fs::read_to_string(&matrix_path).expect("matrix text");
        let flipped_matrix = {
            let mut current: Option<String> = None;
            let mut lines = Vec::new();
            for line in matrix_text.lines() {
                let mut line = line.to_owned();
                if let Some(rest) = line.trim_start().strip_prefix("id: ") {
                    let name = rest.trim().trim_end_matches(',').trim_matches('"');
                    current = (name == target.id.as_str()).then(|| target.id.to_string());
                } else if line.trim_start().starts_with("status: Verified") && current.is_some() {
                    line = line.replacen("Verified", "Pending", 1);
                }
                lines.push(line);
            }
            lines.join("\n") + "\n"
        };
        std::fs::write(&matrix_path, flipped_matrix).expect("write Pending matrix");
        apply_set(&destination, 1).expect("apply set");

        let (reloaded, _) = crate::load_catalog(&destination).expect("written catalog loads");
        let reloaded_definition = reloaded.definition(&target.id).expect("reloaded definition");
        assert_eq!(reloaded_definition.abilities.len(), committed_abilities.len());
        for (produced, committed) in reloaded_definition.abilities.iter().zip(&committed_abilities)
        {
            assert!(oracle_equal(produced, committed), "{produced:?} != {committed:?}");
        }
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// A coverage matrix that is not in the canonical layout makes the flip
    /// loud instead of silently keeping stale statuses.
    #[test]
    fn flip_coverage_errors_when_the_matrix_parse_matches_nothing() {
        let cards_dir = real_cards_dir();
        let destination = temp_cards_dir("flip-loud");
        copy_cards(&cards_dir, &destination);
        // Rewrite set 1's matrix without the canonical `id:`/`status:` line
        // shape: the flip cannot match and must refuse.
        let path = coverage_path(&destination, 1);
        let text = std::fs::read_to_string(&path).expect("matrix text");
        let mangled = text
            .replace("status: Verified,", "status: verified,")
            .replace("status: Encoded,", "status: encoded,");
        std::fs::write(&path, mangled).expect("write mangled matrix");
        let error = flip_coverage(&destination, &["some-card".to_owned()])
            .expect_err("the flip must refuse");
        assert!(error.contains("coverage flip matched"), "{error}");
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// The command surface: dispatch, argument validation, and the apply
    /// paths against a copied catalog.
    #[test]
    fn command_dispatches_and_validates_arguments() {
        let cards_dir = real_cards_dir();
        let args =
            |items: &[&str]| items.iter().map(|item| (*item).to_string()).collect::<Vec<String>>();
        // No arguments at all is an error.
        assert!(command(&cards_dir, &args(&[])).is_err());
        // Both an id and a set is an error.
        assert!(command(&cards_dir, &args(&["some-id", "--set", "3"])).is_err());
        // Unknown id in report mode errors on the catalog id parse.
        assert!(command(&cards_dir, &args(&["not-an-id"])).is_err());
        // Report mode over set 3 succeeds.
        assert_eq!(
            command(&cards_dir, &args(&["--set", "3"])).expect("report"),
            0,
            "report exits zero"
        );
    }

    /// Percent arithmetic: zero whole avoids the division, whole part gives
    /// the rounded share.
    #[test]
    fn percent_handles_empty_and_populated_wholes() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(1, 4), 25);
        assert_eq!(percent(3, 4), 75);
        assert_eq!(percent(4, 4), 100);
    }

    // -------------------------------------------------------------------
    // The assisted tier: --propose (task 1.4) and --approve (task 2.2).
    // -------------------------------------------------------------------

    /// Finds one proposal by card id, panicking with the card id when absent.
    fn proposal_for<'a>(derivation: &'a Derivation, card: &str) -> &'a Proposal {
        derivation
            .proposals
            .iter()
            .find(|proposal| proposal.card == card)
            .unwrap_or_else(|| panic!("{card} proposed"))
    }

    /// Renders a derivation to comparable lines, for the determinism check.
    fn render_derivation(derivation: &Derivation) -> Vec<String> {
        let mut lines = vec![format!("skipped={}", derivation.skipped)];
        lines.extend(derivation.proposals.iter().map(|proposal| {
            format!(
                "{}|{}|{}|{:?}|{:?}|{:?}|{}",
                proposal.card,
                proposal.ability.as_deref().unwrap_or("(action effect)"),
                proposal.family,
                proposal.holes,
                proposal.remainder,
                proposal.reminders,
                encoding_ron(&proposal.encoding).expect("render")
            )
        }));
        lines.extend(derivation.refusals.iter().map(|refusal| {
            format!("{}|{}|{}|{}", refusal.card, refusal.ability, refusal.reason, refusal.clause)
        }));
        lines.sort();
        lines
    }

    /// The set-3 near-miss proposals (task 1.4): one per landed family the
    /// committed catalog still exercises — songs-and-actions and activated —
    /// each carrying its family, the filled holes, and the unconsumed
    /// remainder (design D2). The locations family's near-miss
    /// (fang-river-city) graduated to an exact template hit with
    /// extend-draft-templates-locations: the while-here statics, the here
    /// existence conditions, and the while-here triggers compose exactly
    /// now, so it carries no proposal at all.
    #[test]
    fn propose_derives_the_three_set_three_near_misses() {
        let cards_dir = real_cards_dir();
        let derivation = derive_proposals(&cards_dir, None, Some(3)).expect("derive");

        // The locations family graduated: fang's while-here static is an
        // exact-tier match the propose tier skips, never a proposal.
        assert!(
            derivation.proposals.iter().all(|proposal| proposal.card != "fang-river-city"),
            "fang graduated to an exact template hit"
        );

        // Songs-and-actions: the draw quantity, the free-move remainder.
        let way = proposal_for(&derivation, "i-will-find-my-way");
        assert_eq!(way.family, "songs-and-actions");
        assert!(way.ability.is_none());
        assert_eq!(way.holes, vec!["amount: 2".to_owned()]);
        assert!(
            way.remainder.contains(&"They may move to a location for free".to_owned()),
            "{:?}",
            way.remainder
        );
        let roll = proposal_for(&derivation, "the-boss-is-on-a-roll");
        assert_eq!(roll.family, "songs-and-actions");
        assert!(roll.holes.contains(&"count: 5".to_owned()), "{:?}", roll.holes);

        // Activated: the reveal count, the named-card remainder.
        let hat = proposal_for(&derivation, "the-sorcerers-hat");
        assert_eq!(hat.family, "activated");
        assert_eq!(hat.ability.as_deref(), Some("INCREDIBLE ENERGY"));
        assert!(hat.holes.contains(&"count: 1".to_owned()), "{:?}", hat.holes);
        assert!(hat.remainder.contains(&"Name a card".to_owned()), "{:?}", hat.remainder);
    }

    /// Determinism (design D1): the same catalog derives the same report.
    #[test]
    fn propose_is_deterministic() {
        let cards_dir = real_cards_dir();
        let first = derive_proposals(&cards_dir, None, Some(3)).expect("derive");
        let second = derive_proposals(&cards_dir, None, Some(3)).expect("derive again");
        assert_eq!(render_derivation(&first), render_derivation(&second));
    }

    /// Task 1.3: a placeholder no family owns refuses with its reason — never
    /// a proposal (design D4: triage is the sole routing authority).
    #[test]
    fn propose_refuses_unowned_routing() {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("aurelian-gyrosensor"), None).expect("derive");
        assert!(
            derivation.refusals.iter().any(|refusal| {
                refusal.ability == "SEEKING KNOWLEDGE" && refusal.reason.contains("owns no family")
            }),
            "the unowned placeholder refuses with its reason: {:?}",
            derivation.refusals
        );
    }

    /// Task 1.0 of `extend-draft-templates-modal-effects` committed the
    /// mode-header encodings (SHAPESHIFT among them), so the modal refusal
    /// this test used to pin is superseded by oracle precedent: the
    /// committed modal is the shape task 2.1's templates must re-derive.
    /// The remaining mauis placeholder refuses as a static the grammar
    /// cannot compose.
    #[test]
    fn propose_refuses_mauis_remaining_static() {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("mauis-fish-hook"), None).expect("derive");
        assert!(
            derivation.proposals.is_empty(),
            "the free-ability static composes no proposal: {:?}",
            derivation.proposals
        );
        let refusal = derivation
            .refusals
            .iter()
            .find(|refusal| refusal.ability == "IT'S MAUI TIME!")
            .expect("the mauis static refusal");
        assert!(
            refusal.reason.contains("does not compose"),
            "the refusal names the uncomposable static: {refusal:?}"
        );
    }

    /// Task 1.3: a clause the vocabulary cannot compose refuses, naming the
    /// clause it could not compose.
    #[test]
    fn propose_refuses_uncomposed_clause() {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("mr-smee-bumbling-mate"), None).expect("derive");
        let refusal = derivation
            .refusals
            .iter()
            .find(|refusal| refusal.reason.contains("composed no clause"))
            .expect("the no-clause refusal");
        assert!(
            refusal.clause.contains("deal 1 damage to this character"),
            "the refusal names the clause: {:?}",
            refusal.clause
        );
    }

    /// Task 1.2 / design D2: `--propose` writes nothing under `cards/`. The
    /// whole tree is byte-identical before and after; an `--out` inside the
    /// catalog is refused; an `--out` outside writes a parseable artifact.
    #[test]
    fn propose_writes_nothing_and_refuses_out_under_catalog() {
        let cards_dir = real_cards_dir();
        let before = hash_tree(&cards_dir);
        // An artifact under cards/ is refused.
        let inside = cards_dir.join("artifact.ron");
        let error = run_propose(&cards_dir, Some("the-sorcerers-hat"), None, Some(&inside))
            .expect_err("an artifact under cards/ is refused");
        assert!(error.contains("outside the catalog"), "{error}");
        // An artifact outside the catalog writes a parseable proposal.
        let outside = std::env::temp_dir().join("lorcana-propose-artifact-test.ron");
        assert_eq!(
            run_propose(&cards_dir, Some("the-sorcerers-hat"), None, Some(&outside))
                .expect("propose with --out"),
            0
        );
        let text = std::fs::read_to_string(&outside).expect("read artifact");
        let artifact: Artifact = ron::from_str(&text).expect("parse artifact");
        assert_eq!(artifact.proposals.len(), 1);
        assert_eq!(artifact.proposals[0].card, "the-sorcerers-hat");
        let _ = std::fs::remove_file(&outside);
        assert_eq!(hash_tree(&cards_dir), before, "the catalog is untouched");
    }

    /// The CLI argument surface (task 1.2): one write path at a time, `--out`
    /// only with `--propose`, `--approve` rejects `--set`.
    #[test]
    fn draft_argument_surface() {
        let request = parse_draft_args(&["--apply".to_owned()]).expect("apply");
        assert!(request.apply);
        let error = parse_draft_args(&["--apply".to_owned(), "--propose".to_owned()])
            .expect_err("one write path at a time");
        assert!(error.contains("one write path"), "{error}");
        let error = parse_draft_args(&["--out".to_owned(), "x.ron".to_owned()])
            .expect_err("--out requires --propose");
        assert!(error.contains("--propose"), "{error}");
        let request =
            parse_draft_args(&["--propose".to_owned(), "--set".to_owned(), "3".to_owned()])
                .expect("propose set");
        assert!(request.propose);
        assert_eq!(request.set, Some(3));
        let error = parse_draft_args(&[
            "--approve".to_owned(),
            "a.ron".to_owned(),
            "--set".to_owned(),
            "3".to_owned(),
        ])
        .expect_err("approve rejects --set");
        assert!(error.contains("--set"), "{error}");
        let error = parse_draft_args(&["--propose".to_owned(), "--out".to_owned()])
            .expect_err("--out needs a path");
        assert!(error.contains("--out"), "{error}");
    }

    /// The holes digest (task 1.2): the label:value pairs the report prints,
    /// derived from the rendered canonical encoding. The ability's own name
    /// echo never rides the holes.
    #[test]
    fn holes_digest_reads_the_rendered_encoding() {
        let cards_dir = real_cards_dir();
        let derivation = derive_proposals(&cards_dir, None, Some(3)).expect("derive");
        // The hat's activated proposal: the reveal count and the deck owner
        // are the holes; the ability's own name never rides them.
        let hat = proposal_for(&derivation, "the-sorcerers-hat");
        assert!(hat.holes.contains(&"count: 1".to_owned()), "{:?}", hat.holes);
        assert!(hat.holes.contains(&"owner: You".to_owned()), "{:?}", hat.holes);
        assert!(
            !hat.holes.iter().any(|hole| hole.contains("INCREDIBLE ENERGY")),
            "the ability's own echo never rides the holes"
        );
        let way = proposal_for(&derivation, "i-will-find-my-way");
        assert_eq!(way.holes, vec!["amount: 2".to_owned()]);
    }

    /// The assisted-approval scenario: a temp copy of the committed cards,
    /// the hat's derived proposal — the real partial composition `--propose`
    /// emits for it — written as a canonical artifact outside the catalog.
    /// Returns the temp cards dir, the artifact path, and the reviewed
    /// proposal. The write-path tests use [`approvable_setup`] instead: the
    /// partial-composition gate refuses this artifact by design.
    fn approve_setup(label: &str) -> (PathBuf, PathBuf, Proposal) {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("the-sorcerers-hat"), None).expect("derive");
        let proposal = derivation
            .proposals
            .iter()
            .find(|proposal| proposal.ability.as_deref() == Some("INCREDIBLE ENERGY"))
            .expect("the hat's activated ability proposes")
            .clone();
        let temp = temp_cards_dir(label);
        copy_cards(&cards_dir, &temp);
        let artifact_path =
            std::env::temp_dir().join(format!("lorcana-approve-artifact-{label}.ron"));
        let artifact = Artifact { proposals: vec![proposal.clone()] };
        let rendered = lorcana_cards::format::to_canonical_ron(&artifact).expect("render artifact");
        std::fs::write(&artifact_path, rendered).expect("write artifact");
        (temp, artifact_path, proposal)
    }

    /// The write-path scenario's setup: the hat's derived proposal carrying
    /// a reminder-only remainder — the shape the amended spec makes
    /// approvable. No committed proposal is a complete composition today
    /// (every set-3 remainder carries non-reminder clauses), so the tests
    /// hand-build the complete-composition artifact the same way
    /// `approve_refuses_invalid_encoding` hand-builds its invalid one.
    /// Returns the temp cards dir, the artifact path, and the proposal.
    fn approvable_setup(label: &str) -> (PathBuf, PathBuf, Proposal) {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("the-sorcerers-hat"), None).expect("derive");
        let mut proposal = derivation
            .proposals
            .iter()
            .find(|proposal| proposal.ability.as_deref() == Some("INCREDIBLE ENERGY"))
            .expect("the hat's activated ability proposes")
            .clone();
        proposal.remainder = vec!["(the engine generates this reminder)".to_owned()];
        let temp = temp_cards_dir(label);
        copy_cards(&cards_dir, &temp);
        let artifact_path =
            std::env::temp_dir().join(format!("lorcana-approve-artifact-{label}.ron"));
        let artifact = Artifact { proposals: vec![proposal.clone()] };
        let rendered = lorcana_cards::format::to_canonical_ron(&artifact).expect("render artifact");
        std::fs::write(&artifact_path, rendered).expect("write artifact");
        (temp, artifact_path, proposal)
    }

    /// Task 2.2: approve writes the reviewed encoding verbatim on unchanged
    /// text. The written ability's canonical form equals the proposal's; the
    /// coverage entry flips to Encoded (the last placeholder) and is never
    /// Verified.
    #[test]
    fn approve_writes_verbatim_and_never_verifies() {
        let (temp, artifact_path, _proposal) = approvable_setup("verbatim");
        run_approve(&temp, &artifact_path, Some("the-sorcerers-hat"), Some("INCREDIBLE ENERGY"))
            .expect("approve");
        // The written ability carries the reviewed proposal's encoding.
        let artifact_text = std::fs::read_to_string(&artifact_path).expect("read artifact");
        let reviewed: Artifact = ron::from_str(&artifact_text).expect("parse artifact");
        let Encoding::Ability(proposed) = &reviewed.proposals[0].encoding else {
            panic!("ability proposal");
        };
        let (registry, _) = crate::load_catalog(&temp).expect("reload");
        let id: CardDefinitionId = "the-sorcerers-hat".parse().expect("id");
        let definition = registry.definition(&id).expect("definition");
        let written = definition.abilities.first().expect("the encoded ability");
        assert_eq!(
            ability_name(written),
            Some("INCREDIBLE ENERGY"),
            "the encoded ability keeps its name"
        );
        assert_eq!(
            lorcana_cards::format::to_canonical_ron(written).expect("render written"),
            lorcana_cards::format::to_canonical_ron(proposed).expect("render proposal"),
            "the approved write carries the reviewed proposal's encoding"
        );
        // Coverage: the last placeholder was written, so the entry flips to
        // Encoded — never Verified (the write path grants no status).
        let matrix = crate::load_matrix(&coverage_path(&temp, 3)).expect("matrix");
        let entry = matrix
            .entries
            .iter()
            .find(|entry| entry.id == "the-sorcerers-hat")
            .expect("coverage entry");
        assert_eq!(entry.status, Status::Encoded, "the entry flips to Encoded");
        assert_ne!(entry.status, Status::Verified);
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// Task 2.2: a drifted placeholder refuses — the card text changed since
    /// the proposal was derived, so the review no longer matches. Nothing is
    /// written.
    #[test]
    fn approve_refuses_drifted_placeholder() {
        let (temp, artifact_path, _proposal) = approve_setup("drift");
        let card_path = temp.join("the-sorcerers-hat.ron");
        // The placeholder text drifts: a word changed in the printed text.
        let drifted = std::fs::read_to_string(&card_path)
            .expect("read card")
            .replace("Name a card, then", "Name another card, then");
        std::fs::write(&card_path, drifted).expect("write drifted");
        let before = std::fs::read(&card_path).expect("read bytes");
        let error = run_approve(
            &temp,
            &artifact_path,
            Some("the-sorcerers-hat"),
            Some("INCREDIBLE ENERGY"),
        )
        .expect_err("drifted text refuses");
        assert!(error.contains("drifted"), "{error}");
        assert_eq!(std::fs::read(&card_path).expect("read bytes"), before, "nothing written");
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// Task 2.2: an invalid encoding refuses — the artifact's proposal carries
    /// an encoding that does not match the placeholder's kind, so approval
    /// refuses and the card stays Unencoded.
    #[test]
    fn approve_refuses_invalid_encoding() {
        let cards_dir = real_cards_dir();
        let derivation =
            derive_proposals(&cards_dir, Some("the-sorcerers-hat"), None).expect("derive");
        let proposal = derivation
            .proposals
            .iter()
            .find(|proposal| proposal.ability.as_deref() == Some("INCREDIBLE ENERGY"))
            .expect("the hat's activated ability proposes")
            .clone();
        let temp = temp_cards_dir("invalid");
        copy_cards(&cards_dir, &temp);
        let card_path = temp.join("the-sorcerers-hat.ron");
        // Hand-built invalid encoding: an effect encoding for an ability slot.
        let invalid = Artifact {
            proposals: vec![Proposal {
                encoding: Encoding::Effect(EffectExpr::Unencoded {
                    text: proposal.placeholder.clone(),
                }),
                ..proposal.clone()
            }],
        };
        let artifact_path = std::env::temp_dir().join("lorcana-approve-artifact-invalid.ron");
        std::fs::write(
            &artifact_path,
            lorcana_cards::format::to_canonical_ron(&invalid).expect("render artifact"),
        )
        .expect("write artifact");
        let before = std::fs::read(&card_path).expect("read bytes");
        let error = run_approve(
            &temp,
            &artifact_path,
            Some("the-sorcerers-hat"),
            Some("INCREDIBLE ENERGY"),
        )
        .expect_err("invalid encoding refuses");
        assert!(error.contains("does not match the placeholder kind"), "{error}");
        assert_eq!(std::fs::read(&card_path).expect("read bytes"), before, "the card is untouched");
        // The card still carries its placeholder.
        let (registry, _) = crate::load_catalog(&temp).expect("reload");
        let id: CardDefinitionId = "the-sorcerers-hat".parse().expect("id");
        let definition = registry.definition(&id).expect("definition");
        assert!(
            definition
                .abilities
                .iter()
                .any(|ability| matches!(ability, AbilityExpr::Unencoded { .. })),
            "the placeholder remains Unencoded"
        );
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// The partial-composition gate (amended spec): the hat's derived
    /// proposal is a partial composition — its encoding composes only the
    /// reveal, and the naming and put-into-hand clauses ride the remainder
    /// as non-reminder text. Approving it refuses: the diagnostic names the
    /// unconsumed clause, the placeholder stays untouched, and the card
    /// stays Unencoded.
    #[test]
    fn approve_refuses_partial_composition() {
        let (temp, artifact_path, _proposal) = approve_setup("partial");
        let card_path = temp.join("the-sorcerers-hat.ron");
        let before = std::fs::read(&card_path).expect("read bytes");
        let error = run_approve(
            &temp,
            &artifact_path,
            Some("the-sorcerers-hat"),
            Some("INCREDIBLE ENERGY"),
        )
        .expect_err("a non-reminder remainder refuses");
        assert!(
            error.contains("Name a card"),
            "the diagnostic names the unconsumed clause: {error}"
        );
        assert_eq!(std::fs::read(&card_path).expect("read bytes"), before, "nothing written");
        let (registry, _) = crate::load_catalog(&temp).expect("reload");
        let id: CardDefinitionId = "the-sorcerers-hat".parse().expect("id");
        let definition = registry.definition(&id).expect("definition");
        assert!(
            definition
                .abilities
                .iter()
                .any(|ability| matches!(ability, AbilityExpr::Unencoded { .. })),
            "the placeholder remains Unencoded"
        );
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// The partial-composition gate is not over-strict (amended spec): a
    /// proposal whose remainder is reminder-only — parenthetical text the
    /// engine generates from typed data — still writes.
    #[test]
    fn approve_writes_when_the_remainder_is_reminder_only() {
        let (temp, artifact_path, _proposal) = approvable_setup("reminder-only");
        run_approve(&temp, &artifact_path, Some("the-sorcerers-hat"), Some("INCREDIBLE ENERGY"))
            .expect("a reminder-only remainder still writes");
        let (registry, _) = crate::load_catalog(&temp).expect("reload");
        let id: CardDefinitionId = "the-sorcerers-hat".parse().expect("id");
        let definition = registry.definition(&id).expect("definition");
        assert!(
            !definition
                .abilities
                .iter()
                .any(|ability| matches!(ability, AbilityExpr::Unencoded { .. })),
            "the placeholder was written"
        );
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// The re-derivation gate pins the remainder (the artifact's field is
    /// not trusted): an otherwise approvable artifact whose `remainder` was
    /// hand-blanked refuses with the remainder-drift diagnostic — the
    /// re-derived remainder names the clauses the grammar still leaves
    /// unconsumed — and the card bytes stay unchanged.
    #[test]
    fn approve_refuses_a_hand_blankened_remainder() {
        let (temp, artifact_path, mut proposal) = approvable_setup("blanked");
        // Hand-edit the artifact: blank the remainder list.
        proposal.remainder = Vec::new();
        let artifact = Artifact { proposals: vec![proposal] };
        let rendered = lorcana_cards::format::to_canonical_ron(&artifact).expect("render");
        std::fs::write(&artifact_path, rendered).expect("write artifact");
        let card_path = temp.join("the-sorcerers-hat.ron");
        let before = std::fs::read(&card_path).expect("read bytes");
        let error = run_approve(
            &temp,
            &artifact_path,
            Some("the-sorcerers-hat"),
            Some("INCREDIBLE ENERGY"),
        )
        .expect_err("a blanked remainder refuses");
        assert!(error.contains("remainder has drifted"), "{error}");
        assert!(error.contains("the-sorcerers-hat"), "{error}");
        assert!(
            error.contains("Name a card"),
            "the diagnostic names the re-derived remainder: {error}"
        );
        assert_eq!(std::fs::read(&card_path).expect("read bytes"), before, "nothing written");
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// The provenance note (contract D2): when the matrix entry carries no
    /// judgment, the approved write records the assisted-tier note; the entry
    /// is never granted Verified.
    #[test]
    fn approve_records_assisted_interpretation() {
        let (temp, artifact_path, _proposal) = approvable_setup("interpret");
        let matrix_path = coverage_path(&temp, 3);
        let before = crate::load_matrix(&matrix_path).expect("matrix");
        let entry = before
            .entries
            .iter()
            .find(|entry| entry.id == "the-sorcerers-hat")
            .expect("coverage entry");
        assert_eq!(entry.interpretation, None, "the committed entry carries no judgment");
        run_approve(&temp, &artifact_path, Some("the-sorcerers-hat"), Some("INCREDIBLE ENERGY"))
            .expect("approve");
        let after = crate::load_matrix(&matrix_path).expect("matrix");
        let entry = after
            .entries
            .iter()
            .find(|entry| entry.id == "the-sorcerers-hat")
            .expect("coverage entry");
        let interpretation = entry.interpretation.as_deref().expect("the note is recorded");
        assert!(
            interpretation.contains("draft --approve"),
            "the note names the write path: {interpretation}"
        );
        assert!(
            interpretation.contains("(family: activated)"),
            "the note names the family: {interpretation}"
        );
        assert_ne!(entry.status, Status::Verified, "the write path grants no status");
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }

    /// The coverage entry stays Pending when placeholders remain: a card with
    /// two placeholders, one approved, still carries an Unencoded ability, so
    /// the entry is not flipped and is never Verified.
    #[test]
    fn approve_keeps_entry_pending_when_placeholders_remain() {
        let (temp, artifact_path, _proposal) = approvable_setup("pending");
        let card_path = temp.join("the-sorcerers-hat.ron");
        // Add a second placeholder so the card still carries one after the
        // approved write.
        let mut file = lorcana_cards::loader::load_card_file(&card_path).expect("card file");
        file.definition.abilities.push(AbilityExpr::Unencoded {
            name: "SECOND ABILITY".to_owned(),
            kind: UnencodedAbilityKind::Activated,
            text: "a placeholder the proposal does not cover".to_owned(),
        });
        let rendered = lorcana_cards::format::to_canonical_ron(&file).expect("render");
        std::fs::write(&card_path, rendered).expect("write");
        run_approve(&temp, &artifact_path, Some("the-sorcerers-hat"), Some("INCREDIBLE ENERGY"))
            .expect("approve");
        let matrix = crate::load_matrix(&coverage_path(&temp, 3)).expect("matrix");
        let entry =
            matrix.entries.iter().find(|entry| entry.id == "the-sorcerers-hat").expect("entry");
        assert_eq!(entry.status, Status::Pending, "the entry stays Pending");
        assert_ne!(entry.status, Status::Verified);
        let _ = std::fs::remove_dir_all(&temp);
        let _ = std::fs::remove_file(&artifact_path);
    }
}
