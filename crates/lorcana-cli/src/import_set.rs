//! `import-set`: maps a pinned research snapshot to typed definitions and
//! printings, imports them non-destructively, and reports drift and
//! missing abilities.
//!
//! The import writes only unambiguous typed data — identity, names, inks,
//! cost, inkable, kind statistics, classifications, song flag, keywords
//! with values, printings, and `Unencoded` placeholders for every
//! non-keyword ability and action effect. Encoded abilities, effects, and
//! play options are never written: existing files and matrix entries are
//! compared against the snapshot and reported, never modified.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::{CoverageEntry, CoverageMatrix, Family, Status};
use lorcana_cards::format::to_canonical_ron;
use lorcana_cards::loader;
use lorcana_core::expression::{
    AbilityExpr, CostExpr, EffectExpr, Keyword, KeywordKind, ShiftTargetRequirement,
    UnencodedAbilityKind, ValueExpr,
};
use lorcana_core::schema::{
    slug_from_full_name, CardDefinition, CardDefinitionId, CardFile, CardKind, CardName,
    Classification, Ink, InkSet, PrintingEntry, PrintingsFile, Rarity, SchemaVersion,
};

use crate::draft::braced_symbols;
use crate::snapshot::{
    load_snapshot, LorcanaAbility, LorcanaCard, LorcanaSet, LorcastPrinting, Snapshot,
};

/// Runs `import-set --set N [--write] [--check]`.
///
/// # Errors
///
/// Returns an error message when argument parsing fails, the snapshot is
/// missing, tampered, or unmappable, or the committed catalog cannot be
/// read.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut set: Option<u16> = None;
    let mut write = false;
    let mut check = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                set = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--set expects a number, found {value:?}"))?,
                );
            }
            "--write" => write = true,
            "--check" => check = true,
            other => return Err(format!("unknown import-set flag {other:?}")),
        }
        index += 1;
    }
    let set = set.ok_or("import-set requires --set N")?;
    if write && check {
        return Err("--write and --check are mutually exclusive".to_owned());
    }
    let outcome = run(cards_dir, &default_research_dir(), set, write, check)?;
    print!("{}", outcome.report);
    Ok(outcome.exit_code)
}

pub(crate) fn default_research_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("research").join("sets")
}

/// One snapshot card mapped to typed data.
pub(crate) struct ImportedCard {
    id: CardDefinitionId,
    /// The typed definition the import compares against committed data and
    /// writes for new IDs.
    pub(crate) definition: CardDefinition,
    /// This card's printings, sorted by collector number.
    printings: Vec<PrintingEntry>,
    /// Padded collector numbers, ascending, for the matrix reference.
    collectors: Vec<String>,
    /// Display names of the source's non-keyword abilities, for the
    /// missing-ability comparison.
    source_ability_names: Vec<String>,
}

impl ImportedCard {
    /// The human-readable summary for the report: placeholder and keyword
    /// counts, or "vanilla" when the card has no mechanics.
    fn summary(&self) -> String {
        let ability_placeholders = self
            .definition
            .abilities
            .iter()
            .filter(|ability| matches!(ability, AbilityExpr::Unencoded { .. }))
            .count();
        let effect_placeholders = self
            .definition
            .effects
            .iter()
            .filter(|effect| matches!(effect, EffectExpr::Unencoded { .. }))
            .count();
        let mut parts = Vec::new();
        if ability_placeholders > 0 {
            parts.push(format!("{ability_placeholders} ability placeholders"));
        }
        if effect_placeholders > 0 {
            parts.push(format!("{effect_placeholders} effect placeholders"));
        }
        if !self.definition.keywords.is_empty() {
            parts.push(format!("{} keywords", self.definition.keywords.len()));
        }
        if parts.is_empty() {
            return "vanilla".to_owned();
        }
        parts.join(", ")
    }

    /// Whether any ability or effect is still an `Unencoded` placeholder.
    fn has_placeholders(&self) -> bool {
        self.definition
            .abilities
            .iter()
            .any(|ability| matches!(ability, AbilityExpr::Unencoded { .. }))
            || self
                .definition
                .effects
                .iter()
                .any(|effect| matches!(effect, EffectExpr::Unencoded { .. }))
    }
}

/// A difference between the snapshot and committed data. Reported, never
/// applied.
#[derive(Debug)]
struct Drift {
    card: String,
    field: &'static str,
    snapshot: String,
    committed: String,
}

impl fmt::Display for Drift {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "  ~ {}: {} (snapshot {}, committed {})",
            self.card, self.field, self.snapshot, self.committed
        )
    }
}

/// A source ability whose name matches no encoded ability or placeholder
/// (`missing`), or an encoded ability whose name matches no source ability
/// (`unknown`).
struct AbilityFinding {
    card: String,
    name: String,
}

impl AbilityFinding {
    fn render(&self, marker: char) -> String {
        format!("  {marker} {}: {}", self.card, self.name)
    }
}

/// The committed catalog data the import compares against.
struct Committed {
    definitions: BTreeMap<String, CardDefinition>,
    printings: Option<PrintingsFile>,
    matrix: Option<CoverageMatrix>,
    /// The raw matrix file text, so its comment header survives a rewrite.
    matrix_text: Option<String>,
}

fn load_committed(cards_dir: &Path, set: u16) -> Result<Committed, String> {
    let mut definitions = BTreeMap::new();
    if cards_dir.exists() {
        let entries = std::fs::read_dir(cards_dir)
            .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
            .collect();
        paths.sort();
        for path in paths {
            let file =
                loader::load_card_file(&path).map_err(|diagnostic| diagnostic.to_string())?;
            definitions.insert(file.definition.id.to_string(), file.definition);
        }
    }
    let sets_dir = cards_dir.join("sets");
    let printings_path = sets_dir.join(format!("set-{set}-printings.ron"));
    let printings = if printings_path.exists() {
        Some(
            loader::load_printings_file(&printings_path)
                .map_err(|diagnostic| diagnostic.to_string())?,
        )
    } else {
        None
    };
    let matrix_path = sets_dir.join(format!("set-{set}-coverage.ron"));
    let (matrix, matrix_text) = if matrix_path.exists() {
        let text = std::fs::read_to_string(&matrix_path)
            .map_err(|error| format!("cannot read {}: {error}", matrix_path.display()))?;
        let parsed: CoverageMatrix = ron::from_str(&text).map_err(|error| {
            format!("{}: invalid coverage matrix: {error}", matrix_path.display())
        })?;
        (Some(parsed), Some(text))
    } else {
        (None, None)
    };
    Ok(Committed { definitions, printings, matrix, matrix_text })
}

/// The matrix reference set code: the manifest's code uppercased, or a
/// `SET<N>` fallback while the manifest is not authored yet.
fn set_code(cards_dir: &Path, set: u16) -> Result<String, String> {
    let path = cards_dir.join("sets").join(format!("set-{set}.ron"));
    if !path.exists() {
        return Ok(format!("SET{set}"));
    }
    let manifest = loader::load_set_manifest(&path).map_err(|diagnostic| diagnostic.to_string())?;
    Ok(manifest
        .code
        .as_ref()
        .map_or_else(|| format!("SET{set}"), |code| code.as_str().to_uppercase()))
}

/// Imports one snapshot: maps it, compares it with the committed catalog,
/// and (only with `write`) creates missing files. The report is returned,
/// not printed, so tests can assert on it; `command` prints it.
///
/// # Errors
///
/// Returns an error message when the snapshot or catalog cannot be read
/// or mapped.
fn run(
    cards_dir: &Path,
    research_root: &Path,
    set: u16,
    write: bool,
    check: bool,
) -> Result<ImportOutcome, String> {
    let snapshot = load_snapshot(research_root, set)?;
    let imported = map_snapshot(&snapshot)?;
    let committed = load_committed(cards_dir, set)?;
    let code = set_code(cards_dir, set)?;
    let snapshot_dir = research_root.join(format!("set-{set}"));

    let committed_printings: BTreeMap<&str, Vec<&PrintingEntry>> = committed
        .printings
        .as_ref()
        .map(|file| {
            let mut by_definition: BTreeMap<&str, Vec<&PrintingEntry>> = BTreeMap::new();
            for entry in &file.printings {
                by_definition.entry(entry.definition.as_str()).or_default().push(entry);
            }
            by_definition
        })
        .unwrap_or_default();

    let mut new_cards: Vec<&ImportedCard> = Vec::new();
    let mut drift: Vec<Drift> = Vec::new();
    let mut missing: Vec<AbilityFinding> = Vec::new();
    let mut unknown: Vec<AbilityFinding> = Vec::new();
    let mut printing_additions: Vec<PrintingEntry> = Vec::new();

    for card in &imported {
        if let Some(existing) = committed.definitions.get(card.id.as_str()) {
            compare_definitions(&card.definition, existing, card.id.as_str(), &mut drift);
            compare_abilities(card, existing, &mut missing, &mut unknown);
            compare_effects(card, existing, &mut drift);
            compare_printings(
                card,
                committed_printings.get(card.id.as_str()).map(Vec::as_slice),
                &mut printing_additions,
                &mut drift,
            );
        } else {
            new_cards.push(card);
            printing_additions.extend(card.printings.iter().cloned());
        }
    }
    let matrix_additions: Vec<CoverageEntry> =
        new_cards.iter().map(|card| matrix_entry(card, &code)).collect();

    let mut written_cards = 0usize;
    if write {
        std::fs::create_dir_all(cards_dir).map_err(|error| error.to_string())?;
        let sets_dir = cards_dir.join("sets");
        for card in &new_cards {
            write_card_file(cards_dir, card)?;
            written_cards += 1;
        }
        if !printing_additions.is_empty() || committed.printings.is_none() {
            std::fs::create_dir_all(&sets_dir).map_err(|error| error.to_string())?;
            write_printings(
                &sets_dir.join(format!("set-{set}-printings.ron")),
                committed.printings.as_ref(),
                &printing_additions,
            )?;
        }
        if !matrix_additions.is_empty() || committed.matrix.is_none() {
            std::fs::create_dir_all(&sets_dir).map_err(|error| error.to_string())?;
            let mut merged = match &committed.matrix {
                Some(existing) => {
                    let mut entries = existing.entries.clone();
                    entries.extend(matrix_additions.iter().cloned());
                    CoverageMatrix { entries }
                }
                None => CoverageMatrix { entries: matrix_additions.clone() },
            };
            merged.entries.sort_by(|a, b| a.id.cmp(&b.id));
            write_matrix(
                &sets_dir.join(format!("set-{set}-coverage.ron")),
                committed.matrix_text.as_deref(),
                &merged,
            )?;
        }
    }

    let mode = if check {
        RunMode::Check
    } else if write {
        RunMode::Write
    } else {
        RunMode::DryRun
    };
    let report = RunReport {
        set,
        snapshot_dir: &snapshot_dir,
        fetched: &snapshot.source.fetched,
        files: &snapshot.source.files,
        code: &code,
        committed_definitions: committed.definitions.len(),
        committed_printings: committed.printings.as_ref().map_or(0, |file| file.printings.len()),
        new_cards,
        printing_additions: printing_additions.len(),
        matrix_additions: matrix_additions.len(),
        written_cards,
        drift,
        missing,
        unknown,
        mode,
    };
    let exit_code = i32::from(matches!(report.mode, RunMode::Check) && !report.missing.is_empty());
    let report_text = report.render();
    Ok(ImportOutcome { exit_code, report: report_text })
}

/// What one import run produced: its exit code and the printed report.
#[derive(Debug)]
struct ImportOutcome {
    exit_code: i32,
    report: String,
}

/// What the import was asked to do.
#[derive(Clone, Copy, Eq, PartialEq)]
enum RunMode {
    /// Compare and report; write nothing.
    DryRun,
    /// Create missing files and entries.
    Write,
    /// Compare and report; exit nonzero on any missing-ability finding.
    Check,
}

/// What one import run observed, rendered as its printed report.
struct RunReport<'a> {
    set: u16,
    snapshot_dir: &'a Path,
    fetched: &'a str,
    files: &'a [crate::snapshot::SnapshotFile],
    code: &'a str,
    committed_definitions: usize,
    committed_printings: usize,
    new_cards: Vec<&'a ImportedCard>,
    printing_additions: usize,
    matrix_additions: usize,
    /// Card files created by this run; zero in dry-run and check mode.
    written_cards: usize,
    drift: Vec<Drift>,
    missing: Vec<AbilityFinding>,
    unknown: Vec<AbilityFinding>,
    mode: RunMode,
}

impl RunReport<'_> {
    fn render(&self) -> String {
        let mut report = format!(
            "import set {} from {} (fetched {}, hashes verified)\n",
            self.set,
            self.snapshot_dir.display(),
            self.fetched
        );
        for file in self.files {
            let _ = writeln!(report, "  {} <- {}", file.name, file.url);
        }
        let _ = writeln!(
            report,
            "new definitions: {} ({} committed)",
            self.new_cards.len(),
            self.committed_definitions
        );
        for card in &self.new_cards {
            let _ = writeln!(
                report,
                "  + {} ({}; {}; {} {})",
                card.id,
                card.definition.full_name(),
                card.summary(),
                self.code,
                card.collectors.join(", ")
            );
        }
        let _ = writeln!(
            report,
            "new printings: {} ({} committed)",
            self.printing_additions, self.committed_printings
        );
        let _ = writeln!(report, "new matrix entries: {}", self.matrix_additions);
        let _ = writeln!(report, "drift findings: {}", self.drift.len());
        for finding in &self.drift {
            let _ = writeln!(report, "{finding}");
        }
        let _ = writeln!(report, "missing abilities: {}", self.missing.len());
        for finding in &self.missing {
            let _ = writeln!(report, "{}", finding.render('!'));
        }
        let _ = writeln!(report, "unknown abilities: {}", self.unknown.len());
        for finding in &self.unknown {
            let _ = writeln!(report, "{}", finding.render('?'));
        }
        let _ = writeln!(report, "{}", self.outcome_line());
        report
    }

    /// The last report line: what the run did or decided.
    fn outcome_line(&self) -> String {
        match self.mode {
            RunMode::Check if self.missing.is_empty() => {
                "check passed: no missing-ability findings".to_owned()
            }
            RunMode::Check => {
                let plural = if self.missing.len() == 1 { "" } else { "s" };
                format!("check failed: {} missing-ability finding{plural}", self.missing.len())
            }
            RunMode::Write => format!(
                "applied: wrote {} card files, added {} printings entries, added {} matrix entries",
                self.written_cards, self.printing_additions, self.matrix_additions
            ),
            RunMode::DryRun => "dry run: no files written (pass --write to apply)".to_owned(),
        }
    }
}

/// Maps every snapshot printing group to one typed card.
///
/// The mapped texts render the research sources' stat glyphs in the
/// engine's braced notation, so written card files carry the corpus
/// convention and drift compares normalized to normalized.
///
/// # Errors
///
/// Returns an error message naming the card when the research data is
/// malformed, disagrees with itself, or carries an unknown keyword,
/// ability type, ink, rarity, or card kind.
pub(crate) fn map_snapshot(snapshot: &Snapshot) -> Result<Vec<ImportedCard>, String> {
    let (lorcana, mut errors) = index_lorcana(&snapshot.lorcana);
    let mut groups: BTreeMap<(String, Option<String>), Vec<&LorcastPrinting>> = BTreeMap::new();
    for printing in &snapshot.printings {
        groups.entry((printing.name.clone(), printing.version.clone())).or_default().push(printing);
    }
    let mut imported = Vec::new();
    for ((name, version), printings) in &groups {
        match map_card(name, version.as_deref(), printings, &lorcana) {
            Ok(card) => imported.push(card),
            Err(error) => errors.push(error),
        }
    }
    if errors.is_empty() {
        Ok(imported)
    } else {
        // Report every failing card at once so a whole set's blockers
        // surface in one run instead of one per attempt.
        Err(errors.join("\n"))
    }
}

/// Indexes the `LorcanaJSON` cards by definition slug, keeping the first
/// entry of each gameplay card. Duplicate entries (base and enchanted
/// printings of one card) must agree on mechanics. Disagreements are
/// collected rather than aborting, so one run reports every card.
fn index_lorcana(set: &LorcanaSet) -> (BTreeMap<String, &LorcanaCard>, Vec<String>) {
    let mut index: BTreeMap<String, &LorcanaCard> = BTreeMap::new();
    let mut errors = Vec::new();
    for card in &set.cards {
        if card.rarity == "Special" {
            continue;
        }
        let slug = match slug_from_full_name(&card.full_name) {
            Ok(slug) => slug,
            Err(error) => {
                errors.push(format!("{}: cannot derive an id: {error}", card.full_name));
                continue;
            }
        };
        if let Some(existing) = index.get(slug.as_str()) {
            if mechanics_projection(existing) != mechanics_projection(card) {
                errors.push(format!(
                    "{}: duplicate research entries disagree on mechanics",
                    card.full_name
                ));
            }
        } else {
            index.insert(slug, card);
        }
    }
    (index, errors)
}

/// The mechanics-relevant projection of a `LorcanaJSON` card, ignoring
/// display-only differences between printings of one gameplay card
/// (line-wrapped `fullText` differs; the structured `effect` does not).
/// Reminder text in parentheses is ignored, as is the unnamed "can sing
/// this song for free" rule ability that only some printings of a song
/// carry.
type ProjectionAbility = (String, Option<String>, Option<i64>, Option<String>, Option<String>);

fn mechanics_projection(card: &LorcanaCard) -> (Vec<ProjectionAbility>, Option<Vec<String>>) {
    (
        card.abilities
            .iter()
            .filter(|ability| !is_sing_rule_ability(ability))
            .map(|ability| {
                (
                    ability.ability_type.clone(),
                    ability.keyword.clone(),
                    ability.keyword_value_number,
                    ability.name.clone(),
                    ability.effect.as_deref().map(strip_reminder_text),
                )
            })
            .collect(),
        card.effects
            .as_ref()
            .map(|effects| effects.iter().map(|e| strip_reminder_text(e)).collect()),
    )
}

/// Whether the ability is the unnamed static "can ⟳ to sing this song for
/// free" rule that some printings of a song omit.
fn is_sing_rule_ability(ability: &LorcanaAbility) -> bool {
    ability.ability_type == "static"
        && ability.name.is_none()
        && ability
            .effect
            .as_deref()
            .is_some_and(|effect| effect.contains("to sing this song for free"))
}

/// Removes parenthesized reminder text, then collapses whitespace, so
/// printings that differ only in reminder text compare equal.
fn strip_reminder_text(text: &str) -> String {
    let mut depth = 0_usize;
    let mut kept = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => kept.push(ch),
            _ => {}
        }
    }
    collapse_whitespace(&kept)
}

/// Collapses runs of whitespace (including printing-specific line wraps)
/// to single spaces, so printings of one card compare on wording only.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn map_card(
    name: &str,
    version: Option<&str>,
    printings: &[&LorcastPrinting],
    lorcana: &BTreeMap<String, &LorcanaCard>,
) -> Result<ImportedCard, String> {
    let base = printings[0];
    let name = official_name_override(name, version);
    let (full_name, kind) = map_kind(name, version, base)?;
    let id = CardDefinitionId::from_full_name(&full_name)
        .map_err(|error| format!("{full_name}: cannot derive an id: {error}"))?;
    let label = full_name.clone();
    let inks = map_inks(base, &label)?;
    let source = lorcana.get(id.as_str()).copied();
    if source.is_none() {
        if base.text.as_deref().is_some_and(|text| !text.trim().is_empty()) {
            return Err(format!("{label}: no LorcanaJSON entry for a card with rules text"));
        }
        if !base.keywords.is_empty() {
            return Err(format!(
                "{label}: no LorcanaJSON entry for listed keywords {:?}",
                base.keywords
            ));
        }
    }

    let keywords = match source {
        Some(card) => map_keywords(card, base, &label)?,
        None => Vec::new(),
    };
    let abilities = match source {
        Some(card) => map_abilities(card, &label)?,
        None => Vec::new(),
    };
    let effects = match source {
        Some(card) => map_effects(card, &kind, &label)?,
        None => Vec::new(),
    };
    let source_ability_names = source
        .map(|card| {
            card.abilities
                .iter()
                .filter(|ability| !is_keyword(ability) && !is_sing_static(ability))
                .filter_map(|ability| ability.name.clone())
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let mut sorted: Vec<(u32, &LorcastPrinting)> = Vec::new();
    for printing in printings {
        let number: u32 = printing.collector_number.parse().map_err(|_| {
            format!("{label}: collector number {:?} is not an integer", printing.collector_number)
        })?;
        sorted.push((number, printing));
    }
    sorted.sort_by_key(|(number, _)| *number);
    let mut printings: Vec<PrintingEntry> = Vec::new();
    for (number, printing) in &sorted {
        printings.push(PrintingEntry {
            definition: id.clone(),
            collector_number: format!("{number:03}"),
            rarity: map_rarity(&printing.rarity, &label)?,
            language: "en".to_owned(),
        });
    }
    let collectors = sorted.iter().map(|(number, _)| format!("{number:03}")).collect();

    let text =
        if matches!(kind, CardKind::Action { .. }) { action_text(base) } else { String::new() };

    let mut classifications = Vec::new();
    for value in base.classifications.as_deref().unwrap_or(&[]) {
        let classification = Classification::from_unchecked(value.clone());
        if !classification.is_known() {
            return Err(format!("{label}: unknown classification {value:?}"));
        }
        classifications.push(classification);
    }

    Ok(ImportedCard {
        id: id.clone(),
        definition: CardDefinition {
            id,
            name: CardName { name: name.to_owned(), also_named: Vec::new() },
            inks,
            cost: base.cost,
            inkable: base.inkwell,
            kind,
            classifications,
            text,
            keywords,
            abilities,
            effects,
            play_options: Vec::new(),
        },
        printings,
        collectors,
        source_ability_names,
    })
}

/// Official capitalization corrections over the research source, applied
/// to the printed name only (the slug is unaffected). Extended additively
/// when a later set's source data misspells a printed name.
fn official_name_override<'a>(name: &'a str, version: Option<&str>) -> &'a str {
    match (name, version) {
        ("If it's Not Baroque", None) => "If It's Not Baroque",
        _ => name,
    }
}

fn map_kind(
    name: &str,
    version: Option<&str>,
    base: &LorcastPrinting,
) -> Result<(String, CardKind), String> {
    let types: BTreeSet<&str> = base.card_type.iter().map(String::as_str).collect();
    if types.contains("Character") {
        let version = version.ok_or_else(|| format!("{name}: character without a version"))?;
        let strength =
            base.strength.ok_or_else(|| format!("{name}: character without strength"))?;
        let willpower =
            base.willpower.ok_or_else(|| format!("{name}: character without willpower"))?;
        let lore = base.lore.ok_or_else(|| format!("{name}: character without lore"))?;
        Ok((
            format!("{name} \u{2013} {version}"),
            CardKind::Character { version: version.to_owned(), strength, willpower, lore },
        ))
    } else if types.contains("Action") {
        Ok((name.to_owned(), CardKind::Action { song: types.contains("Song") }))
    } else if types == BTreeSet::from(["Item"]) {
        Ok((name.to_owned(), CardKind::Item))
    } else {
        Err(format!("{name}: unsupported card kind {:?}", base.card_type))
    }
}

fn map_inks(base: &LorcastPrinting, label: &str) -> Result<InkSet, String> {
    let names: Vec<&str> = if let Some(ink) = &base.ink {
        vec![ink.as_str()]
    } else {
        base.inks.as_deref().unwrap_or(&[]).iter().map(String::as_str).collect()
    };
    let mut inks = Vec::new();
    for name in names {
        let ink = match name {
            "Amber" => Ink::Amber,
            "Amethyst" => Ink::Amethyst,
            "Emerald" => Ink::Emerald,
            "Ruby" => Ink::Ruby,
            "Sapphire" => Ink::Sapphire,
            "Steel" => Ink::Steel,
            other => return Err(format!("{label}: unknown ink {other:?}")),
        };
        inks.push(ink);
    }
    InkSet::from_vec(inks).map_err(|error| format!("{label}: invalid inks: {error}"))
}

/// The action's effect text: the source display text minus the generated
/// sing reminder, which the song kind produces, with stat glyphs rendered
/// in the engine's braced notation.
fn action_text(base: &LorcastPrinting) -> String {
    let text = base.text.as_deref().unwrap_or("");
    let lines: Vec<&str> =
        text.split('\n').filter(|line| !line.starts_with("(A character with cost")).collect();
    if lines.iter().any(|line| !line.trim().is_empty()) {
        braced_symbols(&lines.join("\n"))
    } else {
        String::new()
    }
}

fn is_keyword(ability: &LorcanaAbility) -> bool {
    ability.ability_type == "keyword"
}

/// The song's singability is the song kind's play option. Its generated
/// reminder ("A character with cost N or more can ⟳ to sing this
/// song…") is the only nameless static the source carries, and it is
/// generated from the kind, never stored; a named static that merely
/// mentions singing stays a visible placeholder.
fn is_sing_static(ability: &LorcanaAbility) -> bool {
    ability.ability_type == "static"
        && ability.effect.as_deref().is_some_and(|text| {
            text.starts_with("A character with cost") && text.contains("sing this song")
        })
}

fn map_keywords(
    card: &LorcanaCard,
    base: &LorcastPrinting,
    label: &str,
) -> Result<Vec<Keyword>, String> {
    let instances: Vec<&LorcanaAbility> =
        card.abilities.iter().filter(|ability| is_keyword(ability)).collect();
    // LorcanaJSON's structured abilities are the source of truth. Lorcast's
    // keyword list is often incomplete (it omits Boost, Alert, Shift variants
    // and more), so a keyword only LorcanaJSON carries is accepted. A keyword
    // Lorcast lists that LorcanaJSON does not carry is contradictory data and
    // fails loudly when the display text prints it as a keyword.
    let listed: BTreeSet<&str> = base.keywords.iter().map(String::as_str).collect();
    let structured: BTreeSet<&str> =
        instances.iter().filter_map(|ability| ability.keyword.as_deref()).collect();
    // Lorcast sometimes lowercases names and calls every Shift variant
    // ("Puppy Shift", "Universal Shift", ...) plain "shift".
    let covered = |name: &str| {
        let name = name.to_lowercase();
        structured.iter().any(|candidate| {
            let candidate = candidate.to_lowercase();
            candidate == name || (name == "shift" && candidate.ends_with(" shift"))
        })
    };
    // Lorcast also over-lists keywords a card only mentions (a named ability
    // "SUPPORT ...", "gains Evasive", "Shift a character ..."). Those are
    // tolerated only while the display text prints no such keyword line.
    let printed = |name: &str| {
        base.text.as_deref().unwrap_or("").lines().any(|line| {
            let line = line.trim();
            let lower = line.to_lowercase();
            let name = name.to_lowercase();
            lower.strip_prefix(name.as_str()).is_some_and(|rest| {
                // Only a title-case keyword line counts; "SUPPORT" is a name.
                let keyword_case = line[..name.len()] != line[..name.len()].to_uppercase();
                let rest = rest.trim_start();
                keyword_case
                    && (rest.is_empty()
                        || rest.starts_with('(')
                        || rest.starts_with(|c: char| c.is_ascii_digit() || c == '+'))
            })
        })
    };
    if !listed.iter().all(|name| covered(name) || !printed(name)) {
        return Err(format!(
            "{label}: research sources disagree on keywords (Lorcast {listed:?}, LorcanaJSON {structured:?})"
        ));
    }
    let mut keywords = Vec::new();
    for instance in &instances {
        let name = instance.keyword.as_deref().unwrap_or("");
        let keyword = match name {
            "Bodyguard" => Keyword::Bodyguard,
            "Challenger" => Keyword::Challenger(keyword_value::<i32>(instance, label, name)?),
            "Evasive" => Keyword::Evasive,
            "Reckless" => Keyword::Reckless,
            "Resist" => Keyword::Resist(keyword_value::<i32>(instance, label, name)?),
            "Rush" => Keyword::Rush,
            "Shift" => {
                // The target requirement is stated by the display text's
                // printed reminder; the structured source's reminder is
                // never consulted, whatever it carries.
                Keyword::Shift {
                    cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(keyword_value::<i32>(
                        instance, label, name,
                    )?))),
                    target_requirement: shift_target_requirement(base, label)?,
                }
            }
            "Singer" => Keyword::Singer(keyword_value::<u32>(instance, label, name)?),
            "Sing Together" => Keyword::SingTogether(keyword_value::<u32>(instance, label, name)?),
            "Support" => Keyword::Support,
            "Vanish" => Keyword::Vanish,
            "Alert" => Keyword::Alert,
            "Adventurous" => Keyword::Adventurous,
            "Ward" => Keyword::Ward,
            other => return Err(format!("{label}: unknown keyword {other:?}")),
        };
        keywords.push(keyword);
    }
    Ok(keywords)
}

/// The Shift target requirement stated by the display text's printed
/// reminder: "…on top of one of your characters named X" is same-name,
/// "…on top of one of your `<classification>` characters" restricts by
/// classification, and a bare "…on top of one of your characters" accepts
/// any target. Anything else fails the import rather than guessing; the
/// structured source's reminder is never consulted.
fn shift_target_requirement(
    base: &LorcastPrinting,
    label: &str,
) -> Result<ShiftTargetRequirement, String> {
    let text = base.text.as_deref().unwrap_or("");
    let Some(reminder) = printed_shift_reminder(text) else {
        // Sets 9-14 often print the keyword alone ("Shift 5 {I}"). A bare
        // `Shift N` line is plain Shift, whose rule is the same-name target;
        // anything else without a reminder cannot be derived and fails.
        return if has_bare_shift_line(text) {
            Ok(ShiftTargetRequirement::SameName)
        } else {
            Err(format!("{label}: Shift display text carries no printed reminder"))
        };
    };
    // Whitespace-normalized so a line-wrapped reminder still parses.
    let reminder = reminder.split_whitespace().collect::<Vec<_>>().join(" ");
    let tail = reminder
        .split_once("on top of one of your ")
        .map(|(_, tail)| tail.trim_end_matches(['.', ' ']))
        .ok_or_else(|| {
            format!("{label}: Shift reminder states no target requirement: ({reminder})")
        })?;
    if let Some(named) = tail.strip_prefix("characters named ") {
        // The name itself is not carried: the requirement compares the
        // target against the shifted card's name at play time. That is only
        // faithful when the reminder names this very card; "named A or B"
        // and "named A, one named B, or one of each" are Shift variants
        // (`add-shift-variants`) and must not be read as plain same-name.
        if !same_card_name(named, &base.name) {
            return Err(format!(
                "{label}: Shift names a different target than the card (a Shift variant, not plain Shift N): ({reminder})"
            ));
        }
        return Ok(ShiftTargetRequirement::SameName);
    }
    if let Some((value, "")) = tail.split_once(" characters") {
        let classification = Classification::from_unchecked(value.to_owned());
        if !classification.is_known() {
            return Err(format!("{label}: unknown classification {value:?}"));
        }
        return Ok(ShiftTargetRequirement::Classification(classification));
    }
    if tail == "characters" {
        return Ok(ShiftTargetRequirement::Any);
    }
    Err(format!("{label}: unrecognizable Shift target requirement: ({reminder})"))
}

/// Whether the display text has a line that is exactly `Shift N` or
/// `Shift N {I}`: the plain keyword with no reminder and nothing else on it.
fn has_bare_shift_line(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("Shift ") else { return false };
        let rest = rest.trim_end_matches("{I}").trim_end();
        !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
    })
}

/// Whether a name printed in a reminder is the card's own name, ignoring
/// case and punctuation ("Fix-It Felix, Jr." vs "Fix-It Felix Jr.").
fn same_card_name(printed: &str, card: &str) -> bool {
    let key = |name: &str| {
        name.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    key(printed) == key(card)
}

/// The printed `Shift N (…)` reminder: the parenthesized span following
/// the keyword token and its value. Keyword reminders do not nest
/// parentheses.
fn printed_shift_reminder(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(offset) = rest.find("Shift") {
        let after = &rest[offset + "Shift".len()..];
        let digits = after.trim_start();
        let value_end = digits
            .find(|character: char| !character.is_ascii_digit())
            .map_or(after.len(), |end| after.len() - digits.len() + end);
        // "Shift" must stand alone with a printed value for the span to
        // be the keyword's reminder, not lookalike ability text.
        let is_keyword_token = value_end > 0
            && !rest[..offset].ends_with(|character: char| character.is_alphanumeric());
        if is_keyword_token {
            // Later sets print the ink symbol after the value
            // ("Shift 4 {I} (…)"); sets 1-2 omit it ("Shift 4 (…)").
            let after_value = after[value_end..].trim_start_matches(" {I}");
            if let Some(reminder) = after_value.strip_prefix(" (") {
                // A malformed first candidate (no closing parenthesis)
                // must not abort the scan: a later, well-formed reminder
                // still wins.
                if let Some(end) = reminder.find(')') {
                    return Some(&reminder[..end]);
                }
            }
        }
        rest = after;
    }
    None
}

/// The printed value of a keyword instance; keyword parameters are
/// positive by schema bounds.
fn keyword_value<T>(instance: &LorcanaAbility, label: &str, keyword: &str) -> Result<T, String>
where
    T: TryFrom<i64>,
    T::Error: fmt::Display,
{
    let value = instance
        .keyword_value_number
        .ok_or_else(|| format!("{label}: keyword {keyword} without a printed value"))?;
    if value <= 0 {
        return Err(format!("{label}: keyword {keyword} value {value} is not positive"));
    }
    T::try_from(value).map_err(|error| format!("{label}: keyword {keyword} value {value}: {error}"))
}

fn map_abilities(card: &LorcanaCard, label: &str) -> Result<Vec<AbilityExpr>, String> {
    let mut abilities = Vec::new();
    for instance in &card.abilities {
        if is_keyword(instance) || is_sing_static(instance) {
            continue;
        }
        let kind = match instance.ability_type.as_str() {
            "triggered" => UnencodedAbilityKind::Triggered,
            "activated" => UnencodedAbilityKind::Activated,
            "static" => UnencodedAbilityKind::Static,
            "replacement" => UnencodedAbilityKind::Replacement,
            other => return Err(format!("{label}: unknown ability type {other:?}")),
        };
        abilities.push(AbilityExpr::Unencoded {
            name: instance.name.clone().unwrap_or_default(),
            kind,
            text: instance
                .effect
                .clone()
                .or_else(|| instance.full_text.clone())
                .map(|text| braced_symbols(&text))
                .unwrap_or_default(),
        });
    }
    Ok(abilities)
}

fn map_effects(
    card: &LorcanaCard,
    kind: &CardKind,
    label: &str,
) -> Result<Vec<EffectExpr>, String> {
    let effects = card.effects.as_deref().unwrap_or(&[]);
    if effects.is_empty() {
        return Ok(Vec::new());
    }
    if !matches!(kind, CardKind::Action { .. }) {
        return Err(format!("{label}: non-action research entry carries action effects"));
    }
    Ok(effects.iter().map(|text| EffectExpr::Unencoded { text: braced_symbols(text) }).collect())
}

fn map_rarity(source: &str, label: &str) -> Result<Rarity, String> {
    match source {
        "Common" => Ok(Rarity::Common),
        "Uncommon" => Ok(Rarity::Uncommon),
        "Rare" => Ok(Rarity::Rare),
        "Super_rare" => Ok(Rarity::SuperRare),
        "Legendary" => Ok(Rarity::Legendary),
        "Enchanted" => Ok(Rarity::Enchanted),
        "Epic" => Ok(Rarity::Epic),
        "Iconic" => Ok(Rarity::Iconic),
        other => Err(format!("{label}: unknown rarity {other:?}")),
    }
}

/// Normalizes an ability name for comparison: case-insensitive, ignoring
/// everything but letters and digits (printed names differ in punctuation
/// and casing between research and authored data).
fn normalize_name(name: &str) -> String {
    name.to_lowercase().chars().filter(|character| character.is_alphanumeric()).collect()
}

fn compare_abilities(
    card: &ImportedCard,
    committed: &CardDefinition,
    missing: &mut Vec<AbilityFinding>,
    unknown: &mut Vec<AbilityFinding>,
) {
    if card.source_ability_names.is_empty() {
        // Without a structured source there is nothing to compare names
        // against, so committed abilities cannot be judged unknown.
        return;
    }
    let card_id = card.id.to_string();
    let source: BTreeSet<String> =
        card.source_ability_names.iter().map(|name| normalize_name(name)).collect();
    let committed_names: Vec<&str> = committed
        .abilities
        .iter()
        .filter_map(AbilityExpr::name)
        .filter(|name| !name.is_empty())
        .collect();
    let committed_set: BTreeSet<String> =
        committed_names.iter().map(|name| normalize_name(name)).collect();
    for name in &card.source_ability_names {
        if !committed_set.contains(&normalize_name(name)) {
            missing.push(AbilityFinding { card: card_id.clone(), name: name.clone() });
        }
    }
    for name in committed_names {
        if !source.contains(&normalize_name(name)) {
            unknown.push(AbilityFinding { card: card_id.clone(), name: name.to_owned() });
        }
    }
}

fn compare_definitions(
    snapshot: &CardDefinition,
    committed: &CardDefinition,
    card: &str,
    drift: &mut Vec<Drift>,
) {
    drift_if(drift, card, "name", &snapshot.name.name, &committed.name.name);
    drift_if(drift, card, "also-named", &snapshot.name.also_named, &committed.name.also_named);
    drift_if(drift, card, "inks", &snapshot.inks, &committed.inks);
    drift_if(drift, card, "cost", &snapshot.cost, &committed.cost);
    drift_if(drift, card, "inkable", &snapshot.inkable, &committed.inkable);
    drift_if(drift, card, "classifications", &snapshot.classifications, &committed.classifications);
    drift_if(drift, card, "keywords", &snapshot.keywords, &committed.keywords);
    drift_if(drift, card, "text", &snapshot.text, &committed.text);
    match (&snapshot.kind, &committed.kind) {
        (
            CardKind::Character { version: sv, strength: ss, willpower: sw, lore: sl },
            CardKind::Character { version: cv, strength: cs, willpower: cw, lore: cl },
        ) => {
            drift_if(drift, card, "version", sv, cv);
            drift_if(drift, card, "strength", ss, cs);
            drift_if(drift, card, "willpower", sw, cw);
            drift_if(drift, card, "lore", sl, cl);
        }
        (CardKind::Action { song: ss }, CardKind::Action { song: cs }) => {
            drift_if(drift, card, "song", ss, cs);
        }
        (CardKind::Item, CardKind::Item) => {}
        _ => drift.push(Drift {
            card: card.to_owned(),
            field: "kind",
            snapshot: format!("{:?}", snapshot.kind),
            committed: format!("{:?}", committed.kind),
        }),
    }
}

fn drift_if<T: PartialEq + fmt::Debug>(
    drift: &mut Vec<Drift>,
    card: &str,
    field: &'static str,
    snapshot: &T,
    committed: &T,
) {
    if snapshot != committed {
        drift.push(Drift {
            card: card.to_owned(),
            field,
            snapshot: format!("{snapshot:?}"),
            committed: format!("{committed:?}"),
        });
    }
}

/// The effect-shaped silent-loss check the name-based ability comparison
/// cannot make (effects have no source names): a committed action whose
/// effects are entirely gone — no encoded effects and no placeholders —
/// against a source that lists effects.
fn compare_effects(card: &ImportedCard, committed: &CardDefinition, drift: &mut Vec<Drift>) {
    if !card.definition.effects.is_empty() && committed.effects.is_empty() {
        drift.push(Drift {
            card: card.id.to_string(),
            field: "effects",
            snapshot: format!("{} effect(s)", card.definition.effects.len()),
            committed: "none".to_owned(),
        });
    }
}

fn compare_printings(
    card: &ImportedCard,
    committed: Option<&[&PrintingEntry]>,
    additions: &mut Vec<PrintingEntry>,
    drift: &mut Vec<Drift>,
) {
    let card_id = card.id.to_string();
    let snapshot_numbers: BTreeSet<&str> =
        card.printings.iter().map(|entry| entry.collector_number.as_str()).collect();
    for entry in &card.printings {
        let existing = committed.and_then(|entries| {
            entries.iter().find(|other| other.collector_number == entry.collector_number)
        });
        match existing {
            None => additions.push(entry.clone()),
            Some(existing) => {
                if existing.rarity != entry.rarity || existing.language != entry.language {
                    drift.push(Drift {
                        card: card_id.clone(),
                        field: "printing",
                        snapshot: describe_printing(entry),
                        committed: describe_printing(existing),
                    });
                }
            }
        }
    }
    for existing in committed.into_iter().flatten() {
        if !snapshot_numbers.contains(existing.collector_number.as_str()) {
            drift.push(Drift {
                card: card_id.clone(),
                field: "printing",
                snapshot: "<absent>".to_owned(),
                committed: describe_printing(existing),
            });
        }
    }
}

fn describe_printing(entry: &PrintingEntry) -> String {
    format!("#{} {:?} {}", entry.collector_number, entry.rarity, entry.language)
}

fn matrix_entry(card: &ImportedCard, code: &str) -> CoverageEntry {
    CoverageEntry {
        id: card.id.to_string(),
        family: imported_family(&card.definition),
        status: if card.has_placeholders() { Status::Pending } else { Status::Encoded },
        reference: format!("{code} {}", card.collectors.join(", ")),
        interpretation: None,
        tests: Vec::new(),
    }
}

/// The behavior-family tags a freshly imported card can carry from its
/// typed data alone: keyword families where they exist, Vanilla for a
/// mechanics-free card, and Unclassified otherwise (the encoded behavior
/// is unknown until hand-encoding classifies it; Shift has no family).
fn imported_family(definition: &CardDefinition) -> Vec<Family> {
    let mut families: Vec<Family> = Vec::new();
    for keyword in &definition.keywords {
        let family = match keyword.kind() {
            KeywordKind::Bodyguard => Family::Bodyguard,
            KeywordKind::Challenger => Family::Challenger,
            KeywordKind::Evasive => Family::Evasive,
            KeywordKind::Reckless => Family::Reckless,
            KeywordKind::Rush => Family::Rush,
            KeywordKind::Resist => Family::Resist,
            KeywordKind::Singer => Family::Singer,
            KeywordKind::Support => Family::Support,
            KeywordKind::Ward => Family::Ward,
            KeywordKind::Shift
            | KeywordKind::SingTogether
            | KeywordKind::Vanish
            | KeywordKind::Alert
            | KeywordKind::Adventurous => continue,
        };
        if !families.contains(&family) {
            families.push(family);
        }
    }
    if families.is_empty() {
        let vanilla = definition.keywords.is_empty()
            && definition.abilities.is_empty()
            && definition.effects.is_empty();
        return vec![if vanilla { Family::Vanilla } else { Family::Unclassified }];
    }
    families
}

fn write_card_file(cards_dir: &Path, card: &ImportedCard) -> Result<(), String> {
    let path = cards_dir.join(format!("{}.ron", card.id));
    if path.exists() {
        return Err(format!("{}: refusing to overwrite an existing card file", path.display()));
    }
    let file =
        CardFile { schema_version: SchemaVersion::CURRENT, definition: card.definition.clone() };
    std::fs::write(&path, to_canonical_ron(&file)?)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn write_printings(
    path: &Path,
    existing: Option<&PrintingsFile>,
    additions: &[PrintingEntry],
) -> Result<(), String> {
    let mut entries: Vec<PrintingEntry> =
        existing.map(|file| file.printings.clone()).unwrap_or_default();
    entries.extend(additions.iter().cloned());
    // The file is sorted by numeric collector number; a hand-authored
    // non-numeric number would otherwise sort silently to the end.
    let mut keyed: Vec<(u32, PrintingEntry)> = Vec::new();
    for entry in entries {
        let number = entry.collector_number.parse::<u32>().map_err(|_| {
            format!(
                "{}: printing {} of {} is not an integer",
                path.display(),
                entry.collector_number,
                entry.definition
            )
        })?;
        keyed.push((number, entry));
    }
    keyed.sort_by(|(number_a, entry_a), (number_b, entry_b)| {
        number_a
            .cmp(number_b)
            .then_with(|| entry_a.collector_number.cmp(&entry_b.collector_number))
            .then_with(|| entry_a.definition.cmp(&entry_b.definition))
    });
    let file = PrintingsFile {
        schema_version: SchemaVersion::CURRENT,
        printings: keyed.into_iter().map(|(_, entry)| entry).collect(),
    };
    let mut text = to_canonical_ron(&file)?;
    text.push('\n');
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// The header comment for a newly created coverage matrix.
const NEW_MATRIX_HEADER: &str = "\
// Card-coverage matrix for this set, written by `lorcana-cli import-set`.
// Machine-checked: entry IDs must exactly match the configured card files,
// and statuses must match the evidence (Pending = an Unencoded placeholder
// remains, Encoded = encoded but untested, Verified = a referenced test
// exercises the card). Entries import as Pending; hand-encoding and
// behavior tests move them forward. Data derives from the pinned research
// snapshot (see SOURCE.ron); official English card text is authoritative.
";

fn write_matrix(
    path: &Path,
    existing_text: Option<&str>,
    merged: &CoverageMatrix,
) -> Result<(), String> {
    let mut text = match existing_text {
        Some(existing) => {
            let position = existing
                .find("CoverageMatrix(")
                .ok_or_else(|| format!("{}: no CoverageMatrix body", path.display()))?;
            existing[..position].to_owned()
        }
        None => NEW_MATRIX_HEADER.to_owned(),
    };
    text.push_str(&to_canonical_ron(merged)?);
    text.push('\n');
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use lorcana_cards::coverage::{CoverageEntry, Status};
    use lorcana_cards::format::{format_card_file_text, to_canonical_ron};
    use lorcana_cards::loader;
    use lorcana_core::expression::{
        AbilityExpr, ConditionTiming, CostExpr, EffectExpr, Keyword, PlayerRef,
        ShiftTargetRequirement, TriggerExpr, TriggeredAbility, UsagePolicy, ValueExpr,
    };
    use lorcana_core::schema::{Classification, Rarity};

    use super::{map_rarity, run};
    use crate::snapshot::fixture;

    /// One action (effect placeholder), one keyworded character with two
    /// named abilities (placeholders), and one vanilla character.
    const CARDS_JSON: &str = r#"[
        {"name":"Test Action","version":null,"type":["Action"],"cost":3,"inkwell":true,
         "ink":"Steel","classifications":[],
         "text":"(A character with cost 3 or more may sing this song.)\nDeal 3 damage to chosen character.",
         "keywords":[],"collector_number":"7","rarity":"Uncommon"},
        {"name":"Test Character","version":"Brave","type":["Character"],"cost":4,"inkwell":true,
         "ink":"Amethyst","classifications":["Dreamborn"],
         "strength":3,"willpower":4,"lore":2,
         "text":"TEST TRIGGER Whenever you play a character, draw a card.\nTEST STATIC This character gets +1 strength.",
         "keywords":["Challenger"],"collector_number":"8","rarity":"Rare"},
        {"name":"Test Character","version":"Plain","type":["Character"],"cost":2,"inkwell":true,
         "ink":"Amethyst","classifications":["Storyborn"],
         "strength":1,"willpower":3,"lore":1,
         "text":"","keywords":[],"collector_number":"9","rarity":"Common"}
    ]"#;

    const ABILITIES_JSON: &str = r#"{"cards":[
        {"fullName":"Test Action","rarity":"Uncommon",
         "abilities":[{"type":"static","effect":"A character with cost 3 or more may sing this song."}],
         "effects":["Deal 3 damage to chosen character."]},
        {"fullName":"Test Character - Brave","rarity":"Rare",
         "abilities":[
           {"type":"keyword","keyword":"Challenger","keywordValueNumber":2},
           {"type":"triggered","name":"TEST TRIGGER",
            "effect":"Whenever you play a character, draw a card.",
            "fullText":"TEST TRIGGER Whenever you play a character, draw a card."},
           {"type":"static","name":"TEST STATIC",
            "effect":"This character gets +1 strength.",
            "fullText":"TEST STATIC This character gets +1 strength."}],
         "effects":[]},
        {"fullName":"Test Character - Plain","rarity":"Common","abilities":[],"effects":[]}
    ]}"#;

    /// One Shift character in the real Set 2 shape: the target
    /// requirement lives only in the display text's printed reminder and
    /// the structured keyword instance carries none.
    const SHIFT_CARDS_JSON: &str = r#"[
        {"name":"Test Shift","version":"Soaring","type":["Character"],"cost":5,"inkwell":true,
         "ink":"Amber","classifications":["Hero"],"strength":3,"willpower":4,"lore":1,
         "text":"Shift 2 (You may pay 2 {I} to play this on top of one of your characters named Test Shift.)",
         "keywords":["Shift"],"collector_number":"10","rarity":"Rare"}
    ]"#;

    const SHIFT_ABILITIES_JSON: &str = r#"{"cards":[
        {"fullName":"Test Shift - Soaring","rarity":"Rare",
         "abilities":[{"type":"keyword","keyword":"Shift","keywordValueNumber":2}],
         "effects":[]}
    ]}"#;

    /// One Resist character: the printed value lives in the structured
    /// keyword instance, and the display text carries the official
    /// reminder.
    const RESIST_CARDS_JSON: &str = r#"[
        {"name":"Test Resist","version":"Sturdy","type":["Character"],"cost":4,"inkwell":true,
         "ink":"Steel","classifications":["Hero"],"strength":3,"willpower":5,"lore":1,
         "text":"Resist +1 (Damage dealt to this character is reduced by 1.)",
         "keywords":["Resist"],"collector_number":"11","rarity":"Rare"}
    ]"#;

    const RESIST_ABILITIES_JSON: &str = r#"{"cards":[
        {"fullName":"Test Resist - Sturdy","rarity":"Rare",
         "abilities":[{"type":"keyword","keyword":"Resist","keywordValueNumber":1}],
         "effects":[]}
    ]}"#;

    /// The Brave card with TEST TRIGGER hand-encoded, the TEST STATIC
    /// placeholder gone entirely, and an EXTRA ABILITY the source does
    /// not know: the shape of the Mickey Mouse – Wayward Sorcerer defect
    /// that `missing-ability` exists to catch, plus its `unknown-ability`
    /// mirror.
    fn author_test_trigger(cards_dir: &Path) {
        let path = cards_dir.join("test-character-brave.ron");
        let mut file = loader::load_card_file(&path).expect("card file loads");
        file.definition.abilities.retain(|ability| ability.name() != Some("TEST STATIC"));
        let index = file
            .definition
            .abilities
            .iter()
            .position(|ability| matches!(ability, AbilityExpr::Unencoded { .. }))
            .expect("placeholder present");
        file.definition.abilities[index] = AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("TEST TRIGGER".to_owned()),
            text: Some("Whenever you play a character, draw a card.".to_owned()),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        }));
        file.definition.abilities.push(AbilityExpr::Triggered(Box::new(TriggeredAbility {
            id: None,
            name: Some("EXTRA ABILITY".to_owned()),
            text: Some("Whenever you play a character, draw a card.".to_owned()),
            trigger: TriggerExpr::ThisCardPlayed,
            triggers: Vec::new(),
            origin: None,
            condition: None,
            condition_timing: ConditionTiming::AtTrigger,
            guard: None,
            resolution_condition: None,
            effect: EffectExpr::Draw {
                player: PlayerRef::You,
                count: Box::new(ValueExpr::Fixed(1)),
                bind: None,
            },
            usage_policy: UsagePolicy::Unlimited,
        })));
        std::fs::write(&path, to_canonical_ron(&file).expect("renders")).expect("write");
    }

    fn entry<'a>(
        matrix: &'a lorcana_cards::coverage::CoverageMatrix,
        id: &str,
    ) -> &'a CoverageEntry {
        matrix
            .entries
            .iter()
            .find(|entry| entry.id == id)
            .unwrap_or_else(|| panic!("no matrix entry for {id}"))
    }

    fn write_fixture(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let research_dir = fixture::temp_dir(label);
        let cards_dir = fixture::temp_dir(&format!("{label}-cards"));
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS_JSON, ABILITIES_JSON)
            .expect("fixture");
        (research_dir, cards_dir)
    }

    fn cleanup(dirs: &[&Path]) {
        for dir in dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn map_rarity_accepts_epic_and_iconic_and_rejects_unknown_spellings() {
        assert_eq!(map_rarity("Epic", "x"), Ok(Rarity::Epic));
        assert_eq!(map_rarity("Iconic", "x"), Ok(Rarity::Iconic));
        assert_eq!(map_rarity("Enchanted", "x"), Ok(Rarity::Enchanted));
        assert!(map_rarity("Mythic", "x").unwrap_err().contains("unknown rarity"));
    }

    #[test]
    fn dry_run_writes_nothing() {
        let (research_dir, cards_dir) = write_fixture("dry-run");
        let outcome = run(&cards_dir, &research_dir, 1, false, false).expect("runs");
        assert_eq!(outcome.exit_code, 0);
        assert!(outcome.report.contains("dry run: no files written"), "{}", outcome.report);
        assert!(!cards_dir.join("test-action.ron").exists());
        assert!(!cards_dir.join("sets").exists());
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn write_creates_placeholders_printings_and_pending_matrix() {
        let (research_dir, cards_dir) = write_fixture("write");
        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("runs");
        assert_eq!(outcome.exit_code, 0);
        assert!(
            outcome.report.contains(
                "applied: wrote 3 card files, added 3 printings entries, added 3 matrix entries"
            ),
            "{}",
            outcome.report
        );
        assert!(outcome.report.contains("missing abilities: 0"), "{}", outcome.report);

        let action_path = cards_dir.join("test-action.ron");
        let action_text = std::fs::read_to_string(&action_path).expect("file");
        // The sing reminder is stripped from the text and the sing static
        // becomes no placeholder at all; the action effect does.
        let action = loader::load_card_file(&action_path).expect("file parses");
        assert_eq!(action.definition.text, "Deal 3 damage to chosen character.");
        assert_eq!(action.definition.effects.len(), 1);
        assert!(
            matches!(&action.definition.effects[0], EffectExpr::Unencoded { text } if text == "Deal 3 damage to chosen character.")
        );
        assert!(action.definition.abilities.is_empty(), "{}", action_text);
        assert!(!action_text.contains("sing this song"), "{action_text}");
        let formatted = format_card_file_text(&action_path, &action_text).expect("formats");
        assert_eq!(formatted, action_text, "created file must be canonical");

        let brave = loader::load_card_file(&cards_dir.join("test-character-brave.ron"))
            .expect("file parses");
        assert_eq!(brave.definition.keywords, vec![Keyword::Challenger(2)]);
        let placeholder_names: Vec<&str> =
            brave.definition.abilities.iter().filter_map(AbilityExpr::name).collect();
        assert_eq!(placeholder_names, vec!["TEST TRIGGER", "TEST STATIC"]);
        assert!(brave
            .definition
            .abilities
            .iter()
            .all(|ability| matches!(ability, AbilityExpr::Unencoded { .. })));

        let printings = loader::load_printings_file(&cards_dir.join("sets/set-1-printings.ron"))
            .expect("printings parse");
        let collectors: Vec<&str> =
            printings.printings.iter().map(|entry| entry.collector_number.as_str()).collect();
        assert_eq!(collectors, vec!["007", "008", "009"]);

        let matrix: lorcana_cards::coverage::CoverageMatrix = ron::from_str(
            &std::fs::read_to_string(cards_dir.join("sets/set-1-coverage.ron")).expect("matrix"),
        )
        .expect("matrix parses");
        assert_eq!(entry(&matrix, "test-action").status, Status::Pending);
        assert_eq!(entry(&matrix, "test-character-brave").status, Status::Pending);
        assert_eq!(entry(&matrix, "test-character-plain").status, Status::Encoded);
        assert_eq!(entry(&matrix, "test-character-plain").family.len(), 1);

        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn import_normalizes_stat_glyphs_in_written_texts() {
        // The write path renders the research sources' stat glyphs in the
        // engine's braced notation, so set-2 card files come out consistent
        // with the set-1 corpus convention; a re-import then compares
        // normalized to normalized and reports no glyph drift.
        const CARDS: &str = r#"[
            {"name":"Glyph Action","version":null,"type":["Action"],"cost":2,"inkwell":true,
             "ink":"Ruby","classifications":[],"text":"Gain 1 ◊.","keywords":[],
             "collector_number":"1","rarity":"Common"}
        ]"#;
        const ABILITIES: &str = r#"{"cards":[
            {"fullName":"Glyph Action","rarity":"Common",
             "abilities":[{"type":"static","name":"GLYPHS",
               "effect":"This character gets +2 ¤ for each 1 damage on him."}],
             "effects":["Deal 2 damage to chosen character. ⬡ ⟳"]}
        ]}"#;
        let research_dir = fixture::temp_dir("glyph-normalize");
        let cards_dir = fixture::temp_dir("glyph-normalize-cards");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS, ABILITIES).expect("fixture");

        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("runs");
        assert!(outcome.report.contains("drift findings: 0"), "{}", outcome.report);

        let written = loader::load_card_file(&cards_dir.join("glyph-action.ron")).expect("parses");
        let names: Vec<&str> =
            written.definition.abilities.iter().filter_map(AbilityExpr::name).collect();
        assert_eq!(names, vec!["GLYPHS"]);
        assert!(
            matches!(&written.definition.abilities[0], AbilityExpr::Unencoded { text, .. }
                if text == "This character gets +2 {S} for each 1 damage on him."),
            "{:?}",
            written.definition.abilities[0]
        );
        assert!(
            matches!(&written.definition.effects[0], EffectExpr::Unencoded { text }
                if text == "Deal 2 damage to chosen character. {I} {E}"),
            "{:?}",
            written.definition.effects[0]
        );
        assert_eq!(written.definition.text, "Gain 1 {L}.");

        let re_import = run(&cards_dir, &research_dir, 1, true, false).expect("re-import runs");
        assert!(re_import.report.contains("drift findings: 0"), "{}", re_import.report);
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn re_import_leaves_authored_files_and_matrix_entries_unchanged() {
        let (research_dir, cards_dir) = write_fixture("reimport");
        run(&cards_dir, &research_dir, 1, true, false).expect("initial import");
        author_test_trigger(&cards_dir);
        let authored = std::fs::read_to_string(cards_dir.join("test-character-brave.ron"))
            .expect("authored file");
        let matrix_before: lorcana_cards::coverage::CoverageMatrix = ron::from_str(
            &std::fs::read_to_string(cards_dir.join("sets/set-1-coverage.ron")).expect("matrix"),
        )
        .expect("parses");
        let brave_before = entry(&matrix_before, "test-character-brave").clone();

        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("re-import runs");
        assert_eq!(outcome.exit_code, 0);
        // The authored extra ability has no source counterpart; it is
        // reported for review without failing, and the dropped TEST STATIC
        // is reported as missing.
        assert!(outcome.report.contains("unknown abilities: 1"), "{}", outcome.report);
        assert!(
            outcome.report.contains("? test-character-brave: EXTRA ABILITY"),
            "{}",
            outcome.report
        );
        assert!(outcome.report.contains("missing abilities: 1"), "{}", outcome.report);
        assert!(
            outcome.report.contains("! test-character-brave: TEST STATIC"),
            "{}",
            outcome.report
        );
        assert!(outcome.report.contains("drift findings: 0"), "{}", outcome.report);
        // The authored file is byte-identical; the drift is reported instead.
        assert_eq!(
            std::fs::read_to_string(cards_dir.join("test-character-brave.ron")).expect("file"),
            authored
        );
        // The authored matrix entry is unchanged; only new IDs are appended.
        let matrix_after: lorcana_cards::coverage::CoverageMatrix = ron::from_str(
            &std::fs::read_to_string(cards_dir.join("sets/set-1-coverage.ron")).expect("matrix"),
        )
        .expect("parses");
        assert_eq!(*entry(&matrix_after, "test-character-brave"), brave_before);
        assert_eq!(matrix_after.entries.len(), 3);

        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn check_flags_a_missing_ability_and_writes_nothing() {
        let (research_dir, cards_dir) = write_fixture("check");
        run(&cards_dir, &research_dir, 1, true, false).expect("initial import");
        author_test_trigger(&cards_dir);
        let before = directory_listing(&cards_dir);

        let outcome = run(&cards_dir, &research_dir, 1, false, true).expect("check runs");
        assert_eq!(
            outcome.exit_code, 1,
            "a source ability with no encoding and no placeholder must fail check"
        );
        assert!(
            outcome.report.contains("check failed: 1 missing-ability finding"),
            "{}",
            outcome.report
        );
        assert!(
            outcome.report.contains("! test-character-brave: TEST STATIC"),
            "{}",
            outcome.report
        );
        assert!(
            outcome.report.contains("? test-character-brave: EXTRA ABILITY"),
            "{}",
            outcome.report
        );
        assert_eq!(directory_listing(&cards_dir), before, "check writes no files");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn statistic_drift_is_reported_without_modifying_the_file() {
        let (research_dir, cards_dir) = write_fixture("stat-drift");
        run(&cards_dir, &research_dir, 1, true, false).expect("initial import");
        // Hand-edit: the action's committed cost and text depart from the
        // snapshot — the spec's drift scenario.
        let path = cards_dir.join("test-action.ron");
        let mut file = loader::load_card_file(&path).expect("card file loads");
        file.definition.cost = 4;
        file.definition.text = "Deal 4 damage to chosen character.".to_owned();
        let authored = to_canonical_ron(&file).expect("renders");
        std::fs::write(&path, &authored).expect("write");

        let outcome = run(&cards_dir, &research_dir, 1, false, false).expect("dry-run runs");
        assert_eq!(outcome.exit_code, 0);
        assert!(outcome.report.contains("drift findings: 2"), "{}", outcome.report);
        assert!(
            outcome.report.contains("~ test-action: cost (snapshot 3, committed 4)"),
            "{}",
            outcome.report
        );
        assert!(outcome.report.contains("~ test-action: text"), "{}", outcome.report);
        // The drift is reported, never applied: the authored file survives.
        assert_eq!(std::fs::read_to_string(&path).expect("file"), authored);
        cleanup(&[&research_dir, &cards_dir]);
    }

    /// Every file path under `dir`, recursively, as a comparable set.
    fn directory_listing(dir: &Path) -> BTreeSet<std::path::PathBuf> {
        let mut paths = BTreeSet::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(current) = stack.pop() {
            let entries = std::fs::read_dir(&current).expect("read dir");
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    paths.insert(path);
                }
            }
        }
        paths
    }

    #[test]
    fn unknown_keyword_fails_naming_the_card_and_keyword() {
        let research_dir = fixture::temp_dir("unknown-keyword");
        let cards_dir = fixture::temp_dir("unknown-keyword-cards");
        let abilities = ABILITIES_JSON.replace("Challenger", "Bibble");
        let cards =
            CARDS_JSON.replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[\"Bibble\"]");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, &abilities)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("Bibble"), "{error}");
        assert!(error.contains("Brave"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn disagreeing_keyword_sources_fail_naming_the_card() {
        let research_dir = fixture::temp_dir("keyword-mismatch");
        let cards_dir = fixture::temp_dir("keyword-mismatch-cards");
        // Lorcast lists Rush where LorcanaJSON structures Challenger.
        let cards =
            CARDS_JSON.replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[\"Rush\"]").replace(
                "\"text\":\"TEST TRIGGER",
                "\"text\":\"Rush (They can challenge the turn they're played.)\\nTEST TRIGGER",
            );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("disagree on keywords"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn keyword_missing_from_lorcast_is_accepted() {
        let research_dir = fixture::temp_dir("keyword-omitted");
        let cards_dir = fixture::temp_dir("keyword-omitted-cards");
        // Lorcast omits Challenger entirely; LorcanaJSON structures it.
        let cards = CARDS_JSON.replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[]");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("imports");
        assert!(!outcome.report.contains("disagree"), "{}", outcome.report);
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn lorcast_keyword_absent_from_lorcana_json_still_fails() {
        let research_dir = fixture::temp_dir("keyword-extra");
        let cards_dir = fixture::temp_dir("keyword-extra-cards");
        // Lorcast lists Rush in addition to Challenger; LorcanaJSON has no Rush.
        let cards = CARDS_JSON
            .replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[\"Challenger\",\"Rush\"]")
            .replace(
                "\"text\":\"TEST TRIGGER",
                "\"text\":\"Rush (They can challenge the turn they're played.)\\nTEST TRIGGER",
            );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("disagree on keywords"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn lorcast_lowercase_and_shift_variant_names_are_accepted() {
        let research_dir = fixture::temp_dir("keyword-case");
        let cards_dir = fixture::temp_dir("keyword-case-cards");
        let cards =
            CARDS_JSON.replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[\"challenger\"]");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("imports");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn lorcast_keyword_only_mentioned_in_text_is_ignored() {
        let research_dir = fixture::temp_dir("keyword-mention");
        let cards_dir = fixture::temp_dir("keyword-mention-cards");
        // Lorcast also lists Rush, which the text only mentions in a name.
        let cards = CARDS_JSON
            .replace("\"keywords\":[\"Challenger\"]", "\"keywords\":[\"Challenger\",\"Rush\"]");
        let cards = cards
            .replace("\"text\":\"TEST TRIGGER", "\"text\":\"RUSH HOUR gains Rush.\\nTEST TRIGGER");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let result = run(&cards_dir, &research_dir, 1, true, false);
        assert!(!format!("{result:?}").contains("disagree on keywords"), "{result:?}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn unknown_kind_fails_naming_the_card() {
        let research_dir = fixture::temp_dir("unknown-kind");
        let cards_dir = fixture::temp_dir("unknown-kind-cards");
        let cards = CARDS_JSON
            .replace("\"type\":[\"Character\"],\"cost\":2", "\"type\":[\"Location\"],\"cost\":2");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("unsupported card kind"), "{error}");
        assert!(error.contains("Test Character"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn unknown_classification_fails_naming_the_card_and_value() {
        let research_dir = fixture::temp_dir("unknown-classification");
        let cards_dir = fixture::temp_dir("unknown-classification-cards");
        let cards = CARDS_JSON.replace(
            "\"classifications\":[\"Dreamborn\"]",
            "\"classifications\":[\"Dreamborn\",\"Made-Up\"]",
        );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("unknown classification"), "{error}");
        assert!(error.contains("Made-Up"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    /// Maps the Shift fixture with the same-name reminder's target phrase
    /// replaced by `target`, without writing any card file.
    fn map_shift_card(label: &str, cards_json: &str) -> Result<Vec<super::ImportedCard>, String> {
        let research_dir = fixture::temp_dir(label);
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards_json, SHIFT_ABILITIES_JSON)
            .expect("fixture");
        let mapped =
            super::map_snapshot(&crate::snapshot::load_snapshot(&research_dir, 1).expect("loads"));
        let _ = std::fs::remove_dir_all(&research_dir);
        mapped
    }

    fn shift_keywords(label: &str, target: &str) -> Vec<Keyword> {
        let cards = SHIFT_CARDS_JSON.replace("one of your characters named Test Shift.", target);
        let imported = map_shift_card(label, &cards).expect("maps");
        imported[0].definition.keywords.clone()
    }

    #[test]
    fn same_name_shift_is_derived_from_display_text_without_a_structured_reminder() {
        // The fixture is the real Set 2 shape: printed reminder in the
        // display text, no structured reminder at all.
        assert_eq!(
            shift_keywords("shift-same-name", "one of your characters named Test Shift."),
            vec![Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                target_requirement: ShiftTargetRequirement::SameName,
            }]
        );
    }

    #[test]
    fn classification_shift_is_derived_from_display_text() {
        assert_eq!(
            shift_keywords("shift-classification", "one of your Dreamborn characters."),
            vec![Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                target_requirement: ShiftTargetRequirement::Classification(
                    Classification::from_unchecked("Dreamborn".to_owned()),
                ),
            }]
        );
    }

    #[test]
    fn unrestricted_shift_is_derived_from_display_text() {
        assert_eq!(
            shift_keywords("shift-any", "one of your characters."),
            vec![Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                target_requirement: ShiftTargetRequirement::Any,
            }]
        );
    }

    #[test]
    fn shift_with_ink_symbol_before_the_reminder_is_accepted() {
        // Sets 9-14 print "Shift 2 {I} (…)" with the ink symbol after the value.
        let cards = SHIFT_CARDS_JSON.replace("Shift 2 (You", "Shift 2 {I} (You");
        let imported = map_shift_card("shift-ink-symbol", &cards).expect("maps");
        assert_eq!(
            imported[0].definition.keywords,
            vec![Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                target_requirement: ShiftTargetRequirement::SameName,
            }]
        );
    }

    #[test]
    fn shift_naming_a_different_target_is_a_variant_and_fails() {
        let cards = SHIFT_CARDS_JSON.replace("Shift 2 (You", "Shift 2 {I} (You").replace(
            "one of your characters named Test Shift.",
            "one of your characters named Other Card or Test Shift.",
        );
        let error = map_shift_card("shift-duo", &cards).err().expect("refused");
        assert!(error.contains("Shift variant"), "{error}");
        assert!(error.contains("Test Shift"), "{error}");
    }

    #[test]
    fn unrecognizable_shift_text_fails_naming_the_card() {
        // The template marker is kept but the restriction is not
        // recognizable.
        let cards = SHIFT_CARDS_JSON.replace(
            "one of your characters named Test Shift.",
            "one of your characters or items.",
        );
        let error = map_shift_card("shift-unrecognizable", &cards).err().expect("refused");
        assert!(error.contains("unrecognizable Shift target requirement"), "{error}");
        assert!(error.contains("Test Shift"), "{error}");

        // The template marker itself is missing.
        let cards = SHIFT_CARDS_JSON.replace(
            "on top of one of your characters named Test Shift.",
            "on top of a character you control.",
        );
        let error = map_shift_card("shift-no-marker", &cards).err().expect("refused");
        assert!(error.contains("Shift reminder states no target requirement"), "{error}");
        assert!(error.contains("Test Shift"), "{error}");

        // A reminder-less Shift whose line carries anything beyond the
        // value is not plain Shift and cannot be derived.
        let cards = SHIFT_CARDS_JSON.replace(
            "Shift 2 (You may pay 2 {I} to play this on top of one of your characters named Test Shift.)",
            "Shift Remove 2 ink drops",
        );
        let error = map_shift_card("shift-no-reminder", &cards).err().expect("refused");
        assert!(error.contains("carries no printed reminder"), "{error}");
        assert!(error.contains("Test Shift"), "{error}");
    }

    #[test]
    fn bare_shift_line_without_reminder_is_plain_same_name_shift() {
        for text in ["Shift 2", "Shift 2 {I}", "Shift 2 {I} "] {
            let cards = SHIFT_CARDS_JSON.replace(
                "Shift 2 (You may pay 2 {I} to play this on top of one of your characters named Test Shift.)",
                text,
            );
            let imported = map_shift_card("shift-bare-ok", &cards).expect("maps");
            assert_eq!(
                imported[0].definition.keywords,
                vec![Keyword::Shift {
                    cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                    target_requirement: ShiftTargetRequirement::SameName,
                }],
                "{text:?}"
            );
        }
    }

    #[test]
    fn unknown_classification_in_shift_text_fails_naming_the_card() {
        let cards = SHIFT_CARDS_JSON
            .replace("one of your characters named Test Shift.", "one of your Made-Up characters.");
        let error = map_shift_card("shift-unknown-classification", &cards).err().expect("refused");
        assert!(error.contains("unknown classification"), "{error}");
        assert!(error.contains("Made-Up"), "{error}");
        assert!(error.contains("Test Shift"), "{error}");
    }

    #[test]
    fn resist_imports_with_its_printed_value() {
        let map = |label: &str, cards: &str, abilities: &str| -> Vec<Keyword> {
            let research_dir = fixture::temp_dir(label);
            fixture::write_snapshot(&research_dir.join("set-2"), 2, cards, abilities)
                .expect("fixture");
            let imported = super::map_snapshot(
                &crate::snapshot::load_snapshot(&research_dir, 2).expect("loads"),
            )
            .expect("maps");
            let _ = std::fs::remove_dir_all(&research_dir);
            imported[0].definition.keywords.clone()
        };
        assert_eq!(
            map("resist-one", RESIST_CARDS_JSON, RESIST_ABILITIES_JSON),
            vec![Keyword::Resist(1)]
        );
        let cards = RESIST_CARDS_JSON
            .replace("Resist +1", "Resist +2")
            .replace("reduced by 1.", "reduced by 2.");
        let abilities =
            RESIST_ABILITIES_JSON.replace("\"keywordValueNumber\":1", "\"keywordValueNumber\":2");
        assert_eq!(map("resist-two", &cards, &abilities), vec![Keyword::Resist(2)]);
    }

    #[test]
    fn later_set_keywords_import() {
        let map = |label: &str, cards: &str, abilities: &str| -> Vec<Keyword> {
            let research_dir = fixture::temp_dir(label);
            fixture::write_snapshot(&research_dir.join("set-2"), 2, cards, abilities)
                .expect("fixture");
            let imported = super::map_snapshot(
                &crate::snapshot::load_snapshot(&research_dir, 2).expect("loads"),
            )
            .expect("maps");
            let _ = std::fs::remove_dir_all(&research_dir);
            imported[0].definition.keywords.clone()
        };
        let vanish_cards = RESIST_CARDS_JSON
            .replace("Resist +1 (Damage dealt to this character is reduced by 1.)", "Vanish")
            .replace("\"Resist\"", "\"Vanish\"");
        let vanish_abilities = RESIST_ABILITIES_JSON
            .replace("\"keyword\":\"Resist\",\"keywordValueNumber\":1", "\"keyword\":\"Vanish\"");
        assert_eq!(map("vanish", &vanish_cards, &vanish_abilities), vec![Keyword::Vanish]);
        let together_cards = RESIST_CARDS_JSON
            .replace(
                "Resist +1 (Damage dealt to this character is reduced by 1.)",
                "Sing Together 6",
            )
            .replace("\"Resist\"", "\"Sing Together\"");
        let together_abilities = RESIST_ABILITIES_JSON.replace(
            "\"keyword\":\"Resist\",\"keywordValueNumber\":1",
            "\"keyword\":\"Sing Together\",\"keywordValueNumber\":6",
        );
        assert_eq!(
            map("sing-together", &together_cards, &together_abilities),
            vec![Keyword::SingTogether(6)]
        );
        // Alert and Adventurous carry no value; Alert prints its reminder,
        // Adventurous may print none at all (Set 14).
        for (name, keyword, printed) in [
            (
                "Alert",
                Keyword::Alert,
                "Alert (This character can challenge as if they had Evasive.)",
            ),
            ("Adventurous", Keyword::Adventurous, "Adventurous"),
        ] {
            let cards = RESIST_CARDS_JSON
                .replace("Resist +1 (Damage dealt to this character is reduced by 1.)", printed)
                .replace("\"Resist\"", &format!("\"{name}\""));
            let abilities = RESIST_ABILITIES_JSON.replace(
                "\"keyword\":\"Resist\",\"keywordValueNumber\":1",
                &format!("\"keyword\":\"{name}\""),
            );
            assert_eq!(map(&name.to_lowercase(), &cards, &abilities), vec![keyword]);
        }
    }

    #[test]
    fn keywords_without_a_structured_source_fail_naming_the_card() {
        let research_dir = fixture::temp_dir("keywords-no-source");
        let cards_dir = fixture::temp_dir("keywords-no-source-cards");
        // A card listing keywords but carrying no text and no LorcanaJSON
        // entry would silently import as vanilla. Renaming the structured
        // entry leaves the Plain card with no source to look up.
        let cards = CARDS_JSON
            .replace("\"text\":\"\",\"keywords\":[]", "\"text\":\"\",\"keywords\":[\"Rush\"]");
        let abilities =
            ABILITIES_JSON.replace("Test Character - Plain", "Test Character - Renamed");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, &abilities)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("no LorcanaJSON entry for listed keywords"), "{error}");
        assert!(error.contains("Test Character"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn a_named_static_mentioning_singing_stays_a_placeholder() {
        let research_dir = fixture::temp_dir("sing-lookalike");
        let cards_dir = fixture::temp_dir("sing-lookalike-cards");
        // The generated sing reminder starts with "A character with cost";
        // a named static that merely mentions singing must survive as a
        // placeholder instead of being dropped as the reminder.
        let abilities = ABILITIES_JSON.replace(
            r#""type":"static","effect":"A character with cost 3 or more may sing this song.""#,
            r#""type":"static","name":"TEST SINGER","effect":"This character can sing this song for free.""#,
        );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS_JSON, &abilities)
            .expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("imports");
        let action =
            loader::load_card_file(&cards_dir.join("test-action.ron")).expect("file parses");
        let names: Vec<&str> =
            action.definition.abilities.iter().filter_map(AbilityExpr::name).collect();
        assert_eq!(names, vec!["TEST SINGER"], "the named static must not be dropped");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn a_committed_action_without_its_source_effects_is_reported() {
        // The name-based ability comparison cannot see effects (they have
        // no source names), so total effect loss must surface as drift.
        // The real catalog's actions all keep encoded effects, so this is
        // asserted on the comparison directly.
        let (research_dir, cards_dir) = write_fixture("effects-drift");
        run(&cards_dir, &research_dir, 1, true, false).expect("initial import");
        let committed = loader::load_card_file(&cards_dir.join("test-action.ron"))
            .expect("card file loads")
            .definition;
        let imported = super::map_snapshot(
            &crate::snapshot::load_snapshot(&research_dir, 1).expect("snapshot loads"),
        )
        .expect("maps");
        let action = imported
            .iter()
            .find(|card| card.id.as_str() == "test-action")
            .expect("action imported");

        // With the placeholder present there is no finding.
        let mut drift = Vec::new();
        super::compare_effects(action, &committed, &mut drift);
        assert!(drift.is_empty());

        // With every effect gone the loss is reported.
        let mut emptied = committed.clone();
        emptied.effects.clear();
        super::compare_effects(action, &emptied, &mut drift);
        assert_eq!(drift.len(), 1, "{drift:?}");
        assert_eq!(drift[0].field, "effects");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn set_1_import_reports_no_missing_abilities() {
        // The post-fix gate for the Mickey Mouse – Wayward Sorcerer defect:
        // every source ability in the pinned snapshot is encoded or has a
        // placeholder in the committed catalog.
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let outcome =
            run(&workspace.join("cards"), &workspace.join("research").join("sets"), 1, false, true)
                .expect("check runs");
        assert_eq!(outcome.exit_code, 0, "check must pass against the committed Set 1 catalog");
        assert!(
            outcome.report.contains("check passed: no missing-ability findings"),
            "{}",
            outcome.report
        );
        // The one known hand-corrected text (befuddle) is the only drift.
        assert!(outcome.report.contains("drift findings: 1"), "{}", outcome.report);
        assert!(outcome.report.contains("~ befuddle: text"), "{}", outcome.report);
    }

    fn lorcana_set(json: &str) -> crate::snapshot::LorcanaSet {
        serde_json::from_str(json).expect("valid LorcanaJSON fixture")
    }

    #[test]
    fn duplicate_entries_ignore_reminder_text_and_the_sing_rule() {
        let set = lorcana_set(
            r#"{"cards":[
              {"fullName":"Song - One","rarity":"Rare","abilities":[
                {"type":"static","effect":"A character with cost 3 or more can ⟳ to sing this song for free."},
                {"type":"triggered","name":"X","effect":"Gain Evasive. (Only Evasive can challenge.)"}],
               "effects":["Draw a card. (Reminder.)"]},
              {"fullName":"Song - One","rarity":"Enchanted","abilities":[
                {"type":"triggered","name":"X","effect":"Gain Evasive."}],
               "effects":["Draw a card."]}
            ]}"#,
        );
        let (index, errors) = super::index_lorcana(&set);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(index.len(), 1);
    }

    #[test]
    fn duplicate_entries_with_different_wording_are_all_reported() {
        let set = lorcana_set(
            r#"{"cards":[
              {"fullName":"A - One","rarity":"Rare","effects":["Draw a card."]},
              {"fullName":"A - One","rarity":"Enchanted","effects":["Draw two cards."]},
              {"fullName":"B - Two","rarity":"Rare","effects":["Banish chosen character."]},
              {"fullName":"B - Two","rarity":"Enchanted","effects":["Exert chosen character."]}
            ]}"#,
        );
        let (_, errors) = super::index_lorcana(&set);
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors.iter().all(|e| e.contains("disagree on mechanics")));
    }
}
