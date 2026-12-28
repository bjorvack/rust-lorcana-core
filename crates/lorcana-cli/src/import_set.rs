//! `import-set`: maps a pinned research snapshot to typed definitions and
//! printings, imports them non-destructively, and reports drift and
//! missing abilities.
//!
//! The import writes only unambiguous typed data — identity, names, inks,
//! cost, inkable, kind statistics, classifications, song flag, keywords
//! with values, printings, and `Unencoded` placeholders for every
//! non-keyword ability and action effect — plus the set manifest a set
//! has no manifest for yet, derived from the snapshot's set metadata.
//! Encoded abilities, effects, and play options are never written:
//! existing files, matrix entries, and set manifests are compared against
//! the snapshot and reported, never modified.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::{CoverageEntry, CoverageMatrix, Family, Status};
use lorcana_cards::format::to_canonical_ron;
use lorcana_cards::loader;
use lorcana_core::expression::{
    keyword_reminder_text, AbilityExpr, CardQuery, CardSelection, Chooser, CostExpr, CounterId,
    CounterSelection, Distinctness, EffectExpr, Keyword, KeywordKind, KindFilter, Quantity,
    SelectionVisibility, ShiftTargetRequirement, UnencodedAbilityKind, ValueExpr,
};
use lorcana_core::schema::{
    slug_from_full_name, CardDefinition, CardDefinitionId, CardFile, CardKind, CardName,
    Classification, Ink, InkSet, PrintingEntry, PrintingsFile, Rarity, SchemaVersion, SetDef,
    SetNumber,
};
use lorcana_core::sha256::sha256_hex;
use serde::Deserialize;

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

/// One unsupported vocabulary item or research-source disagreement found
/// while mapping a card. Findings are aggregated across every card and every
/// field of a dry run instead of aborting on the first failure, so the report
/// names all blockers and the change that unblocks each one.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct VocabularyFinding {
    card: String,
    category: &'static str,
    detail: String,
    blocker: &'static str,
}

impl VocabularyFinding {
    fn new(card: &str, category: &'static str, detail: String, blocker: &'static str) -> Self {
        Self { card: card.to_owned(), category, detail, blocker }
    }

    fn render(&self) -> String {
        format!("  ! {}: {} [blocked by {}]", self.card, self.detail, self.blocker)
    }
}

/// The `OpenSpec` change that implements a keyword the typed schema does not
/// yet carry. This classification is offline CLI tooling only; the engine
/// never inspects card text.
fn blocker_for_keyword(name: &str) -> &'static str {
    if name == "Boost" {
        "add-boost-and-card-stacks"
    } else if name.contains("Shift") {
        "add-shift-variants"
    } else {
        "add-later-set-keywords"
    }
}

/// Fallback label used when a card's kind cannot be mapped and therefore
/// has no full name yet.
fn fallback_label(name: &str, version: Option<&str>) -> String {
    match version {
        Some(version) => format!("{name} – {version}"),
        None => name.to_owned(),
    }
}

/// One field-level failure while mapping a card. Every helper returns these
/// instead of aborting, so `map_card` can record all of a card's blockers
/// and still report the rest of the set.
#[derive(Debug, Eq, PartialEq)]
struct CardError {
    category: &'static str,
    detail: String,
    blocker: &'static str,
}

impl CardError {
    fn new(category: &'static str, blocker: &'static str, detail: impl Into<String>) -> Self {
        Self { category, detail: detail.into(), blocker }
    }
}

type CardResult<T> = Result<T, CardError>;

/// Records field-level errors against one card's display label, so helpers
/// can report every blocker on a card rather than stopping at the first.
struct FindingRecorder<'a> {
    label: &'a str,
    findings: &'a mut Vec<VocabularyFinding>,
}

impl FindingRecorder<'_> {
    fn push(&mut self, error: CardError) {
        self.findings.push(VocabularyFinding::new(
            self.label,
            error.category,
            error.detail,
            error.blocker,
        ));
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

/// The set-level metadata of a `LorcanaJSON` setdata payload: the fields
/// the written set manifest derives from. Every pinned snapshot carries
/// it above the `cards` array; the `LorcanaSet` model parses only the
/// cards, so the metadata is read from the same hash-verified bytes here.
#[derive(Deserialize)]
struct SetMetadata {
    /// The set's official number.
    number: u16,
    /// The set's official name.
    name: String,
    /// The set's official release date, `YYYY-MM-DD`.
    #[serde(rename = "releaseDate")]
    release_date: String,
    /// The set's card counts, when the source carries the block.
    #[serde(rename = "cardCounts", default)]
    card_counts: Option<CardCounts>,
}

/// The card-count block of a setdata payload.
#[derive(Deserialize)]
struct CardCounts {
    /// The base gameplay card count, when the source states one.
    base: Option<u32>,
}

/// Loads the setdata metadata for the snapshot directory `dir`.
///
/// `load_snapshot` hash-verified `abilities.json` before the import read
/// it; the digest recorded in `SOURCE.ron` is checked again here so the
/// metadata reaches the import from exactly the verified bytes.
///
/// # Errors
///
/// Returns an error message when the file cannot be read, its digest no
/// longer matches the recorded one, or it carries no usable set metadata.
fn load_set_metadata(dir: &Path, snapshot: &Snapshot) -> Result<SetMetadata, String> {
    let path = dir.join("abilities.json");
    let bytes =
        std::fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let recorded = snapshot
        .source
        .files
        .iter()
        .find(|file| file.name == "abilities.json")
        .ok_or_else(|| format!("{}: the snapshot records no abilities.json", path.display()))?;
    let expected = recorded.sha256.to_ascii_lowercase();
    let actual = sha256_hex(&bytes)?;
    if actual != expected {
        return Err(format!(
            "{}: SHA-256 mismatch (recorded {expected}, found {actual}); refusing to import a modified snapshot",
            path.display()
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("{}: invalid set metadata: {error}", path.display()))
}

/// The set manifest `--write` authors for a set with no manifest yet: the
/// snapshot's set metadata, with the code left unset. The vendor codes
/// disagree for later sets, so a code is authored by hand only where one
/// is verified; the `SET<N>` matrix label covers the gap until then.
///
/// # Errors
///
/// Returns an error message when the metadata's set number differs from
/// the requested set, or the set number is not a valid official set
/// number.
fn derive_set_manifest(set: u16, metadata: &SetMetadata) -> Result<SetDef, String> {
    if metadata.number != set {
        return Err(format!(
            "snapshot metadata records set {}, but set {set} was requested",
            metadata.number
        ));
    }
    Ok(SetDef {
        schema_version: SchemaVersion::CURRENT,
        number: SetNumber::new(set).map_err(|error| format!("set {set}: {error}"))?,
        code: None,
        name: metadata.name.clone(),
        release_date: metadata.release_date.clone(),
        expected_gameplay_cards: metadata.card_counts.as_ref().and_then(|counts| counts.base),
    })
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
    let snapshot_dir = research_root.join(format!("set-{set}"));
    // The set manifest is authored from the snapshot's set metadata, so a
    // snapshot that cannot yield one fails the run before any write.
    let metadata = load_set_metadata(&snapshot_dir, &snapshot)?;
    let derived_manifest = derive_set_manifest(set, &metadata)?;
    let (imported, blockers) = map_snapshot_with_findings(&snapshot);
    let committed = load_committed(cards_dir, set)?;
    let code = set_code(cards_dir, set)?;
    let manifest_path = cards_dir.join("sets").join(format!("set-{set}.ron"));
    let manifest_exists = manifest_path.exists();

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

    let mut report = RunReport {
        set,
        snapshot_dir: &snapshot_dir,
        manifest_path: &manifest_path,
        manifest: if manifest_exists { ManifestState::Present } else { ManifestState::Missing },
        fetched: &snapshot.source.fetched,
        files: &snapshot.source.files,
        code: &code,
        committed_definitions: committed.definitions.len(),
        committed_printings: committed.printings.as_ref().map_or(0, |file| file.printings.len()),
        new_cards,
        printing_additions: printing_additions.len(),
        matrix_additions: matrix_additions.len(),
        written_cards: 0,
        blockers,
        drift,
        missing,
        unknown,
        mode: if check {
            RunMode::Check
        } else if write {
            RunMode::Write
        } else {
            RunMode::DryRun
        },
    };
    let report_text = report.render();
    // Any unsupported vocabulary item aborts the entire run: `--write` must
    // never write a partial catalog, and a dry run must list every blocker
    // with its card named.
    if !report.blockers.is_empty() {
        return Err(report_text);
    }

    if write {
        report.written_cards = apply_writes(
            cards_dir,
            set,
            &committed,
            &report.new_cards,
            &printing_additions,
            &matrix_additions,
            if manifest_exists { None } else { Some(&derived_manifest) },
        )?;
        if !manifest_exists {
            report.manifest = ManifestState::Written;
        }
    }

    let exit_code = i32::from(matches!(report.mode, RunMode::Check) && !report.missing.is_empty());
    let report_text = report.render();
    Ok(ImportOutcome { exit_code, report: report_text })
}

/// Writes the set manifest (when the set has none yet), new card files,
/// printings, and matrix entries after the blocker check has passed.
/// Returns the number of card files created.
fn apply_writes(
    cards_dir: &Path,
    set: u16,
    committed: &Committed,
    new_cards: &[&ImportedCard],
    printing_additions: &[PrintingEntry],
    matrix_additions: &[CoverageEntry],
    manifest: Option<&SetDef>,
) -> Result<usize, String> {
    let mut paths: BTreeSet<PathBuf> = BTreeSet::new();
    for card in new_cards {
        let path = cards_dir.join(format!("{}.ron", card.id));
        if path.exists() || !paths.insert(path.clone()) {
            return Err(format!("{}: refusing to overwrite an existing card file", path.display()));
        }
    }
    std::fs::create_dir_all(cards_dir).map_err(|error| error.to_string())?;
    let sets_dir = cards_dir.join("sets");
    if let Some(manifest) = manifest {
        // The manifest anchors the printings join, so it is authored before
        // anything that pairs with it: a failure here leaves no unpaired
        // printings file behind.
        std::fs::create_dir_all(&sets_dir).map_err(|error| error.to_string())?;
        write_set_manifest(&sets_dir.join(format!("set-{set}.ron")), manifest)?;
    }
    for card in new_cards {
        write_card_file(cards_dir, card)?;
    }
    if !printing_additions.is_empty() || committed.printings.is_none() {
        std::fs::create_dir_all(&sets_dir).map_err(|error| error.to_string())?;
        write_printings(
            &sets_dir.join(format!("set-{set}-printings.ron")),
            committed.printings.as_ref(),
            printing_additions,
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
            None => CoverageMatrix { entries: matrix_additions.to_vec() },
        };
        merged.entries.sort_by(|a, b| a.id.cmp(&b.id));
        write_matrix(
            &sets_dir.join(format!("set-{set}-coverage.ron")),
            committed.matrix_text.as_deref(),
            &merged,
        )?;
    }
    Ok(new_cards.len())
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

/// The state of a set's manifest (`cards/sets/set-N.ron`) for one run.
#[derive(Clone, Copy, Eq, PartialEq)]
enum ManifestState {
    /// The manifest exists; the run reports it and leaves it untouched.
    Present,
    /// No manifest exists; the report names it as a finding and `--write`
    /// authors it from the snapshot.
    Missing,
    /// This run's `--write` authored the manifest from the snapshot.
    Written,
}

/// What one import run observed, rendered as its printed report.
struct RunReport<'a> {
    set: u16,
    snapshot_dir: &'a Path,
    manifest_path: &'a Path,
    manifest: ManifestState,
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
    /// Unsupported vocabulary items, aggregated across every card and field.
    blockers: Vec<VocabularyFinding>,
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
        match self.manifest {
            ManifestState::Present => {
                let _ = writeln!(report, "set manifest: present (left untouched)");
            }
            ManifestState::Missing => {
                let _ = writeln!(
                    report,
                    "set manifest: missing ({}; --write authors it from the snapshot)",
                    self.manifest_path.display()
                );
            }
            ManifestState::Written => {
                let _ = writeln!(report, "set manifest: wrote {}", self.manifest_path.display());
            }
        }
        let _ = writeln!(report, "vocabulary blockers: {}", self.blockers.len());
        let mut by_category: BTreeMap<&'static str, usize> = BTreeMap::new();
        for finding in &self.blockers {
            *by_category.entry(finding.category).or_default() += 1;
        }
        for (category, count) in &by_category {
            let _ = writeln!(report, "  {category}: {count}");
        }
        for finding in &self.blockers {
            let _ = writeln!(report, "{}", finding.render());
        }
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
/// Returns every vocabulary blocker and research-source disagreement,
/// each naming its card, when the snapshot cannot be mapped faithfully.
#[cfg(test)]
pub(crate) fn map_snapshot(snapshot: &Snapshot) -> Result<Vec<ImportedCard>, String> {
    let (imported, blockers) = map_snapshot_with_findings(snapshot);
    if blockers.is_empty() {
        Ok(imported)
    } else {
        Err(blockers.iter().map(VocabularyFinding::render).collect::<Vec<_>>().join("\n"))
    }
}

/// Maps a snapshot while aggregating every unsupported vocabulary item,
/// Shift wording, and research-source disagreement into one deterministic
/// report. Cards with any finding are omitted from `imported`.
fn map_snapshot_with_findings(snapshot: &Snapshot) -> (Vec<ImportedCard>, Vec<VocabularyFinding>) {
    let (lorcana, errors) = index_lorcana(&snapshot.lorcana);
    let mut findings: Vec<VocabularyFinding> =
        errors.iter().map(|error| research_error_finding(error)).collect();
    // Printings of one gameplay card can differ only in punctuation
    // ("We Don’t Talk About Bruno" vs "We Don't Talk About Bruno"); both
    // derive the same definition ID, so they must be one group with both
    // printings rather than two groups colliding at write time.
    let mut groups: BTreeMap<(String, Option<String>), Vec<&LorcastPrinting>> = BTreeMap::new();
    for printing in &snapshot.printings {
        let key = (group_key(&printing.name), printing.version.as_deref().map(group_key));
        groups.entry(key).or_default().push(printing);
    }
    let mut imported = Vec::new();
    for printings in groups.values() {
        let name = &printings[0].name;
        let version = printings[0].version.as_deref();
        if let Some(card) = map_card(name, version, printings, &lorcana, &mut findings) {
            imported.push(card);
        }
    }
    findings.sort();
    findings.dedup();
    (imported, findings)
}

/// Groups printings that derive one definition ID despite cosmetic
/// differences in the research sources' display names.
fn group_key(name: &str) -> String {
    let (name, _) = official_name_override(name, None);
    name.replace('\u{2019}', "'")
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Turns an `index_lorcana` error string ("{card}: {detail}") into a finding
/// attributed to the research data.
fn research_error_finding(error: &str) -> VocabularyFinding {
    let (card, detail) = error.split_once(": ").unwrap_or(("", error));
    VocabularyFinding::new(card, "research data", detail.to_owned(), "research data")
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

/// Maps one printing group into a typed card, recording every field-level
/// blocker instead of returning on the first one. Returns `None` when the
/// group has any finding, so no partial definition is imported.
fn map_card(
    name: &str,
    version: Option<&str>,
    printings: &[&LorcastPrinting],
    lorcana: &BTreeMap<String, &LorcanaCard>,
    findings: &mut Vec<VocabularyFinding>,
) -> Option<ImportedCard> {
    let base = printings[0];
    let (name, version) = official_name_override(name, version);
    let label = fallback_label(name, version);
    let mut recorder = FindingRecorder { label: &label, findings };
    let before = recorder.findings.len();

    let (full_name, kind) = match map_kind(name, version, base) {
        Ok(value) => (Some(value.0), Some(value.1)),
        Err(error) => {
            recorder.push(error);
            (None, None)
        }
    };
    let id = full_name.and_then(|full_name| match CardDefinitionId::from_full_name(&full_name) {
        Ok(id) => Some(id),
        Err(error) => {
            recorder.push(CardError::new(
                "id",
                "research data",
                format!("cannot derive an id: {error}"),
            ));
            None
        }
    });
    let inks = match map_inks(base) {
        Ok(inks) => Some(inks),
        Err(error) => {
            recorder.push(error);
            None
        }
    };
    let source = id.as_ref().and_then(|id| lorcana.get(id.as_str()).copied());
    // Without an ID (because the kind failed) there is no structured entry to
    // look up, so reporting its absence would be a cascading duplicate.
    if id.is_some() && source.is_none() {
        record_missing_source(base, &mut recorder);
    }

    let keywords = source.map_or_else(Vec::new, |card| map_keywords(card, base, &mut recorder));
    let abilities = source.map_or_else(Vec::new, |card| match map_abilities(card) {
        Ok(abilities) => abilities,
        Err(error) => {
            recorder.push(error);
            Vec::new()
        }
    });
    let effects = match (source, &kind) {
        (Some(card), Some(kind)) => match map_effects(card, kind) {
            Ok(effects) => effects,
            Err(error) => {
                recorder.push(error);
                Vec::new()
            }
        },
        _ => Vec::new(),
    };
    let source_ability_names = source.map_or_else(Vec::new, source_ability_names);

    let mapped_printings = map_printings(printings, &mut recorder);
    let collectors = mapped_printings
        .iter()
        .map(|(number, suffix, _, _)| format!("{number:03}{suffix}"))
        .collect();

    let text = if matches!(kind, Some(CardKind::Action { .. })) {
        action_text(base, source)
    } else {
        String::new()
    };
    let classifications = map_classifications(base, &mut recorder);

    if recorder.findings.len() > before {
        return None;
    }
    let (Some(id), Some(inks), Some(kind)) = (id, inks, kind) else {
        return None;
    };
    let printings = mapped_printings
        .into_iter()
        .map(|(number, suffix, _, rarity)| PrintingEntry {
            definition: id.clone(),
            collector_number: format!("{number:03}{suffix}"),
            rarity,
            language: "en".to_owned(),
        })
        .collect();
    Some(ImportedCard {
        id: id.clone(),
        definition: CardDefinition {
            id,
            name: card_name(name, source),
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
            deck_copy_limit: None,
        },
        printings,
        collectors,
        source_ability_names,
    })
}

fn record_missing_source(base: &LorcastPrinting, recorder: &mut FindingRecorder<'_>) {
    if base.text.as_deref().is_some_and(|text| !text.trim().is_empty()) {
        recorder.push(CardError::new(
            "research data",
            "research data",
            "no LorcanaJSON entry for a card with rules text",
        ));
    }
    if !base.keywords.is_empty() {
        recorder.push(CardError::new(
            "research data",
            "research data",
            format!("no LorcanaJSON entry for listed keywords {:?}", base.keywords),
        ));
    }
}

fn source_ability_names(card: &LorcanaCard) -> Vec<String> {
    card.abilities
        .iter()
        .filter(|ability| {
            !is_keyword(ability) && !is_sing_static(ability) && !is_dual_name_static(ability)
        })
        .filter_map(|ability| ability.name.clone())
        .filter(|name| !name.is_empty())
        .collect()
}

/// A printing's parsed collector identity, source printing, and rarity.
type MappedPrinting<'a> = (u32, &'a str, &'a LorcastPrinting, Rarity);

/// Parses, sorts, and validates every printing of a card, recording all
/// collector-number and rarity blockers.
fn map_printings<'a>(
    printings: &[&'a LorcastPrinting],
    recorder: &mut FindingRecorder<'_>,
) -> Vec<MappedPrinting<'a>> {
    let mut sorted: Vec<(u32, &str, &'a LorcastPrinting)> = Vec::new();
    for printing in printings {
        match parse_collector_number(&printing.collector_number) {
            Ok((number, suffix)) => sorted.push((number, suffix, *printing)),
            Err(error) => recorder.push(error),
        }
    }
    sorted.sort_by(|(a, sa, _), (b, sb, _)| (a, sa).cmp(&(b, sb)));
    let mut mapped = Vec::new();
    for (number, suffix, printing) in sorted {
        match map_rarity(&printing.rarity) {
            Ok(rarity) => mapped.push((number, suffix, printing, rarity)),
            Err(error) => recorder.push(error),
        }
    }
    mapped
}

fn map_classifications(
    base: &LorcastPrinting,
    recorder: &mut FindingRecorder<'_>,
) -> Vec<Classification> {
    let mut classifications = Vec::new();
    for value in base.classifications.as_deref().unwrap_or(&[]) {
        let classification = Classification::from_unchecked(value.clone());
        if classification.is_known() {
            classifications.push(classification);
        } else {
            recorder.push(CardError::new(
                "classification",
                "research data",
                format!("unknown classification {value:?}"),
            ));
        }
    }
    classifications
}

/// Official capitalization and spelling corrections over the research
/// source. Returning the official version as well when the slug changes
/// keeps the derived definition ID aligned with `LorcanaJSON`; extended
/// additively when a later set's source data misspells a printed name.
fn official_name_override<'a>(
    name: &'a str,
    version: Option<&'a str>,
) -> (&'a str, Option<&'a str>) {
    match (name, version) {
        ("If it's Not Baroque", None) => ("If It's Not Baroque", None),
        ("Russel", Some("Finding Adventure")) => ("Russell", Some("Finding Adventure")),
        _ => (name, version),
    }
}

/// Parses an official collector number: a decimal prefix plus an optional
/// lowercase alphabetic variant suffix (`4a`, `1f`). Suffixed printings are
/// official print identities, so they are preserved rather than rejected.
fn parse_collector_number(raw: &str) -> CardResult<(u32, &str)> {
    let split = raw.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(raw.len());
    let (digits, suffix) = raw.split_at(split);
    let valid_suffix = suffix.is_empty()
        || (suffix.len() == 1 && suffix.chars().all(|ch| ch.is_ascii_lowercase()));
    match (digits.parse::<u32>(), valid_suffix) {
        (Ok(number), true) => Ok((number, suffix)),
        _ => Err(CardError::new(
            "collector number",
            "research data",
            format!("collector number {raw:?} is not a valid number with optional suffix"),
        )),
    }
}

fn map_kind(
    name: &str,
    version: Option<&str>,
    base: &LorcastPrinting,
) -> CardResult<(String, CardKind)> {
    let types: BTreeSet<&str> = base.card_type.iter().map(String::as_str).collect();
    if types.contains("Character") {
        let version = version.ok_or_else(|| {
            CardError::new("card kind", "research data", "character without a version".to_owned())
        })?;
        let strength = base.strength.ok_or_else(|| {
            CardError::new("card kind", "research data", "character without strength".to_owned())
        })?;
        let willpower = base.willpower.ok_or_else(|| {
            CardError::new("card kind", "research data", "character without willpower".to_owned())
        })?;
        let lore = base.lore.ok_or_else(|| {
            CardError::new("card kind", "research data", "character without lore".to_owned())
        })?;
        Ok((
            format!("{name} \u{2013} {version}"),
            CardKind::Character { version: version.to_owned(), strength, willpower, lore },
        ))
    } else if types.contains("Action") {
        Ok((name.to_owned(), CardKind::Action { song: types.contains("Song") }))
    } else if types == BTreeSet::from(["Item"]) {
        Ok((name.to_owned(), CardKind::Item))
    } else if types == BTreeSet::from(["Location"]) {
        let version = version.ok_or_else(|| {
            CardError::new("card kind", "research data", "location without a version".to_owned())
        })?;
        let move_cost = base.move_cost.ok_or_else(|| {
            CardError::new("card kind", "research data", "location without a move cost".to_owned())
        })?;
        let willpower = base.willpower.ok_or_else(|| {
            CardError::new("card kind", "research data", "location without willpower".to_owned())
        })?;
        // A location's Lore part is optional (CR 5.6.5.4): a location
        // without one prints no Lore and gains none at the Set step
        // (CR 3.2.2.2), which the zero encodes.
        let lore = base.lore.unwrap_or(0);
        Ok((
            format!("{name} \u{2013} {version}"),
            CardKind::Location { version: version.to_owned(), move_cost, willpower, lore },
        ))
    } else {
        Err(CardError::new(
            "card kind",
            "research data",
            format!("unsupported card kind {:?}", base.card_type),
        ))
    }
}

fn map_inks(base: &LorcastPrinting) -> CardResult<InkSet> {
    // Later sets list every ink in `inks`, including dual-ink cards whose
    // `ink` field only carries the primary ink. Sets 1-6 carry only `ink`.
    let names: Vec<&str> = if let Some(inks) = base.inks.as_deref().filter(|inks| !inks.is_empty())
    {
        inks.iter().map(String::as_str).collect()
    } else {
        base.ink.as_deref().into_iter().collect()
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
            other => {
                return Err(CardError::new(
                    "ink",
                    "research data",
                    format!("unknown ink {other:?}"),
                ))
            }
        };
        inks.push(ink);
    }
    InkSet::from_vec(inks)
        .map_err(|error| CardError::new("ink", "research data", format!("invalid inks: {error}")))
}

/// The authoritative updated card text from a `LorcanaJSON` errata entry
/// shaped `Card Text\nPrinted text:\n<printed>\nUpdated text:\n<updated>`.
///
/// Research display text can lag the official errata (Befuddle still
/// carries the pre-errata wording); the updated text wins. The source
/// wraps the text, so its lines are joined back into one paragraph.
fn card_text_errata(card: Option<&LorcanaCard>) -> Option<String> {
    let entry = card?
        .errata
        .iter()
        .find(|entry| entry.starts_with("Card Text\n") && entry.contains("\nUpdated text:\n"))?;
    let updated = entry.split_once("\nUpdated text:\n").map_or("", |(_, updated)| updated);
    Some(updated.lines().collect::<Vec<_>>().join(" "))
}

/// The action's effect text: the source display text minus the generated
/// sing reminders (the song kind's ordinary reminder and the `Sing Together`
/// keyword reminder), with stat glyphs rendered in the engine's braced
/// notation. An official card-text errata replaces the display text.
fn action_text(base: &LorcastPrinting, source: Option<&LorcanaCard>) -> String {
    let errata = card_text_errata(source);
    let text = errata.as_deref().or(base.text.as_deref()).unwrap_or("");
    // Some printings separate the reminder from the ability with " %" on a
    // single line instead of a newline (e.g. A Pirate's Life in Set 4).
    let normalized = text.replace(" %", "\n");
    let lines: Vec<&str> = normalized
        .split('\n')
        .filter(|line| {
            !line.starts_with("(A character with cost") && !line.starts_with("Sing Together ")
        })
        .collect();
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

/// The prefix of the printed reminder static stating a character's
/// additional names.
const DUAL_NAME_REMINDER: &str = "This character counts as being named ";

/// Whether a source static is the dual-name identity reminder rather
/// than a gameplay ability: the reminder maps to `also_named` and never
/// to an ability placeholder — the same generated-never-stored treatment
/// as the sing reminder.
fn is_dual_name_static(ability: &LorcanaAbility) -> bool {
    ability.ability_type == "static"
        && ability.effect.as_deref().is_some_and(|text| text.starts_with(DUAL_NAME_REMINDER))
}

/// The additional names a dual-named character answers to, parsed from
/// its printed reminder ("This character counts as being named both
/// Flotsam and Jetsam."). The names are display identity from the
/// official source; matching stays case-sensitive, so they are kept
/// exactly as the source spells them.
fn dual_names(card: &LorcanaCard) -> Vec<String> {
    let Some(effect) = card
        .abilities
        .iter()
        .find(|ability| is_dual_name_static(ability))
        .and_then(|ability| ability.effect.as_deref())
    else {
        return Vec::new();
    };
    let list =
        effect.strip_prefix(DUAL_NAME_REMINDER).map_or("", |list| list.trim_end_matches('.'));
    let list = list.strip_prefix("both ").unwrap_or(list);
    list.split(',')
        .flat_map(|part| part.split(" and "))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The card's name block: the printed name plus the additional names its
/// official identity reminder states, when the source carries one.
fn card_name(name: &str, source: Option<&LorcanaCard>) -> CardName {
    CardName { name: name.to_owned(), also_named: source.map_or_else(Vec::new, dual_names) }
}

fn map_keywords(
    card: &LorcanaCard,
    base: &LorcastPrinting,
    recorder: &mut FindingRecorder<'_>,
) -> Vec<Keyword> {
    let mut keywords = Vec::new();
    if let Err(error) = check_keyword_sources(card, base) {
        recorder.push(error);
        return keywords;
    }
    for instance in card.abilities.iter().filter(|ability| is_keyword(ability)) {
        let name = instance.keyword.as_deref().unwrap_or("");
        let mapped = match name {
            "Bodyguard" => Ok(Keyword::Bodyguard),
            "Challenger" => keyword_value::<i32>(instance, name).map(Keyword::Challenger),
            "Evasive" => Ok(Keyword::Evasive),
            "Reckless" => Ok(Keyword::Reckless),
            "Resist" => keyword_value::<i32>(instance, name).map(Keyword::Resist),
            "Rush" => Ok(Keyword::Rush),
            "Shift" => map_shift_keyword(instance, base),
            "Singer" => keyword_value::<u32>(instance, name).map(Keyword::Singer),
            "Sing Together" => keyword_value::<u32>(instance, name).map(Keyword::SingTogether),
            "Support" => Ok(Keyword::Support),
            "Vanish" => Ok(Keyword::Vanish),
            "Alert" => Ok(Keyword::Alert),
            "Adventurous" => Ok(Keyword::Adventurous),
            "Ward" => Ok(Keyword::Ward),
            other => Err(CardError::new(
                "keyword",
                blocker_for_keyword(other),
                format!("unknown keyword {other:?}"),
            )),
        };
        match mapped {
            Ok(keyword) => keywords.push(keyword),
            Err(error) => recorder.push(error),
        }
    }
    keywords
}

/// Checks that Lorcast's keyword list agrees with `LorcanaJSON`'s structured
/// keyword abilities when the display text actually prints such a keyword.
fn check_keyword_sources(card: &LorcanaCard, base: &LorcastPrinting) -> CardResult<()> {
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
        return Err(CardError::new(
            "keyword",
            "research data",
            format!(
                "research sources disagree on keywords (Lorcast {listed:?}, LorcanaJSON {structured:?})"
            ),
        ));
    }
    Ok(())
}

fn shift_error(detail: impl Into<String>) -> CardError {
    CardError::new("shift wording", "add-shift-variants", detail)
}

/// Maps a structured `Shift` keyword instance. Ink-cost Shift carries a
/// numeric value; alternative-cost Shift (`Shift: Discard …`,
/// `Shift Remove N ink drops`) has no numeric value and is derived from the
/// printed keyword line, then checked against the generated reminder so no
/// cost qualifier or target word can be silently dropped.
fn map_shift_keyword(instance: &LorcanaAbility, base: &LorcastPrinting) -> CardResult<Keyword> {
    if let Some(value) = instance.keyword_value_number {
        let amount = i32::try_from(value).ok().filter(|amount| *amount > 0).ok_or_else(|| {
            CardError::new(
                "keyword",
                "research data",
                format!("keyword Shift value {value} is not positive"),
            )
        })?;
        return Ok(Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(amount))),
            target_requirement: shift_target_requirement(base)?,
        });
    }
    let full_text = instance.full_text.as_deref().unwrap_or("");
    let normalized = full_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let (cost_text, _) = normalized.split_once(" (").unwrap_or((&normalized, ""));
    let cost = Box::new(parse_alternative_shift_cost(cost_text.trim())?);
    let target_requirement = shift_target_requirement(base)?;
    let keyword = Keyword::Shift { cost, target_requirement };
    let expected = keyword_reminder_text(&keyword, &base.name);
    let printed = base.text.as_deref().unwrap_or("");
    let printed_shift = printed.lines().next().unwrap_or("");
    if printed_shift != expected {
        return Err(shift_error(format!(
            "printed Shift line {printed_shift:?} disagrees with the typed reminder {expected:?}"
        )));
    }
    Ok(keyword)
}

/// Parses the printed keyword line of a non-ink Shift variant into its typed
/// cost. Anything outside the two known Set 4/14 shapes fails loudly.
fn parse_alternative_shift_cost(text: &str) -> CardResult<CostExpr> {
    if let Some(rest) = text.strip_prefix("Shift: Discard ") {
        let (kind, quantity) = parse_discard_phrase(rest.trim())?;
        let query = CardQuery::new(
            lorcana_core::expression::values::Zone::Hand,
            lorcana_core::expression::values::PlayerRef::You,
            kind,
        );
        return Ok(CostExpr::Discard(Box::new(CardSelection {
            query,
            quantity,
            chooser: Chooser::Controller,
            visibility: SelectionVisibility::Public,
            distinct_by: Distinctness::CardInstance,
        })));
    }
    if let Some(rest) = text.strip_prefix("Shift Remove ") {
        let (digits, _) = rest.split_once(" ink drops").ok_or_else(|| {
            shift_error(format!("unrecognizable alternative Shift cost: ({text})"))
        })?;
        let count = digits.parse::<u32>().ok().filter(|count| *count > 0).ok_or_else(|| {
            shift_error(format!("unrecognizable alternative Shift cost: ({text})"))
        })?;
        let counter = CounterId::new("ink_drop")
            .map_err(|_| shift_error("ink_drop is not a valid counter identifier"))?;
        return Ok(CostExpr::RemoveCounters(CounterSelection {
            counter,
            quantity: Quantity::Exactly(count),
        }));
    }
    Err(shift_error(format!("unrecognizable alternative Shift cost: ({text})")))
}

/// Parses `"a song card"`, `"an action card"`, `"2 cards"` and their kind
/// variants into the discarded kind filter and exact quantity.
fn parse_discard_phrase(phrase: &str) -> CardResult<(KindFilter, Quantity)> {
    let parse_kind = |word: &str| -> CardResult<KindFilter> {
        match word {
            "song" => Ok(KindFilter::Song),
            "action" => Ok(KindFilter::Action),
            "character" => Ok(KindFilter::Character),
            "item" => Ok(KindFilter::Item),
            "location" => Ok(KindFilter::Location),
            other => Err(shift_error(format!("unrecognizable Shift discard kind {other:?}"))),
        }
    };
    if phrase == "a card" {
        return Ok((KindFilter::Any, Quantity::Exactly(1)));
    }
    if let Some(rest) = phrase.strip_prefix("an ") {
        if let Some(rest) = rest.strip_suffix(" card") {
            return Ok((parse_kind(rest)?, Quantity::Exactly(1)));
        }
    }
    if let Some(rest) = phrase.strip_prefix("a ") {
        if let Some(rest) = rest.strip_suffix(" card") {
            return Ok((parse_kind(rest)?, Quantity::Exactly(1)));
        }
    }
    let (digits, rest) = phrase.split_once(' ').unwrap_or((phrase, ""));
    if let Ok(count) = digits.parse::<u32>() {
        if count > 0 {
            let kind = match rest {
                "cards" => KindFilter::Any,
                rest => {
                    let Some(kind) = rest.strip_suffix(" cards") else {
                        return Err(shift_error(format!(
                            "unrecognizable Shift discard phrase {phrase:?}"
                        )));
                    };
                    parse_kind(kind)?
                }
            };
            return Ok((kind, Quantity::Exactly(count)));
        }
    }
    Err(shift_error(format!("unrecognizable Shift discard phrase {phrase:?}")))
}

/// The Shift target requirement stated by the display text's printed
/// reminder: "…on top of one of your characters named X" is same-name,
/// "…named A or B" accepts either name, "…on top of one of your
/// `<classification>` characters" restricts by classification, and a bare
/// "…on top of one of your characters" accepts any target. Anything else
/// fails the import rather than guessing; the structured source's reminder is
/// never consulted.
fn shift_target_requirement(base: &LorcastPrinting) -> CardResult<ShiftTargetRequirement> {
    let text = base.text.as_deref().unwrap_or("");
    let Some(reminder) =
        printed_shift_reminder(text).or_else(|| printed_alternative_shift_reminder(text))
    else {
        // Sets 9-14 often print the keyword alone ("Shift 5 {I}"). A bare
        // `Shift N` line is plain Shift, whose rule is the same-name target;
        // anything else without a reminder cannot be derived and fails.
        return if has_bare_shift_line(text) {
            Ok(ShiftTargetRequirement::SameName)
        } else {
            Err(shift_error("Shift display text carries no printed reminder"))
        };
    };
    // Whitespace-normalized so a line-wrapped reminder still parses.
    let reminder = reminder.split_whitespace().collect::<Vec<_>>().join(" ");
    let tail = reminder
        .split_once("on top of one of your ")
        .map(|(_, tail)| tail.trim_end_matches(['.', ' ']))
        .ok_or_else(|| {
            shift_error(format!("Shift reminder states no target requirement: ({reminder})"))
        })?;
    if let Some(named) = tail.strip_prefix("characters named ") {
        if named.contains(" or ") {
            let names = named.split(" or ").map(str::trim).collect::<Vec<_>>();
            if names.len() == 2 && names.iter().all(|name| !name.is_empty()) {
                return Ok(ShiftTargetRequirement::Named(
                    names.into_iter().map(str::to_owned).collect(),
                ));
            }
            return Err(shift_error(format!(
                "unrecognizable Shift target requirement: ({reminder})"
            )));
        }
        // The name itself is not carried: the requirement compares the
        // target against the shifted card's name at play time. That is only
        // faithful when the reminder names this very card; "named A, one
        // named B, or one of each" is a Duo Shift variant and must not be
        // read as plain same-name.
        if !same_card_name(named, &base.name) {
            return Err(shift_error(format!(
                "Shift names a different target than the card (a Shift variant, not plain Shift N): ({reminder})"
            )));
        }
        return Ok(ShiftTargetRequirement::SameName);
    }
    if let Some((value, "")) = tail.split_once(" characters") {
        let classification = Classification::from_unchecked(value.to_owned());
        if !classification.is_known() {
            return Err(CardError::new(
                "classification",
                "research data",
                format!("unknown classification {value:?}"),
            ));
        }
        return Ok(ShiftTargetRequirement::Classification(classification));
    }
    if tail == "characters" {
        return Ok(ShiftTargetRequirement::Any);
    }
    Err(CardError::new(
        "shift wording",
        "add-shift-variants",
        format!("unrecognizable Shift target requirement: ({reminder})"),
    ))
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

/// The parenthesized reminder of a non-ink Shift line
/// (`Shift: Discard … (…)` or `Shift Remove … (…)` on the first printed line).
fn printed_alternative_shift_reminder(text: &str) -> Option<&str> {
    let line = text.lines().next()?;
    if !line.starts_with("Shift: ") && !line.starts_with("Shift Remove ") {
        return None;
    }
    let start = line.find(" (")? + 2;
    let end = start + line[start..].find(')')?;
    Some(&line[start..end])
}

/// The printed value of a keyword instance; keyword parameters are
/// positive by schema bounds.
fn keyword_value<T>(instance: &LorcanaAbility, keyword: &str) -> CardResult<T>
where
    T: TryFrom<i64>,
    T::Error: fmt::Display,
{
    let value = instance.keyword_value_number.ok_or_else(|| {
        // LorcanaJSON models alternative-cost Shift variants as `Shift` with
        // no numeric value; they belong to `add-shift-variants`.
        let blocker = if keyword == "Shift" { "add-shift-variants" } else { "research data" };
        CardError::new("keyword", blocker, format!("keyword {keyword} without a printed value"))
    })?;
    if value <= 0 {
        return Err(CardError::new(
            "keyword",
            "research data",
            format!("keyword {keyword} value {value} is not positive"),
        ));
    }
    T::try_from(value).map_err(|error| {
        CardError::new(
            "keyword",
            "research data",
            format!("keyword {keyword} value {value}: {error}"),
        )
    })
}

fn map_abilities(card: &LorcanaCard) -> CardResult<Vec<AbilityExpr>> {
    let mut abilities = Vec::new();
    for instance in &card.abilities {
        if is_keyword(instance) || is_sing_static(instance) || is_dual_name_static(instance) {
            continue;
        }
        let kind = match instance.ability_type.as_str() {
            "triggered" => UnencodedAbilityKind::Triggered,
            "activated" => UnencodedAbilityKind::Activated,
            "static" => UnencodedAbilityKind::Static,
            "replacement" => UnencodedAbilityKind::Replacement,
            other => {
                return Err(CardError::new(
                    "ability type",
                    "research data",
                    format!("unknown ability type {other:?}"),
                ))
            }
        };
        abilities.push(AbilityExpr::Unencoded {
            name: instance.name.clone().unwrap_or_default(),
            kind,
            // The full printed line minus its name: the bare `effect` field
            // drops the printed activation cost ("FOREST'S GIFT ⟳ — Deal 1
            // damage…" would import as "Deal 1 damage…"), and the cost is
            // printed text the templates must see. Falls back to the bare
            // effect when the full line does not carry the name.
            text: instance
                .full_text
                .as_deref()
                .and_then(|full| text_after_name(full, instance.name.as_deref()))
                .or_else(|| instance.effect.clone())
                .map(|text| collapse_whitespace(&braced_symbols(&text)))
                .unwrap_or_default(),
        });
    }
    Ok(abilities)
}

/// The printed line after the ability's name, keeping the activation-cost
/// prefix. The name must head the line (case-sensitively, as the research
/// prints it); anything else returns `None` so the caller falls back to the
/// bare effect field.
pub(crate) fn text_after_name(full: &str, name: Option<&str>) -> Option<String> {
    let name = name?.trim();
    if name.is_empty() {
        return None;
    }
    let rest = full.strip_prefix(name)?.trim_start();
    Some(rest.to_owned())
}

fn map_effects(card: &LorcanaCard, kind: &CardKind) -> CardResult<Vec<EffectExpr>> {
    let effects = card.effects.as_deref().unwrap_or(&[]);
    if effects.is_empty() {
        return Ok(Vec::new());
    }
    if !matches!(kind, CardKind::Action { .. }) {
        return Err(CardError::new(
            "effects",
            "research data",
            "non-action research entry carries action effects".to_owned(),
        ));
    }
    Ok(effects.iter().map(|text| EffectExpr::Unencoded { text: braced_symbols(text) }).collect())
}

fn map_rarity(source: &str) -> CardResult<Rarity> {
    match source {
        "Common" => Ok(Rarity::Common),
        "Uncommon" => Ok(Rarity::Uncommon),
        "Rare" => Ok(Rarity::Rare),
        "Super_rare" => Ok(Rarity::SuperRare),
        "Legendary" => Ok(Rarity::Legendary),
        "Enchanted" => Ok(Rarity::Enchanted),
        "Epic" => Ok(Rarity::Epic),
        "Iconic" => Ok(Rarity::Iconic),
        other => {
            Err(CardError::new("rarity", "research data", format!("unknown rarity {other:?}")))
        }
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
        (
            CardKind::Location { version: sv, move_cost: sm, willpower: sw, lore: sl },
            CardKind::Location { version: cv, move_cost: cm, willpower: cw, lore: cl },
        ) => {
            drift_if(drift, card, "version", sv, cv);
            drift_if(drift, card, "move_cost", sm, cm);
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

/// Writes a new set manifest in the canonical committed shape. An existing
/// manifest is refused: committed set data is never rewritten.
fn write_set_manifest(path: &Path, manifest: &SetDef) -> Result<(), String> {
    if path.exists() {
        return Err(format!("{}: refusing to overwrite an existing set manifest", path.display()));
    }
    let mut text = to_canonical_ron(manifest)?;
    // The committed manifests end with a newline after the closing paren;
    // the canonical renderer does not add one.
    text.push('\n');
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn write_printings(
    path: &Path,
    existing: Option<&PrintingsFile>,
    additions: &[PrintingEntry],
) -> Result<(), String> {
    let mut entries: Vec<PrintingEntry> =
        existing.map(|file| file.printings.clone()).unwrap_or_default();
    entries.extend(additions.iter().cloned());
    // The file is sorted by numeric collector number then optional variant
    // suffix; a hand-authored non-numeric number would otherwise sort
    // silently to the end.
    let mut keyed: Vec<(u32, String, PrintingEntry)> = Vec::new();
    for entry in entries {
        let (number, suffix) =
            parse_collector_number(&entry.collector_number).map_err(|error| {
                format!(
                    "{}: printing {} of {}: {}",
                    path.display(),
                    entry.collector_number,
                    entry.definition,
                    error.detail
                )
            })?;
        keyed.push((number, suffix.to_owned(), entry));
    }
    keyed.sort_by(|(number_a, suffix_a, entry_a), (number_b, suffix_b, entry_b)| {
        (number_a, suffix_a)
            .cmp(&(number_b, suffix_b))
            .then_with(|| entry_a.definition.cmp(&entry_b.definition))
    });
    let file = PrintingsFile {
        schema_version: SchemaVersion::CURRENT,
        printings: keyed.into_iter().map(|(_, _, entry)| entry).collect(),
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
    use lorcana_cards::diagnostics::DiagnosticCode;
    use lorcana_cards::format::{format_card_file_text, to_canonical_ron};
    use lorcana_cards::loader;
    use lorcana_cards::registry::{CardRegistry, Strictness};
    use lorcana_core::expression::{
        AbilityExpr, ConditionTiming, CostExpr, EffectExpr, Keyword, PlayerRef,
        ShiftTargetRequirement, TriggerExpr, TriggeredAbility, UsagePolicy, ValueExpr,
    };
    use lorcana_core::schema::{CardKind, Classification, Ink, Rarity};

    use super::{
        action_text, card_text_errata, dual_names, map_abilities, map_rarity, map_shift_keyword,
        run,
    };
    use crate::snapshot::{fixture, LorcanaAbility, LorcanaCard, LorcastPrinting};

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

    // The setdata metadata above `cards` feeds the written set manifest.
    const ABILITIES_JSON: &str = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":3},"cards":[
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

    /// One vanilla location: the drift checker must compare each printed
    /// location field individually instead of lumping the whole kind into
    /// the catch-all mismatch (a Set 4 regression the opaque `kind`
    /// finding hid).
    const LOCATION_CARDS_JSON: &str = r#"[
        {"name":"Test Location","version":"Quiet Corner","type":["Location"],"cost":2,
         "inkwell":true,"ink":"Sapphire","classifications":[],
         "move_cost":2,"willpower":7,"lore":0,
         "text":"","keywords":[],"collector_number":"12","rarity":"Common"}
    ]"#;

    const LOCATION_ABILITIES_JSON: &str = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":1},"cards":[
            {"fullName":"Test Location - Quiet Corner","rarity":"Common","abilities":[],"effects":[]}
        ]}"#;

    /// One action whose Lorcast display text lags an official card-text
    /// errata, and one dual-named character carrying the printed identity
    /// reminder static.
    const ERRATA_CARDS_JSON: &str = r#"[
        {"name":"Test Errata","version":null,"type":["Action"],"cost":2,"inkwell":true,
         "ink":"Amber","classifications":[],
         "text":"Return a character with cost 1 or less to their player's hand.",
         "keywords":[],"collector_number":"13","rarity":"Common"},
        {"name":"Test Twins","version":"Duo","type":["Character"],"cost":3,"inkwell":true,
         "ink":"Steel","classifications":[],
         "strength":2,"willpower":2,"lore":1,
         "text":"","keywords":[],"collector_number":"14","rarity":"Common"}
    ]"#;

    const ERRATA_ABILITIES_JSON: &str = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":2},"cards":[
        {"fullName":"Test Errata","rarity":"Common","abilities":[],
         "effects":["Return chosen character with cost 1 or less to\ntheir player's hand."],
         "errata":["Card Text\nPrinted text:\nReturn a character with cost 1 or less to their player's hand.\nUpdated text:\nReturn chosen character with cost 1 or less to their player's hand."]},
        {"fullName":"Test Twins - Duo","rarity":"Common",
         "abilities":[{"type":"static","effect":"This character counts as being named both Test One and Test Two."}],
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
        assert_eq!(map_rarity("Epic"), Ok(Rarity::Epic));
        assert_eq!(map_rarity("Iconic"), Ok(Rarity::Iconic));
        assert_eq!(map_rarity("Enchanted"), Ok(Rarity::Enchanted));
        assert!(map_rarity("Mythic").unwrap_err().detail.contains("unknown rarity"));
    }

    fn shift_printing(name: &str, first_line: &str) -> LorcastPrinting {
        let json = serde_json::json!({
            "name": name,
            "version": null,
            "type": ["Character"],
            "cost": 4,
            "inkwell": false,
            "ink": "Amethyst",
            "classifications": [],
            "strength": 2,
            "willpower": 4,
            "lore": 2,
            "text": first_line,
            "keywords": ["Shift"],
            "collector_number": "1",
            "rarity": "Rare"
        });
        serde_json::from_value(json).expect("valid printing fixture")
    }

    fn shift_instance(full_text: &str) -> LorcanaAbility {
        let json = serde_json::json!({
            "type": "keyword",
            "keyword": "Shift",
            "keywordValueNumber": null,
            "fullText": full_text
        });
        serde_json::from_value(json).expect("valid keyword fixture")
    }

    #[test]
    fn map_shift_keyword_derives_alternative_costs_and_named_targets() {
        use lorcana_core::expression::{CounterId, CounterSelection, KindFilter, Quantity};

        let cases = [
            (
                "Ursula",
                "Shift: Discard a song card (You may discard a song card to play this on top of one of your characters named Ursula.)",
                KindFilter::Song,
                1,
            ),
            (
                "Diablo",
                "Shift: Discard an action card (You may discard an action card to play this on top of one of your characters named Diablo.)",
                KindFilter::Action,
                1,
            ),
            (
                "Li Shang",
                "Shift: Discard a character card (You may discard a character card to play this on top of one of your characters named Li Shang.)",
                KindFilter::Character,
                1,
            ),
            (
                "Olaf",
                "Shift: Discard an item card (You may discard an item card to play this on top of one of your characters named Olaf.)",
                KindFilter::Item,
                1,
            ),
            (
                "Aladdin",
                "Shift: Discard a location card (You may discard a location card to play this on top of one of your characters named Aladdin.)",
                KindFilter::Location,
                1,
            ),
        ];
        for (name, line, kind, count) in cases {
            let keyword = map_shift_keyword(&shift_instance(line), &shift_printing(name, line))
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let Keyword::Shift { cost, target_requirement } = keyword else {
                panic!("{name}: expected Shift keyword");
            };
            assert_eq!(target_requirement, ShiftTargetRequirement::SameName);
            let CostExpr::Discard(selection) = cost.as_ref() else {
                panic!("{name}: expected discard cost, got {cost:?}");
            };
            assert_eq!(selection.query.card_type, kind);
            assert_eq!(selection.quantity, Quantity::Exactly(count));
        }

        let line = "Shift: Discard 2 cards (You may discard 2 cards to play this on top of one of your characters named Flotsam or Jetsam.)";
        let keyword =
            map_shift_keyword(&shift_instance(line), &shift_printing("Flotsam & Jetsam", line))
                .unwrap_or_else(|error| panic!("Flotsam & Jetsam: {error:?}"));
        let Keyword::Shift { cost, target_requirement } = keyword else {
            panic!("expected Shift keyword");
        };
        assert_eq!(
            target_requirement,
            ShiftTargetRequirement::Named(vec!["Flotsam".to_owned(), "Jetsam".to_owned()])
        );
        let CostExpr::Discard(selection) = cost.as_ref() else {
            panic!("expected discard cost, got {cost:?}");
        };
        assert_eq!(selection.query.card_type, KindFilter::Any);
        assert_eq!(selection.quantity, Quantity::Exactly(2));

        let line = "Shift Remove 2 ink drops (You may remove 2 ink drops to play this on top of one of your characters named Baymax.)";
        let keyword = map_shift_keyword(&shift_instance(line), &shift_printing("Baymax", line))
            .unwrap_or_else(|error| panic!("Baymax: {error:?}"));
        let Keyword::Shift { cost, .. } = keyword else {
            panic!("expected Shift keyword");
        };
        assert_eq!(
            cost.as_ref(),
            &CostExpr::RemoveCounters(CounterSelection {
                counter: CounterId::new("ink_drop").expect("valid id"),
                quantity: Quantity::Exactly(2),
            })
        );
    }

    #[test]
    fn map_shift_keyword_refuses_unknown_variants_and_mismatched_reminders() {
        // A qualifier the typed cost cannot carry (non-character) must not
        // be silently reduced to plain "a card".
        let line = "Shift: Discard a non-character card (You may discard a non-character card to play this on top of one of your characters named Ursula.)";
        let error = map_shift_keyword(&shift_instance(line), &shift_printing("Ursula", line))
            .expect_err("non-character qualifier must refuse");
        assert_eq!(error.blocker, "add-shift-variants");

        // Duo / Combo / Temporary Shift wordings stay blockers.
        let duo = "Duo Shift 2 (You may pay 2 {I} to play this on top of two of your characters named Flotsam, one named Jetsam, or one of each.)";
        let error =
            map_shift_keyword(&shift_instance(duo), &shift_printing("Flotsam & Jetsam", duo))
                .expect_err("Duo Shift must refuse");
        assert_eq!(error.blocker, "add-shift-variants");

        // A card whose printed reminder disagrees with the typed keyword is
        // a research disagreement, not a Silent downgrade.
        let line = "Shift: Discard a song card (You may discard a song card to play this on top of one of your characters named Ursula.)";
        let other = "Shift: Discard 2 cards (You may discard 2 cards to play this on top of one of your characters named Ursula.)";
        let error = map_shift_keyword(&shift_instance(line), &shift_printing("Ursula", other))
            .expect_err("mismatched reminder must refuse");
        assert_eq!(error.blocker, "add-shift-variants");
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

    /// The hand-authored manifest shape a written manifest must match: the
    /// committed `cards/sets/set-N.ron` layout with the code left unset,
    /// exactly as the probe's hand-authored later-set manifests carry it.
    #[test]
    fn write_authors_the_set_manifest_in_the_hand_authored_shape() {
        let (research_dir, cards_dir) = write_fixture("manifest-shape");
        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("runs");
        assert!(outcome.report.contains("set manifest: wrote"), "{}", outcome.report);

        let path = cards_dir.join("sets").join("set-1.ron");
        let text = std::fs::read_to_string(&path).expect("manifest file");
        assert_eq!(
            text,
            "SetDef(\n    schema_version: 2,\n    number: 1,\n    code: None,\n    name: \"Test Set\",\n    release_date: \"2024-01-01\",\n    expected_gameplay_cards: Some(3),\n)\n",
            "the written manifest must match the hand-authored shape byte-for-byte"
        );
        let manifest = loader::load_set_manifest(&path).expect("manifest parses");
        assert_eq!(manifest.number.get(), 1);
        assert_eq!(manifest.code, None);
        assert_eq!(manifest.name, "Test Set");
        assert_eq!(manifest.release_date, "2024-01-01");
        assert_eq!(manifest.expected_gameplay_cards, Some(3));
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn written_set_loads_as_a_catalog_with_membership() {
        let (research_dir, cards_dir) = write_fixture("manifest-loads");
        run(&cards_dir, &research_dir, 1, true, false).expect("write");

        // The probe's measured failure: a written catalog without its
        // manifest refused to load with 1051 MissingPrinting plus 6
        // UnknownSetReference diagnostics across six sets.
        let (files, manifests, printings) = crate::load_corpus(&cards_dir).expect("corpus loads");
        let registry =
            CardRegistry::build_with(&files, &manifests, &printings, Strictness::Lenient)
                .expect("the written catalog loads without a hand-authored manifest");
        assert!(registry.set(1).is_some_and(|set| set.name == "Test Set"));
        let membership: Vec<String> =
            registry.printings_in_set(1).map(|(definition, _)| definition.id.to_string()).collect();
        assert_eq!(membership, ["test-action", "test-character-brave", "test-character-plain"]);

        // The negative control: without the manifest the printings join
        // fails exactly as the probe measured.
        std::fs::remove_file(cards_dir.join("sets").join("set-1.ron")).expect("remove manifest");
        let error = CardRegistry::build_with(&files, &[], &printings, Strictness::Lenient)
            .expect_err("a manifest-less catalog refuses to load");
        assert!(
            error.iter().any(|diagnostic| diagnostic.code == DiagnosticCode::UnknownSetReference),
            "{error:?}"
        );
        assert!(
            error.iter().any(|diagnostic| diagnostic.code == DiagnosticCode::MissingPrinting),
            "{error:?}"
        );
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn re_running_write_leaves_an_existing_manifest_untouched() {
        let (research_dir, cards_dir) = write_fixture("manifest-idempotence");
        run(&cards_dir, &research_dir, 1, true, false).expect("first write");
        let manifest_path = cards_dir.join("sets").join("set-1.ron");
        let authored = std::fs::read_to_string(&manifest_path).expect("manifest");

        // The re-run is idempotent: the manifest is reported, not rewritten,
        // and no new card files appear.
        let re_run = run(&cards_dir, &research_dir, 1, true, false).expect("re-run");
        assert!(re_run.report.contains("set manifest: present"), "{}", re_run.report);
        assert!(re_run.report.contains("wrote 0 card files"), "{}", re_run.report);
        assert_eq!(std::fs::read_to_string(&manifest_path).expect("manifest"), authored);

        // A hand-authored manifest that departs from the derivation (a
        // verified code, a different name) is still never modified.
        let hand_authored = "SetDef(\n    schema_version: 2,\n    number: 1,\n    code: Some(\"tst\"),\n    name: \"Hand Authored\",\n    release_date: \"2024-01-01\",\n    expected_gameplay_cards: None,\n)\n";
        std::fs::write(&manifest_path, hand_authored).expect("hand-author");
        let third = run(&cards_dir, &research_dir, 1, true, false).expect("third run");
        assert!(third.report.contains("set manifest: present"), "{}", third.report);
        assert_eq!(std::fs::read_to_string(&manifest_path).expect("manifest"), hand_authored);
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn dry_run_and_check_report_a_missing_manifest_as_a_finding() {
        let (research_dir, cards_dir) = write_fixture("manifest-finding");
        let dry = run(&cards_dir, &research_dir, 1, false, false).expect("dry run");
        assert!(dry.report.contains("set manifest: missing"), "{}", dry.report);
        assert!(dry.report.contains("set-1.ron"), "{}", dry.report);

        let checked = run(&cards_dir, &research_dir, 1, false, true).expect("check");
        assert!(checked.report.contains("set manifest: missing"), "{}", checked.report);
        assert!(!cards_dir.exists(), "reporting writes no files");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn action_text_strips_both_ordinary_and_sing_together_reminders() {
        let printing: LorcastPrinting = serde_json::from_str(
            r#"{
                "name": "Look at This Family",
                "type": ["Action", "Song"],
                "cost": 7,
                "inkwell": true,
                "text": "Sing Together 7 (Any number of your or your teammates' characters with total cost 7 or more may {E} to sing this song for free.)\nLook at the top 5 cards of your deck.",
                "collector_number": "128",
                "rarity": "Common"
            }"#,
        )
        .expect("printing");
        assert_eq!(action_text(&printing, None), "Look at the top 5 cards of your deck.");

        let ordinary: LorcastPrinting = serde_json::from_str(
            r#"{
                "name": "Be Prepared",
                "type": ["Action", "Song"],
                "cost": 7,
                "inkwell": false,
                "text": "(A character with cost 7 or more can {E} to sing this song for free.)\nBanish all characters.",
                "collector_number": "001",
                "rarity": "Rare"
            }"#,
        )
        .expect("ordinary printing");
        assert_eq!(action_text(&ordinary, None), "Banish all characters.");

        let percent_separated: LorcastPrinting = serde_json::from_str(
            r#"{
                "name": "A Pirate's Life",
                "type": ["Action", "Song"],
                "cost": 6,
                "inkwell": true,
                "text": "Sing Together 6 (Any number of your or your teammates' characters with total cost 6 or more may {E} to sing this song for free.) %Each opponent loses 2 lore. You gain 2 lore.",
                "collector_number": "128",
                "rarity": "Rare"
            }"#,
        )
        .expect("percent-separated printing");
        assert_eq!(
            action_text(&percent_separated, None),
            "Each opponent loses 2 lore. You gain 2 lore."
        );
    }

    #[test]
    fn action_text_prefers_the_errata_updated_text_over_stale_display_text() {
        let printing: LorcastPrinting = serde_json::from_str(
            r#"{
                "name": "Befuddle",
                "type": ["Action"],
                "cost": 1,
                "inkwell": true,
                "text": "Return a character or item with cost 2 or less to their player's hand.",
                "collector_number": "10",
                "rarity": "Common"
            }"#,
        )
        .expect("printing");
        let source: LorcanaCard = serde_json::from_str(
            r#"{
                "fullName": "Befuddle",
                "rarity": "Common",
                "abilities": [],
                "errata": [
                    "Card Text\nPrinted text:\nReturn a character or item with cost 2 or less to their player's hand.\nUpdated text:\nReturn chosen character or item with cost 2 or less to their player's hand."
                ]
            }"#,
        )
        .expect("source");
        assert_eq!(
            action_text(&printing, Some(&source)),
            "Return chosen character or item with cost 2 or less to their player's hand."
        );
        // A flavor-text errata does not touch the display text.
        let flavor: LorcanaCard = serde_json::from_str(
            r#"{"fullName":"Work Together","rarity":"Common","abilities":[],
                "errata":["FT\nCorrect Text:\nPacha: \"Put your whole back into it!\""]}"#,
        )
        .expect("flavor source");
        assert_eq!(card_text_errata(Some(&flavor)), None);
    }

    #[test]
    fn dual_names_parse_the_printed_identity_reminder() {
        let card: LorcanaCard = serde_json::from_str(
            r#"{
                "fullName": "Flotsam & Jetsam - Entangling Eels",
                "rarity": "Uncommon",
                "abilities": [
                    {"type": "keyword", "keyword": "Shift"},
                    {"type": "static", "effect": "This character counts as being named both Flotsam and Jetsam."}
                ]
            }"#,
        )
        .expect("card");
        assert_eq!(dual_names(&card), ["Flotsam", "Jetsam"]);
        // The reminder is identity, not a gameplay ability: it never
        // becomes a placeholder alongside the keyword instance.
        let abilities = map_abilities(&card).expect("maps");
        assert!(abilities.is_empty(), "no placeholder expected: {abilities:?}");

        let single: LorcanaCard = serde_json::from_str(
            r#"{"fullName":"X","rarity":"Common","abilities":[
                {"type":"static","effect":"This character counts as being named Merlin."}]}"#,
        )
        .expect("single");
        assert_eq!(dual_names(&single), ["Merlin"]);

        let trio: LorcanaCard = serde_json::from_str(
            r#"{"fullName":"X","rarity":"Common","abilities":[
                {"type":"static","effect":"This character counts as being named A, B, and C."}]}"#,
        )
        .expect("trio");
        assert_eq!(dual_names(&trio), ["A", "B", "C"]);

        let plain: LorcanaCard =
            serde_json::from_str(r#"{"fullName":"X","rarity":"Common","abilities":[]}"#)
                .expect("plain");
        let names = dual_names(&plain);
        assert!(names.is_empty(), "no reminder, no additional names: {names:?}");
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
        const ABILITIES: &str = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":1},"cards":[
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

    #[test]
    fn location_drift_names_the_differing_fields_not_the_kind() {
        let research_dir = fixture::temp_dir("location-drift");
        let cards_dir = fixture::temp_dir("location-drift-cards");
        fixture::write_snapshot(
            &research_dir.join("set-1"),
            1,
            LOCATION_CARDS_JSON,
            LOCATION_ABILITIES_JSON,
        )
        .expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("initial import");
        // Hand-edit: the committed location's version casing and move cost
        // depart from the snapshot. Regression: locations used to fall
        // through to the catch-all arm, reporting an opaque `kind` finding
        // that hid the real field differences.
        let path = cards_dir.join("test-location-quiet-corner.ron");
        let mut file = loader::load_card_file(&path).expect("card file loads");
        match &mut file.definition.kind {
            CardKind::Location { version, move_cost, .. } => {
                *version = "quiet corner".to_owned();
                *move_cost = 1;
            }
            other => panic!("expected a location, got {other:?}"),
        }
        std::fs::write(&path, to_canonical_ron(&file).expect("renders")).expect("write");

        let outcome = run(&cards_dir, &research_dir, 1, false, false).expect("dry-run runs");
        assert_eq!(outcome.exit_code, 0);
        assert!(outcome.report.contains("drift findings: 2"), "{}", outcome.report);
        assert!(
            outcome
                .report
                .contains("~ test-location-quiet-corner: version (snapshot \"Quiet Corner\", committed \"quiet corner\")"),
            "{}",
            outcome.report
        );
        assert!(
            outcome
                .report
                .contains("~ test-location-quiet-corner: move_cost (snapshot 2, committed 1)"),
            "{}",
            outcome.report
        );
        assert!(!outcome.report.contains(": kind ("), "{}", outcome.report);
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn imported_cards_apply_card_text_errata_and_dual_name_reminders() {
        let research_dir = fixture::temp_dir("errata-dual");
        let cards_dir = fixture::temp_dir("errata-dual-cards");
        fixture::write_snapshot(
            &research_dir.join("set-1"),
            1,
            ERRATA_CARDS_JSON,
            ERRATA_ABILITIES_JSON,
        )
        .expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("import writes");

        // The written action carries the official updated text, not the
        // stale Lorcast display text (Befuddle's shape).
        let errata = loader::load_card_file(&cards_dir.join("test-errata.ron")).expect("loads");
        assert_eq!(
            errata.definition.text,
            "Return chosen character with cost 1 or less to their player's hand."
        );
        // The dual-named character carries the reminder's names as
        // also_named; the reminder never becomes a placeholder.
        let twins = loader::load_card_file(&cards_dir.join("test-twins-duo.ron")).expect("loads");
        assert_eq!(twins.definition.name.also_named, ["Test One", "Test Two"]);
        assert!(
            twins.definition.abilities.is_empty(),
            "the identity reminder never becomes a placeholder: {:?}",
            twins.definition.abilities
        );

        // The written shape checks clean against the mapping: no drift,
        // no missing abilities.
        let outcome = run(&cards_dir, &research_dir, 1, false, true).expect("check runs");
        assert_eq!(outcome.exit_code, 0);
        assert!(outcome.report.contains("drift findings: 0"), "{}", outcome.report);
        assert!(outcome.report.contains("missing abilities: 0"), "{}", outcome.report);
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
        let cards = CARDS_JSON.replace(
            "\"type\":[\"Character\"],\"cost\":2",
            "\"type\":[\"Battlefield\"],\"cost\":2",
        );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("unsupported card kind"), "{error}");
        assert!(error.contains("Test Character"), "{error}");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn malformed_cards_report_every_field_blocker() {
        let research_dir = fixture::temp_dir("field-blockers");
        let cards_dir = fixture::temp_dir("field-blockers-cards");
        let cards = r#"[
            {"name":"No Version","version":null,"type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"1","rarity":"Common"},
            {"name":"No Strength","version":"Soft","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"2","rarity":"Common"},
            {"name":"No Lore","version":"Dim","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,
             "text":"","keywords":[],"collector_number":"3","rarity":"Common"},
            {"name":"Bare Loc","version":null,"type":["Location"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"move_cost":1,"willpower":4,"lore":1,
             "text":"","keywords":[],"collector_number":"4","rarity":"Common"},
            {"name":"Pink Hero","version":"Bold","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Pink","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"5","rarity":"Common"},
            {"name":"Same Ink Hero","version":"Bold","type":["Character"],"cost":2,"inkwell":true,
             "inks":["Amber","Amber"],"classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"6","rarity":"Common"},
            {"name":"No Ink Hero","version":"Pale","type":["Character"],"cost":2,"inkwell":true,
             "classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"7","rarity":"Common"},
            {"name":"Bad Number","version":null,"type":["Action"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"text":"Draw a card.",
             "keywords":[],"collector_number":"X2","rarity":"Common"},
            {"name":"Mythic Hero","version":"Shiny","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"8","rarity":"Mythic"},
            {"name":"Zero Challenger","version":"Weak","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":["Challenger"],"collector_number":"9","rarity":"Common"},
            {"name":"Huge Challenger","version":"Mighty","type":["Character"],"cost":2,
             "inkwell":true,"ink":"Amber","classifications":[],"strength":2,"willpower":2,
             "lore":1,"text":"","keywords":["Challenger"],"collector_number":"10","rarity":"Common"},
            {"name":"No Value Challenger","version":"Quiet","type":["Character"],"cost":2,
             "inkwell":true,"ink":"Amber","classifications":[],"strength":2,"willpower":2,
             "lore":1,"text":"","keywords":["Challenger"],"collector_number":"11","rarity":"Common"},
            {"name":"Mystery Keyword Hero","version":"Lost","type":["Character"],"cost":2,
             "inkwell":true,"ink":"Amber","classifications":[],"strength":2,"willpower":2,
             "lore":1,"text":"","keywords":["Multiverse"],"collector_number":"12","rarity":"Common"},
            {"name":"Ghost Hero","version":"Spooky","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"13","rarity":"Common"},
            {"name":"Wrong Effects","version":null,"type":["Item"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"text":"",
             "keywords":[],"collector_number":"14","rarity":"Common"},
            {"name":"Text Without Source","version":"Mysterious","type":["Character"],"cost":2,
             "inkwell":true,"ink":"Amber","classifications":[],"strength":2,"willpower":2,
             "lore":1,"text":"SOMETHING happens.","keywords":["Challenger"],
             "collector_number":"16","rarity":"Common"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":16},"cards":[
            {"fullName":"Zero Challenger - Weak","rarity":"Common","abilities":[
                {"type":"keyword","keyword":"Challenger","keywordValueNumber":0}]},
            {"fullName":"Huge Challenger - Mighty","rarity":"Common","abilities":[
                {"type":"keyword","keyword":"Challenger","keywordValueNumber":99999999999}]},
            {"fullName":"No Value Challenger - Quiet","rarity":"Common","abilities":[
                {"type":"keyword","keyword":"Challenger"}]},
            {"fullName":"Mystery Keyword Hero - Lost","rarity":"Common","abilities":[
                {"type":"keyword","keyword":"Multiverse"}]},
            {"fullName":"Ghost Hero - Spooky","rarity":"Common","abilities":[
                {"type":"enchantment","name":"HAUNT","effect":"Boo."}]},
            {"fullName":"Wrong Effects","rarity":"Common","effects":["Draw a card."]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, false, false).expect_err("blocked");
        for expected in [
            "No Version: character without a version",
            "No Strength \u{2013} Soft: character without strength",
            "No Lore \u{2013} Dim: character without lore",
            "Bare Loc: location without a version",
            "Pink Hero \u{2013} Bold: unknown ink \"Pink\"",
            "Same Ink Hero \u{2013} Bold: invalid inks",
            "No Ink Hero \u{2013} Pale: invalid inks",
            "Bad Number: collector number \"X2\"",
            "Mythic Hero \u{2013} Shiny: unknown rarity \"Mythic\"",
            "Zero Challenger \u{2013} Weak: keyword Challenger value 0 is not positive",
            "Huge Challenger \u{2013} Mighty: keyword Challenger value 99999999999",
            "No Value Challenger \u{2013} Quiet: keyword Challenger without a printed value",
            "Mystery Keyword Hero \u{2013} Lost: unknown keyword \"Multiverse\" \
             [blocked by add-later-set-keywords]",
            "Ghost Hero \u{2013} Spooky: unknown ability type \"enchantment\"",
            "Wrong Effects: non-action research entry carries action effects",
            "Text Without Source \u{2013} Mysterious: no LorcanaJSON entry for a card with \
             rules text",
            "Text Without Source \u{2013} Mysterious: no LorcanaJSON entry for listed \
             keywords [\"Challenger\"]",
        ] {
            assert!(error.contains(expected), "{expected:?} missing from:\n{error}");
        }
        assert!(!cards_dir.exists(), "dry run writes nothing");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn research_disagreements_become_research_data_findings() {
        let research_dir = fixture::temp_dir("research-findings");
        let cards = r#"[
            {"name":"Split Hero","version":"Two","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"1","rarity":"Common"}
        ]"#;
        let abilities = r#"{"cards":[
            {"fullName":"Split Hero - Two","rarity":"Rare","abilities":[
                {"type":"triggered","name":"A","effect":"Draw a card."}]},
            {"fullName":"Split Hero - Two","rarity":"Enchanted","abilities":[
                {"type":"triggered","name":"A","effect":"Draw two cards."}]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        let snapshot = crate::snapshot::load_snapshot(&research_dir, 1).expect("loads");
        let error = match super::map_snapshot(&snapshot) {
            Err(error) => error,
            Ok(cards) => panic!("expected disagreements, mapped {} cards", cards.len()),
        };
        assert!(error.contains("research data"), "{error}");
        assert!(error.contains("disagree on mechanics"), "{error}");
        cleanup(&[&research_dir]);
    }

    #[test]
    fn writes_merge_into_an_existing_catalog() {
        let research_dir = fixture::temp_dir("catalog-merge");
        let cards_dir = fixture::temp_dir("catalog-merge-cards");
        let first = r#"[
            {"name":"Merge One","version":"A","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"1","rarity":"Common"},
            {"name":"Merge Two","version":"B","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"2","rarity":"Common"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":3},"cards":[
            {"fullName":"Merge One - A","rarity":"Common","abilities":[]},
            {"fullName":"Merge Two - B","rarity":"Common","abilities":[]},
            {"fullName":"Merge Three - C","rarity":"Rare","abilities":[]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, first, abilities).expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("first write");

        let second = r#"[
            {"name":"Merge One","version":"A","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"1","rarity":"Common"},
            {"name":"Merge Two","version":"B","type":["Character"],"cost":2,"inkwell":true,
             "ink":"Amber","classifications":[],"strength":2,"willpower":2,"lore":1,
             "text":"","keywords":[],"collector_number":"2","rarity":"Common"},
            {"name":"Merge Three","version":"C","type":["Character"],"cost":3,"inkwell":true,
             "ink":"Steel","classifications":[],"strength":3,"willpower":3,"lore":2,
             "text":"","keywords":[],"collector_number":"3","rarity":"Rare"}
        ]"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, second, abilities)
            .expect("fixture");
        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("second write");
        assert!(outcome.report.contains("new matrix entries: 1"), "{}", outcome.report);
        assert!(cards_dir.join("merge-three-c.ron").exists(), "the new card was written");
        let matrix = std::fs::read_to_string(cards_dir.join("sets").join("set-1-coverage.ron"))
            .expect("read");
        for id in ["merge-one-a", "merge-two-b", "merge-three-c"] {
            assert!(matrix.contains(id), "{id} missing from the merged matrix:\n{matrix}");
        }
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn a_committed_printing_with_an_unparseable_number_fails_the_write() {
        let research_dir = fixture::temp_dir("bad-committed-printing");
        let cards_dir = fixture::temp_dir("bad-committed-printing-cards");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS_JSON, ABILITIES_JSON)
            .expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("first write");
        let printings_path = cards_dir.join("sets").join("set-1-printings.ron");
        let text = std::fs::read_to_string(&printings_path).expect("read");
        let text = text.replace("\"007\"", "\"X9\"");
        std::fs::write(&printings_path, text).expect("write");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("X9"), "{error}");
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
    fn shift_naming_either_of_two_names_is_supported_and_duo_wordings_still_fail() {
        // "named Other Card or Test Shift" is an either-name target, not a
        // same-name target; it must be carried explicitly rather than
        // silently downgraded to SameName.
        let cards = SHIFT_CARDS_JSON.replace("Shift 2 (You", "Shift 2 {I} (You").replace(
            "one of your characters named Test Shift.",
            "one of your characters named Other Card or Test Shift.",
        );
        let imported = map_shift_card("shift-either-name", &cards).expect("maps");
        assert_eq!(
            imported[0].definition.keywords,
            vec![Keyword::Shift {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                target_requirement: ShiftTargetRequirement::Named(vec![
                    "Other Card".to_owned(),
                    "Test Shift".to_owned(),
                ]),
            }]
        );

        // Multi-target Duo Shift wordings are still refused loudly.
        let cards = SHIFT_CARDS_JSON.replace("Shift 2 (You", "Shift 2 {I} (You").replace(
            "one of your characters named Test Shift.",
            "two of your characters named Other Card, one named Test Shift, or one of each.",
        );
        let error = map_shift_card("shift-duo", &cards).err().expect("refused");
        assert!(error.contains("Shift reminder states no target requirement"), "{error}");
        assert!(error.contains("add-shift-variants"), "{error}");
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
        // Set 1 is fully clean: the once hand-corrected befuddle text now
        // matches the official errata's updated text through the mapping,
        // so no drift remains anywhere in the set.
        assert!(outcome.report.contains("drift findings: 0"), "{}", outcome.report);
        assert!(!outcome.report.contains("~ "), "no drift line expected: {}", outcome.report);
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

    #[test]
    fn dry_run_lists_every_vocabulary_blocker_with_its_card_and_writes_nothing() {
        let research_dir = fixture::temp_dir("aggregate-blockers");
        let cards_dir = fixture::temp_dir("aggregate-blockers-cards");
        let cards = r#"[
            {"name":"The Tower","version":"Lookout","type":["Location"],"cost":3,"inkwell":true,
             "ink":"Amber","classifications":[],"text":"",
             "keywords":[],"collector_number":"1","rarity":"Rare"},
            {"name":"Boosted Hero","version":"Strong","type":["Character"],"cost":4,"inkwell":true,
             "ink":"Ruby","classifications":["Hero"],"strength":4,"willpower":4,"lore":1,
             "text":"Boost","keywords":[],"collector_number":"2","rarity":"Rare"},
            {"name":"Mixed Ink Hero","version":"Bold","type":["Character"],"cost":5,"inkwell":true,
             "inks":["Amber","Steel"],"classifications":["Hero"],"strength":5,"willpower":5,"lore":2,
             "text":"","keywords":[],"collector_number":"3a","rarity":"Uncommon"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":3},"cards":[
            {"fullName":"Boosted Hero - Strong","rarity":"Rare","abilities":[
                {"type":"keyword","keyword":"Boost"}]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, false, false).expect_err("blocked");
        assert!(error.contains("vocabulary blockers: 2"), "{error}");
        assert!(error.contains("The Tower – Lookout: location without a move cost"), "{error}");
        assert!(error.contains("[blocked by research data]"), "{error}");
        assert!(error.contains("Boosted Hero – Strong: unknown keyword \"Boost\""), "{error}");
        assert!(error.contains("[blocked by add-boost-and-card-stacks]"), "{error}");
        assert!(!cards_dir.exists(), "dry run must write no files");
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn unknown_kind_blocks_write_without_writing_a_placeholder() {
        let research_dir = fixture::temp_dir("location-blocks-write");
        let cards_dir = fixture::temp_dir("location-blocks-write-cards");
        let cards = CARDS_JSON.replace(
            "\"type\":[\"Character\"],\"cost\":2",
            "\"type\":[\"Battlefield\"],\"cost\":2",
        );
        fixture::write_snapshot(&research_dir.join("set-1"), 1, &cards, ABILITIES_JSON)
            .expect("fixture");
        let error = run(&cards_dir, &research_dir, 1, true, false).expect_err("refused");
        assert!(error.contains("unsupported card kind"), "{error}");
        assert!(error.contains("Test Character"), "{error}");
        assert_eq!(
            std::fs::read_dir(&cards_dir).map(Iterator::count).unwrap_or_default(),
            0,
            "--write must not leave a partial catalog"
        );
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn suffixed_collector_numbers_and_dual_inks_import_faithfully() {
        let research_dir = fixture::temp_dir("suffixed-number");
        let cards_dir = fixture::temp_dir("suffixed-number-cards");
        let cards = r#"[
            {"name":"Dual Ink Hero","version":"Bold","type":["Character"],"cost":5,"inkwell":true,
             "inks":["Amber","Steel"],"classifications":["Hero"],"strength":5,"willpower":5,"lore":2,
             "text":"","keywords":[],"collector_number":"3a","rarity":"Uncommon"},
            {"name":"Dual Ink Hero","version":"Bold","type":["Character"],"cost":5,"inkwell":true,
             "inks":["Amber","Steel"],"classifications":["Hero"],"strength":5,"willpower":5,"lore":2,
             "text":"","keywords":[],"collector_number":"3f","rarity":"Enchanted"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":1},"cards":[
            {"fullName":"Dual Ink Hero - Bold","rarity":"Uncommon","abilities":[]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("imports");
        let card =
            loader::load_card_file(&cards_dir.join("dual-ink-hero-bold.ron")).expect("loads");
        assert_eq!(card.definition.inks.as_slice(), &[Ink::Amber, Ink::Steel]);
        let printings =
            loader::load_printings_file(&cards_dir.join("sets").join("set-1-printings.ron"))
                .expect("loads");
        let numbers: Vec<&str> =
            printings.printings.iter().map(|entry| entry.collector_number.as_str()).collect();
        assert_eq!(numbers, vec!["003a", "003f"]);
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn official_name_override_aligns_misspelled_lorcana_name() {
        let research_dir = fixture::temp_dir("russel-override");
        let cards_dir = fixture::temp_dir("russel-override-cards");
        let cards = r#"[
            {"name":"Russel","version":"Finding Adventure","type":["Character"],"cost":3,
             "inkwell":true,"ink":"Amber","classifications":["Dreamborn"],
             "strength":2,"willpower":3,"lore":1,
             "text":"HIDE AND SEEK","keywords":[],"collector_number":"20","rarity":"Rare"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":1},"cards":[
            {"fullName":"Russell - Finding Adventure","rarity":"Rare","abilities":[
                {"type":"triggered","name":"HIDE AND SEEK","effect":"Draw a card."}]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        let outcome = run(&cards_dir, &research_dir, 1, true, false).expect("imports");
        assert!(outcome.report.contains("vocabulary blockers: 0"), "{}", outcome.report);
        assert!(cards_dir.join("russell-finding-adventure.ron").exists());
        cleanup(&[&research_dir, &cards_dir]);
    }

    #[test]
    fn pinned_set_8_dry_run_has_no_vocabulary_blockers() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cards_dir = fixture::temp_dir("pinned-set-8-cards");
        let outcome = run(&cards_dir, &workspace.join("research").join("sets"), 8, false, false)
            .expect("Set 8 imports cleanly");
        assert!(outcome.report.contains("vocabulary blockers: 0"), "{}", outcome.report);
        assert!(!cards_dir.exists(), "dry run writes nothing");
        cleanup(&[&cards_dir]);
    }

    #[test]
    fn pinned_set_3_dry_run_has_no_vocabulary_blockers() {
        let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cards_dir = fixture::temp_dir("pinned-set-3-cards");
        let outcome = run(&cards_dir, &workspace.join("research").join("sets"), 3, false, false)
            .expect("Set 3 imports cleanly (locations map)");
        assert!(outcome.report.contains("vocabulary blockers: 0"), "{}", outcome.report);
        assert!(!cards_dir.exists(), "dry run writes nothing");
        cleanup(&[&cards_dir]);
    }

    #[test]
    fn location_cards_import_with_their_statistics_and_unencoded_abilities() {
        let research_dir = fixture::temp_dir("location-import");
        let cards_dir = fixture::temp_dir("location-import-cards");
        let cards = r#"[
            {"name":"Never Land","version":"Mermaid Lagoon","type":["Location"],"cost":1,
             "inkwell":true,"ink":"Amber","classifications":[],"text":"",
             "keywords":[],"move_cost":1,"willpower":4,"lore":1,
             "collector_number":"32","rarity":"Common"},
            {"name":"Atlantica","version":"Concert Hall","type":["Location"],"cost":2,
             "inkwell":true,"ink":"Sapphire","classifications":[],"text":"UNDERWATER ACOUSTICS",
             "keywords":[],"move_cost":2,"willpower":6,
             "collector_number":"45","rarity":"Rare"}
        ]"#;
        let abilities = r#"{"name":"Test Set","number":1,"releaseDate":"2024-01-01","cardCounts":{"base":2},"cards":[
            {"fullName":"Never Land - Mermaid Lagoon","rarity":"Common","abilities":[]},
            {"fullName":"Atlantica - Concert Hall","rarity":"Rare","abilities":[
                {"type":"static","name":"UNDERWATER ACOUSTICS",
                 "effect":"Characters count as having +2 cost to sing songs while here."}]}
        ]}"#;
        fixture::write_snapshot(&research_dir.join("set-1"), 1, cards, abilities).expect("fixture");
        run(&cards_dir, &research_dir, 1, true, false).expect("locations import");
        let card = loader::load_card_file(&cards_dir.join("never-land-mermaid-lagoon.ron"))
            .expect("loads");
        assert_eq!(
            card.definition.kind,
            CardKind::Location {
                version: "Mermaid Lagoon".to_owned(),
                move_cost: 1,
                willpower: 4,
                lore: 1,
            },
            "the location kind carries its printed statistics"
        );
        // CR 5.6.5.4: a location without a Lore part maps to lore 0 and
        // gains none at the Set step (CR 3.2.2.2).
        let concert =
            loader::load_card_file(&cards_dir.join("atlantica-concert-hall.ron")).expect("loads");
        let CardKind::Location { lore, .. } = &concert.definition.kind else {
            panic!("expected a location");
        };
        assert_eq!(*lore, 0, "a lore-less location maps to lore 0");
        assert_eq!(
            concert.definition.abilities.len(),
            1,
            "the location's static imports as an unencoded ability"
        );
        cleanup(&[&research_dir, &cards_dir]);
    }
}
