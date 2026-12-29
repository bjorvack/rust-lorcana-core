//! Development tooling over the coverage matrix: the single behavior-source
//! registry, comment-aware evidence extraction, per-set matrix diagnostics,
//! and the completed-set registry.
//!
//! This submodule is authoring and gate infrastructure, deliberately kept
//! apart from the runtime paths: the engine never calls it, filesystem
//! access is standard-library only, and the inspected Rust sources are
//! behavior-test evidence, not card rules text — no runtime text parsing of
//! card text is introduced. Its consumers are the catalog tests and
//! `lorcana-cli`, which need the same evidence answer and the same
//! completed-set list; keeping one implementation stops the module lists
//! from diverging again.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use lorcana_core::schema::CardFile;

use super::{CoverageEntry, CoverageMatrix, Status};
use crate::registry::CardRegistry;

/// The behavior-test sources a coverage-matrix entry may reference, as
/// `(module name, workspace-relative path)` pairs in ascending module
/// order. This is the single ordered registry: the catalog tests, the CLI
/// evidence report, and the CLI completed-set crosscheck all evaluate
/// evidence through it, so a module registered here becomes referable
/// everywhere at once.
///
/// Directory modules (e.g. `turn_actions/`) are read recursively in sorted
/// file order. The declarative scenario bodies synthesized from
/// `cards/sets/*-behavior.ron` are merged by [`load_evidence`].
const BEHAVIOR_SOURCES: &[(&str, &str)] = &[
    ("behavior_clauses", "crates/lorcana-cards/tests/behavior_clauses.rs"),
    ("behavior_control_flow", "crates/lorcana-cards/tests/behavior_control_flow.rs"),
    ("behavior_deck_manipulation", "crates/lorcana-cards/tests/behavior_deck_manipulation.rs"),
    ("behavior_harness", "crates/lorcana-cards/tests/behavior_harness.rs"),
    ("behavior_interactions", "crates/lorcana-cards/tests/behavior_interactions.rs"),
    ("behavior_scenarios", "crates/lorcana-cards/tests/behavior_scenarios.rs"),
    ("behavior_single_effects", "crates/lorcana-cards/tests/behavior_single_effects.rs"),
    ("scenario_families", "crates/lorcana-cards/tests/scenario_families.rs"),
    ("set_four_behavior", "crates/lorcana-cards/tests/set_four_behavior.rs"),
    ("set_one_abilities", "crates/lorcana-cards/tests/set_one_abilities.rs"),
    ("set_one_behavior", "crates/lorcana-cards/tests/set_one_behavior.rs"),
    ("set_one_catalog", "crates/lorcana-cards/tests/set_one_catalog.rs"),
    ("set_one_representatives", "crates/lorcana-cards/tests/set_one_representatives.rs"),
    ("set_one_shift", "crates/lorcana-cards/tests/set_one_shift.rs"),
    ("set_three_behavior", "crates/lorcana-cards/tests/set_three_behavior.rs"),
    ("set_two_behavior", "crates/lorcana-cards/tests/set_two_behavior.rs"),
    ("set_two_keywords", "crates/lorcana-cards/tests/set_two_keywords.rs"),
    ("turn_actions", "crates/lorcana-core/tests/turn_actions"),
];

/// The sets whose coverage matrices are closed, in closure order: every
/// entry must be evidence-derived as [`Status::Verified`], and the catalog
/// tests and the CLI completed-set crosscheck consume this one list.
///
/// Closure is an explicit review decision — `verify-set-N-complete` extends
/// this list and regenerates the set-status page — never something inferred
/// from the matrix itself. Sets outside the list are validated and
/// reported, but an unfinished set never fails the gate merely for being
/// unfinished.
#[must_use]
pub fn completed_sets() -> &'static [u16] {
    &[1, 2]
}

/// Reads every registered behavior source, keyed by module name.
///
/// # Errors
///
/// Returns a message naming the unreadable registered source.
pub(crate) fn read_behavior_sources(workspace: &Path) -> Result<BTreeMap<String, String>, String> {
    BEHAVIOR_SOURCES
        .iter()
        .map(|(module, relative)| {
            read_source(&workspace.join(relative))
                .map(|source| ((*module).to_owned(), source))
                .map_err(|error| format!("cannot read {relative}: {error}"))
        })
        .collect()
}

/// Reads one test source; a directory module (e.g. `turn_actions/`) is
/// concatenated file by file, deterministically sorted, so coverage-matrix
/// references like `turn_actions::<fn>` keep resolving across the split.
fn read_source(path: &Path) -> std::io::Result<String> {
    if !path.is_dir() {
        return std::fs::read_to_string(path);
    }
    let mut files = Vec::new();
    collect_rs_files(path, &mut files)?;
    files.sort();
    let mut source = String::new();
    for file in files {
        source.push_str(&std::fs::read_to_string(&file)?);
    }
    Ok(source)
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

/// Strips Rust line and block comments from `source` while preserving
/// string, character, and raw-string contents verbatim, so a quoted
/// definition ID inside a comment stops being behavior evidence while a
/// URL or an ID inside a string survives. Block comments nest per Rust's
/// lexing rules, and each stripped comment is replaced by one space (the
/// lexer treats comments as whitespace) so tokens never glue together.
///
/// This is a smoke-check lexer for evidence matching, not a Rust front
/// end: a string-like token that never closes consumes the remaining
/// source, matching the extractor's documented limits.
pub(crate) fn strip_comments(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '/' if chars.get(index + 1) == Some(&'/') => {
                // Drop the comment through to the terminating newline, which
                // is kept so line-based extraction still sees line starts.
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '/' if chars.get(index + 1) == Some(&'*') => {
                index = skip_block_comment(&chars, index + 2);
                out.push(' ');
            }
            '"' => index = copy_string(&chars, index, &mut out),
            'r' => {
                if let Some(hashes) = raw_string_hashes(&chars[index..]) {
                    index = copy_raw_string(&chars, index, hashes, &mut out);
                } else {
                    // An ordinary `r` (or an `r#type` raw identifier).
                    out.push('r');
                    index += 1;
                }
            }
            '\'' if is_char_literal(&chars, index) => {
                index = copy_char_literal(&chars, index, &mut out);
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    out
}

/// Skips one block comment starting after its `/*`; block comments nest.
/// Returns the index of the first character after the comment, or the
/// source end when the comment is unterminated.
fn skip_block_comment(chars: &[char], mut index: usize) -> usize {
    let mut depth = 1usize;
    while index < chars.len() && depth > 0 {
        match (chars[index], chars.get(index + 1)) {
            ('/', Some('*')) => {
                depth += 1;
                index += 2;
            }
            ('*', Some('/')) => {
                depth -= 1;
                index += 2;
            }
            _ => index += 1,
        }
    }
    index
}

/// Copies one double-quoted string literal verbatim (delimiters included),
/// honoring backslash escapes. Returns the index after the closing quote,
/// or the source end when the string is unterminated.
fn copy_string(chars: &[char], mut index: usize, out: &mut String) -> usize {
    out.push('"');
    index += 1;
    while index < chars.len() {
        match chars[index] {
            '\\' if index + 1 < chars.len() => {
                out.push('\\');
                out.push(chars[index + 1]);
                index += 2;
            }
            '"' => {
                out.push('"');
                return index + 1;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    index
}

/// The hash-run length when `chars` starts at a raw-string introducer
/// (`r"…"`, `r#"…"#`, `r##"…"##`); `None` when this `r` is an ordinary
/// identifier character, including the `r#type` raw-identifier spelling.
fn raw_string_hashes(chars: &[char]) -> Option<usize> {
    let mut hashes = 0;
    while chars.get(1 + hashes) == Some(&'#') {
        hashes += 1;
    }
    (chars.get(1 + hashes) == Some(&'"')).then_some(hashes)
}

/// Whether the `"` at `chars[0]` closes a raw string with `hashes` hashes.
fn ends_raw_string(chars: &[char], hashes: usize) -> bool {
    (1..=hashes).all(|offset| chars.get(offset) == Some(&'#'))
}

/// Copies one raw string verbatim: the introducer, hash run, delimiters,
/// and contents are preserved exactly, since raw strings have no escapes.
/// Returns the index after the closing hash run, or the source end when
/// the string is unterminated.
fn copy_raw_string(chars: &[char], mut index: usize, hashes: usize, out: &mut String) -> usize {
    out.push('r');
    for _ in 0..hashes {
        out.push('#');
    }
    out.push('"');
    index += 1 + hashes + 1;
    while index < chars.len() {
        if chars[index] == '"' && ends_raw_string(&chars[index..], hashes) {
            out.push('"');
            index += 1;
            for _ in 0..hashes {
                out.push('#');
                index += 1;
            }
            return index;
        }
        out.push(chars[index]);
        index += 1;
    }
    index
}

/// Whether the `'` at `index` opens a character literal (`'x'`, `'\n'`,
/// `'\u{…}'`) rather than a lifetime (`'a`) or a bare apostrophe.
fn is_char_literal(chars: &[char], index: usize) -> bool {
    chars.get(index + 1).is_some_and(|next| *next == '\\' || chars.get(index + 2) == Some(&'\''))
}

/// Copies one character literal verbatim (delimiters included), honoring
/// backslash escapes. Returns the index after the closing quote, or the
/// source end when the literal is unterminated.
fn copy_char_literal(chars: &[char], mut index: usize, out: &mut String) -> usize {
    out.push('\'');
    index += 1;
    while index < chars.len() {
        match chars[index] {
            '\\' if index + 1 < chars.len() => {
                out.push('\\');
                out.push(chars[index + 1]);
                index += 2;
            }
            '\'' => {
                out.push('\'');
                return index + 1;
            }
            other => {
                out.push(other);
                index += 1;
            }
        }
    }
    index
}

/// Extracts the body of every top-level `fn` per module, keyed by
/// `"module::function"`. A body runs to the next top-level `fn`; this is a
/// smoke check over comment-stripped sources, not a control-flow analysis.
fn function_bodies(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut bodies = BTreeMap::new();
    for (module, source) in sources {
        let mut current: Option<(String, String)> = None;
        for line in source.lines() {
            if let Some(rest) = line.strip_prefix("fn ") {
                if let Some((name, body)) = current.take() {
                    bodies.insert(format!("{module}::{name}"), body);
                }
                let name = rest.split('(').next().unwrap_or_default().trim().to_owned();
                current = Some((name, String::new()));
            } else if let Some((_, body)) = current.as_mut() {
                body.push_str(line);
                body.push('\n');
            }
        }
        if let Some((name, body)) = current.take() {
            bodies.insert(format!("{module}::{name}"), body);
        }
    }
    bodies
}

/// Evidence bodies from in-memory sources, running the same comment
/// stripping and function extraction as [`load_evidence`]. Synthetic
/// fixtures use this so the evaluator's comment handling is exercised end
/// to end without touching the filesystem.
#[must_use]
pub fn evidence_from_sources(sources: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let stripped: BTreeMap<String, String> =
        sources.iter().map(|(module, source)| (module.clone(), strip_comments(source))).collect();
    function_bodies(&stripped)
}

/// Every evidence body: the comment-stripped function bodies of the
/// registered behavior sources plus the declarative scenario bodies
/// synthesized from `cards/sets/*-behavior.ron`, plus the family instance
/// bodies synthesized from the family registry
/// ([`crate::scenario_family::family_test_bodies`]). Scenario and family
/// bodies are constructed data with no comments, so the quoted card under
/// test is always executable evidence.
///
/// A family instance body takes the member's `scenario::<card-id>` key and
/// supersedes a bespoke scenario body for the same member during the
/// transition: the family instance is the member's live evidence reference,
/// while the bespoke scenario keeps executing under its own runner until a
/// later change retires it.
///
/// # Errors
///
/// Returns a message when a registered source, the scenario files, or the
/// family registry cannot be read or parsed.
pub fn load_evidence(workspace: &Path) -> Result<BTreeMap<String, String>, String> {
    let sources = read_behavior_sources(workspace)?;
    let mut bodies = evidence_from_sources(&sources);
    bodies.extend(crate::scenario::scenario_test_bodies(&workspace.join("cards"))?);
    bodies.extend(crate::scenario_family::family_test_bodies()?);
    Ok(bodies)
}

/// The definition IDs whose kind semantics still carry an `Unencoded`
/// placeholder: the [`Status::Pending`] input of status derivation.
#[must_use]
pub fn unencoded_definitions(files: &[(PathBuf, CardFile)]) -> BTreeSet<String> {
    files
        .iter()
        .filter(|(path, file)| {
            crate::semantic::validate_kind_semantics(path, &file.definition).iter().any(
                |diagnostic| {
                    diagnostic.code == crate::diagnostics::DiagnosticCode::UnencodedAbility
                },
            )
        })
        .map(|(_, file)| file.definition.id.to_string())
        .collect()
}

/// The set numbers the manifests under `cards/sets/` configure, ascending:
/// every configured set's matrix is validated, completed or not.
///
/// # Errors
///
/// Returns a message when the sets directory cannot be read or a manifest
/// cannot be parsed.
pub fn configured_sets(workspace: &Path) -> Result<Vec<u16>, String> {
    let sets_dir = workspace.join("cards").join("sets");
    let entries = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.file_name().is_some_and(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("set-")
                        && name.ends_with(".ron")
                        && !name.ends_with("-printings.ron")
                        && !name.ends_with("-coverage.ron")
                        && !name.ends_with("-behavior.ron")
                })
        })
        .collect();
    paths.sort();
    let mut sets = Vec::new();
    for path in paths {
        let manifest =
            crate::loader::load_set_manifest(&path).map_err(|diagnostic| diagnostic.to_string())?;
        sets.push(manifest.number.get());
    }
    sets.sort_unstable();
    Ok(sets)
}

/// One set's coverage-matrix inputs, ready for evaluation: the set's
/// printed definition slice, its committed entries, and the placeholder
/// set. Synthetic fixtures construct this directly; real catalog loads use
/// [`set_inputs`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetInputs {
    /// The set number the matrix belongs to.
    pub set: u16,
    /// The definition IDs printed in this set.
    pub printed: BTreeSet<String>,
    /// The set's committed coverage entries.
    pub entries: Vec<CoverageEntry>,
    /// The definition IDs carrying an `Unencoded` placeholder.
    pub unencoded: BTreeSet<String>,
}

/// One structured matrix problem. Returning data rather than formatted
/// strings lets the CLI and the tests present the same finding
/// differently; the `Display` rendering is presentation, not contract.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MatrixDiagnostic {
    /// A printed definition has no coverage entry.
    MissingEntry {
        /// The set whose matrix is incomplete.
        set: u16,
        /// The printed definition without an entry.
        definition_id: String,
    },
    /// A coverage entry names a definition not printed in this set.
    StaleEntry {
        /// The set whose matrix carries the stale entry.
        set: u16,
        /// The entry's definition ID.
        definition_id: String,
    },
    /// A definition ID appears in more than one entry.
    DuplicateEntry {
        /// The set whose matrix repeats the ID.
        set: u16,
        /// The repeated definition ID.
        definition_id: String,
    },
    /// A referenced test or scenario resolves to no evidence body.
    DanglingEvidence {
        /// The set carrying the entry with the reference.
        set: u16,
        /// The entry's definition ID.
        definition_id: String,
        /// The unresolvable evidence reference.
        reference: String,
    },
    /// The declared status differs from the evidence-derived status.
    StatusMismatch {
        /// The set carrying the entry.
        set: u16,
        /// The entry's definition ID.
        definition_id: String,
        /// The committed status.
        declared: Status,
        /// The status the current definition and evidence derive.
        observed: Status,
    },
}

impl MatrixDiagnostic {
    /// The definition ID the diagnostic is about.
    #[must_use]
    pub fn definition_id(&self) -> &str {
        match self {
            Self::MissingEntry { definition_id, .. }
            | Self::StaleEntry { definition_id, .. }
            | Self::DuplicateEntry { definition_id, .. }
            | Self::DanglingEvidence { definition_id, .. }
            | Self::StatusMismatch { definition_id, .. } => definition_id,
        }
    }
}

impl fmt::Display for MatrixDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntry { set, definition_id } => {
                write!(formatter, "set {set}: {definition_id} is printed but has no coverage entry")
            }
            Self::StaleEntry { set, definition_id } => {
                write!(
                    formatter,
                    "set {set}: coverage entry {definition_id} is not printed in this set"
                )
            }
            Self::DuplicateEntry { set, definition_id } => {
                write!(
                    formatter,
                    "set {set}: coverage entry {definition_id} appears more than once"
                )
            }
            Self::DanglingEvidence { set, definition_id, reference } => {
                write!(
                    formatter,
                    "set {set}: {definition_id} references {reference}, which does not exist"
                )
            }
            Self::StatusMismatch { set, definition_id, declared, observed } => {
                write!(
                    formatter,
                    "set {set}: {definition_id} claims {declared}, but evidence gives {observed}"
                )
            }
        }
    }
}

/// One set's evidence-derived matrix report: structured diagnostics plus
/// the observed status partition. An in-progress set carries non-empty
/// `pending`/`encoded` lists without failing anything; only a completed
/// set's non-empty lists are a gate failure (see [`completion_violations`]).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SetMatrixReport {
    /// The set the report describes.
    pub set: u16,
    /// Every membership, dangling-evidence, and status diagnostic.
    pub diagnostics: Vec<MatrixDiagnostic>,
    /// Definition IDs the evidence derives as [`Status::Pending`], sorted.
    pub pending: Vec<String>,
    /// Definition IDs the evidence derives as [`Status::Encoded`], sorted.
    pub encoded: Vec<String>,
    /// Definition IDs the evidence derives as [`Status::Verified`], sorted.
    pub verified: Vec<String>,
}

impl SetMatrixReport {
    /// Whether the matrix is exact, resolvable, and status-consistent.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.diagnostics.is_empty()
    }
}

/// Evaluates one set's matrix against its printed definitions and the
/// shared evidence bodies. Membership is exact (missing, stale, and
/// duplicate IDs), every evidence reference must resolve, and every
/// declared status must equal the derived status. Set slices stay
/// independent: a reprinted definition is evaluated against each set's own
/// matrix entry. Diagnostics come in a fixed order (membership by ID,
/// then per-entry evidence and status in matrix order), so repeated runs
/// produce identical reports.
#[must_use]
pub fn evaluate(inputs: &SetInputs, evidence: &BTreeMap<String, String>) -> SetMatrixReport {
    let mut diagnostics = Vec::new();
    let mut entry_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &inputs.entries {
        *entry_counts.entry(entry.id.as_str()).or_default() += 1;
    }

    for id in inputs.printed.iter().filter(|id| !entry_counts.contains_key(id.as_str())) {
        diagnostics
            .push(MatrixDiagnostic::MissingEntry { set: inputs.set, definition_id: id.clone() });
    }
    for id in entry_counts.keys().filter(|id| !inputs.printed.contains(**id)) {
        diagnostics.push(MatrixDiagnostic::StaleEntry {
            set: inputs.set,
            definition_id: (*id).to_owned(),
        });
    }
    for (id, count) in &entry_counts {
        if *count > 1 {
            diagnostics.push(MatrixDiagnostic::DuplicateEntry {
                set: inputs.set,
                definition_id: (*id).to_owned(),
            });
        }
    }

    let mut pending = BTreeSet::new();
    let mut encoded = BTreeSet::new();
    let mut verified = BTreeSet::new();
    for entry in &inputs.entries {
        for reference in &entry.tests {
            if !evidence.contains_key(reference) {
                diagnostics.push(MatrixDiagnostic::DanglingEvidence {
                    set: inputs.set,
                    definition_id: entry.id.clone(),
                    reference: reference.clone(),
                });
            }
        }
        let observed = entry.observed_status(inputs.unencoded.contains(&entry.id), evidence);
        if observed != entry.status {
            diagnostics.push(MatrixDiagnostic::StatusMismatch {
                set: inputs.set,
                definition_id: entry.id.clone(),
                declared: entry.status,
                observed,
            });
        }
        match observed {
            Status::Pending => {
                pending.insert(entry.id.clone());
            }
            Status::Encoded => {
                encoded.insert(entry.id.clone());
            }
            Status::Verified => {
                verified.insert(entry.id.clone());
            }
        }
    }

    SetMatrixReport {
        set: inputs.set,
        diagnostics,
        pending: pending.into_iter().collect(),
        encoded: encoded.into_iter().collect(),
        verified: verified.into_iter().collect(),
    }
}

/// A completed set whose fresh evidence no longer derives all-`Verified`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompletionViolation {
    /// The completed set that regressed.
    pub set: u16,
    /// Its evidence-derived `Pending` cards.
    pub pending: Vec<String>,
    /// Its evidence-derived `Encoded` cards.
    pub encoded: Vec<String>,
    /// Its matrix diagnostics, if any.
    pub diagnostics: Vec<MatrixDiagnostic>,
}

impl fmt::Display for CompletionViolation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "set {} is incomplete: {} Pending cards with unencoded mechanics: {:?}; {} Encoded \
             cards whose referenced tests do not exercise them: {:?}",
            self.set,
            self.pending.len(),
            self.pending,
            self.encoded.len(),
            self.encoded,
        )?;
        if !self.diagnostics.is_empty() {
            write!(formatter, "; matrix diagnostics: {:?}", self.diagnostics)?;
        }
        Ok(())
    }
}

/// The completed-set gate over evaluated reports: every set in
/// [`completed_sets`] must be matrix-clean with every entry evidence-derived
/// as `Verified`. Reports for sets outside the registry are ignored — an
/// in-progress set's gaps are reported, never rejected.
#[must_use]
pub fn completion_violations(reports: &[SetMatrixReport]) -> Vec<CompletionViolation> {
    reports
        .iter()
        .filter(|report| completed_sets().contains(&report.set))
        .filter(|report| {
            !report.is_clean() || !report.pending.is_empty() || !report.encoded.is_empty()
        })
        .map(|report| CompletionViolation {
            set: report.set,
            pending: report.pending.clone(),
            encoded: report.encoded.clone(),
            diagnostics: report.diagnostics.clone(),
        })
        .collect()
}

/// The matrix inputs for one set, loaded from the workspace catalog: the
/// set's printed slice of the shared registry, its committed coverage
/// matrix, and the shared placeholder set.
///
/// # Errors
///
/// Returns a message when the coverage matrix cannot be read or parsed.
pub fn set_inputs(
    workspace: &Path,
    registry: &CardRegistry,
    set: u16,
    unencoded: &BTreeSet<String>,
) -> Result<SetInputs, String> {
    let printed: BTreeSet<String> =
        registry.printings_in_set(set).map(|(definition, _)| definition.id.to_string()).collect();
    let path = workspace.join("cards").join("sets").join(format!("set-{set}-coverage.ron"));
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let matrix: CoverageMatrix =
        ron::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(SetInputs { set, printed, entries: matrix.entries, unencoded: unencoded.clone() })
}

/// Evaluates every configured set's matrix against fresh evidence: one
/// evidence load, one report per configured set, in ascending set order.
///
/// # Errors
///
/// Returns a message when evidence or any set's inputs cannot be loaded.
pub fn evaluate_configured(
    workspace: &Path,
    registry: &CardRegistry,
    unencoded: &BTreeSet<String>,
) -> Result<Vec<SetMatrixReport>, String> {
    let evidence = load_evidence(workspace)?;
    let mut reports = Vec::new();
    for set in configured_sets(workspace)? {
        let inputs = set_inputs(workspace, registry, set, unencoded)?;
        reports.push(evaluate(&inputs, &evidence));
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_behavior_source_registry_is_sorted_and_complete() {
        let modules: Vec<&str> = BEHAVIOR_SOURCES.iter().map(|(module, _)| *module).collect();
        let mut sorted = modules.clone();
        sorted.sort_unstable();
        assert_eq!(modules, sorted, "registry order is sorted module order");

        // The modules the design names, plus the directory module.
        for module in [
            "set_one_behavior",
            "set_two_behavior",
            "set_two_keywords",
            "set_three_behavior",
            "set_four_behavior",
            "behavior_clauses",
            "behavior_control_flow",
            "behavior_deck_manipulation",
            "behavior_harness",
            "behavior_interactions",
            "behavior_scenarios",
            "behavior_single_effects",
            "scenario_families",
            "turn_actions",
        ] {
            assert!(
                BEHAVIOR_SOURCES.iter().any(|(name, _)| *name == module),
                "{module} must stay registered"
            );
        }

        for (module, relative) in BEHAVIOR_SOURCES {
            assert!(!relative.starts_with('/') && !relative.contains(".."), "{module}");
            assert!(relative.contains("tests"), "{module} -> {relative}");
        }
    }

    #[test]
    fn completed_sets_are_exactly_one_and_two_in_closure_order() {
        assert_eq!(completed_sets(), &[1, 2]);
    }

    #[test]
    fn line_comments_are_stripped_but_string_contents_survive() {
        let source = "fn t() {\n    // comment citing \"sample-card\" and a URL\n    let url \
                      = \"https://example.com/a//b\";\n}";
        let stripped = strip_comments(source);
        assert!(!stripped.contains("comment citing"), "{stripped}");
        assert!(stripped.contains("\"https://example.com/a//b\""), "{stripped}");
    }

    #[test]
    fn block_comments_are_stripped_including_nested_ones() {
        let source = "fn t() {\n    /* outer /* inner \"sample-card\" */ still outer */\n    \
                      play(\"sample-card\");\n}";
        let stripped = strip_comments(source);
        assert!(!stripped.contains("outer"), "{stripped}");
        assert!(!stripped.contains("inner"), "{stripped}");
        assert!(stripped.contains("play(\"sample-card\");"), "{stripped}");
    }

    #[test]
    fn escaped_quotes_inside_strings_do_not_end_the_string() {
        let source = r#"fn t() {
    let s = "escaped \" quote // not a comment";
    play("sample-card"); // trailing comment
}"#;
        let stripped = strip_comments(source);
        assert!(stripped.contains(r#"escaped \" quote // not a comment"#), "{stripped}");
        assert!(!stripped.contains("trailing comment"), "{stripped}");
        assert!(stripped.contains(r#"play("sample-card");"#), "{stripped}");
    }

    #[test]
    fn raw_strings_are_preserved_verbatim_including_comment_markers() {
        let source = r##"fn t() {
    let pattern = r#"keep "sample-card" and /* this */ whole"#;
    play("sample-card");
}"##;
        let stripped = strip_comments(source);
        assert!(stripped.contains(r#"keep "sample-card" and /* this */ whole"#), "{stripped}");
        assert!(stripped.contains(r#"play("sample-card");"#), "{stripped}");
    }

    #[test]
    fn urls_inside_strings_survive() {
        let source = r#"fn t() {
    // a real comment citing https://example.com//slash
    let url = "https://example.com/cards/set/1";
}"#;
        let stripped = strip_comments(source);
        assert!(!stripped.contains("a real comment"), "{stripped}");
        assert!(stripped.contains("\"https://example.com/cards/set/1\""), "{stripped}");
    }

    #[test]
    fn lifetimes_do_not_start_a_token_that_swallows_code() {
        let source = r#"fn t<'a>(x: &'a str) {
    play("sample-card");
}"#;
        let stripped = strip_comments(source);
        assert!(stripped.contains(r#"play("sample-card");"#), "{stripped}");
        assert!(stripped.contains("&'a"), "{stripped}");
    }

    #[test]
    fn char_literals_are_preserved_and_do_not_leak() {
        let source = r#"fn t() {
    let quote = '\'';
    play("sample-card");
}"#;
        let stripped = strip_comments(source);
        assert!(stripped.contains("'\\''"), "{stripped}");
        assert!(stripped.contains(r#"play("sample-card");"#), "{stripped}");
    }

    #[test]
    fn a_quoted_id_in_a_comment_is_not_evidence_but_the_same_id_in_code_is() {
        let comment_only = BTreeMap::from([(
            "synthetic_module".to_owned(),
            "fn exercises_sample() {\n    // play(\"sample\") once planned\n}".to_owned(),
        )]);
        let evidence = evidence_from_sources(&comment_only);
        assert!(
            !evidence["synthetic_module::exercises_sample"].contains("\"sample\""),
            "{evidence:?}"
        );

        let mixed = BTreeMap::from([(
            "synthetic_module".to_owned(),
            "fn exercises_sample() {\n    // play(\"sample\") once planned\n    \
             play(\"sample\");\n}"
                .to_owned(),
        )]);
        let evidence = evidence_from_sources(&mixed);
        assert!(
            evidence["synthetic_module::exercises_sample"].contains("\"sample\""),
            "{evidence:?}"
        );
    }

    #[test]
    fn a_commented_out_function_creates_no_body() {
        let sources = BTreeMap::from([(
            "synthetic_module".to_owned(),
            "fn real() {\n    play(\"sample\");\n}\n// fn ghost() {\n//     \
             play(\"ghost-card\");\n// }\n"
                .to_owned(),
        )]);
        let evidence = evidence_from_sources(&sources);
        assert!(evidence.contains_key("synthetic_module::real"), "{evidence:?}");
        assert!(
            !evidence.keys().any(|key| key.contains("ghost")),
            "commented-out fns must not become evidence bodies: {evidence:?}"
        );
    }
}
