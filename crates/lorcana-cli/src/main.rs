//! Development CLI for the Lorcana engine.
//!
//! Subcommands for card-content encoding work:
//!
//! - `show <id>`: print one definition's summary and its canonical RON.
//! - `triage [--status STATUS] [--family TEXT]`: list the coverage matrix
//!   grouped by behavior family.
//! - `gaps [--strict]`: report unencoded and untested cards; `--strict`
//!   exits nonzero while gaps remain (the completion gate).
//! - `fmt [--check]`: rewrite `cards/*.ron` in the canonical layout
//!   produced by `lorcana_cards::format`; `--check` exits nonzero while any
//!   file is unformatted. Only top-level card files are touched; the
//!   hand-maintained files under `cards/sets/` and test fixtures are never
//!   rewritten, and files containing comments are refused.
//! - `migrate`: rewrite the pre-split `cards/*.ron` (embedded printings,
//!   schema version 1 or 2) and the set manifest to the current layout
//!   through `lorcana_cards::migrate`: definition files without printings
//!   plus one per-set printings file. Nothing is written unless every card
//!   migrates and the loaded registry is semantically equal before and
//!   after; otherwise each offending card is reported.
//! - `import-set --set N [--write] [--check]`: import a pinned research
//!   snapshot (`research/sets/set-N/`) non-destructively; dry-run by
//!   default, `--check` exits nonzero on missing abilities.
//! - `draft [<id> | --set N] [--apply]`: print suggested typed clauses for
//!   the card's unencoded placeholders, report a set's template coverage,
//!   or — with `--apply` — write exactly the template matches into card
//!   files (coverage moves to `Encoded`; refusals stay placeholders).
//! - `export-catalog <out.json>`: write every committed definition as the
//!   wasm facade's JSON payload, sorted by definition id; byte-identical
//!   for identical input so downstream builds can hash-pin it. Consumed by
//!   the `lorcana-web` client's engine sync (its task 3.1).
//! - `primitives`: print the authoring vocabulary as example RON rendered
//!   from typed sample values, so examples cannot drift from the schema.
//!
//! The cards directory defaults to the repository's `cards/` and can be
//! overridden with `--cards PATH`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::{CoverageEntry, CoverageMatrix, Family, Status};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::expression::{
    AbilityExpr, AbilityId, ActivatedAbility, AmountSpec, BanishedCardFilter, BanishedCardSource,
    BindingId, CardQuery, CardSelection, ChallengeDeclarationParticipation, Chooser, ComparisonOp,
    ConditionExpr, CostExpr, CounterId, CounterSelection, DestinationOwner, Duration, EffectExpr,
    EventQuery, KindFilter, ModifierCharacteristic, ModifierOperation, NameFilter, NameMatchMode,
    ObjectRef, ObjectTarget, PerPlayerScope, Placement, PlayOption, PlayOptionKind, PlayerRef,
    Predicate, PrintedCostFilter, Quantity, ReferenceExpr, ReplacementAbility, RevealSource,
    SelectionVisibility, ShiftTargetRequirement, ShuffleScope, StaticAbility, StaticModifier,
    TriggerExpr, TriggeredAbility, UsagePolicy, ValueExpr, ValueTiming, Zone,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, CardKind, Classification};

use std::str::FromStr;

mod cache_scan;
mod compare_cmd;
mod crosscheck;
mod draft;
mod draft_apply;
mod draft_templates;
mod grammar_render;
mod import_anchors;
mod import_set;
mod mine_synergy;
mod repair_costs;
mod snapshot;
mod triage_abilities;
mod vocab;

#[cfg(test)]
mod import_parity_tests;

const USAGE: &str = "usage: lorcana-cli [--cards PATH] <command>

commands:
  show <id>                          print one definition and its canonical RON
  triage [--set N] [--status S] [--family F]
                                     list the coverage matrix by family
  gaps [--set N] [--strict]          report unencoded and untested cards
  validate [--strict]                list unencoded placeholders; --strict exits nonzero
  fmt [--check]                      rewrite cards/*.ron in the canonical layout
  migrate                            split embedded printings into per-set printings files
  import-set --set N [--write] [--check]
                                     import a pinned research snapshot (dry-run default; --check fails on missing abilities)
  crosscheck --set N [--strict] [--snapshot PATH] [--refresh]
                                     diff the registry against a Lorcast snapshot; --strict makes reminder-text drift fatal, --refresh fetches live
  draft [<id> | --set N] [--apply]   suggest clauses; report set coverage; --apply writes exact matches
  import-anchors [--cache-dir PATH] [--snapshot PATH] [--out DIR]
                                     import tournament deck anchors from the sibling inkdecks cache
   mine-synergy [--cache-dir PATH] [--top K] [--min-count N] [--out DIR]
                                      mine pairwise card co-occurrence + lift from the sibling inkdecks cache
  compare [--games N] [--seed N] [--alpha F] [--beta F] [--elo0 F] [--elo1 F]
          [--agent-a NAME] [--agent-b NAME] [--no-mirror] [--deck vanilla|abilities]
                                     sequential SPRT comparison of two agents on a deterministic mirror deck
  export-catalog <out.json>          write all definitions as the wasm facade's JSON payload
  primitives                         print the authoring vocabulary";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            2
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<i32, String> {
    let mut cards_dir = default_cards_dir();
    let mut rest = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--cards" => {
                index += 1;
                let value = args.get(index).ok_or("--cards requires a path")?;
                cards_dir = PathBuf::from(value);
            }
            _ => rest.push(args[index].clone()),
        }
        index += 1;
    }
    let command = rest.first().ok_or(USAGE)?;
    match command.as_str() {
        "show" => {
            let id = rest.get(1).ok_or("show requires a card id")?;
            println!("{}", show(&cards_dir, id)?);
            Ok(0)
        }
        "triage" => {
            triage(&cards_dir, &rest[1..])?;
            Ok(0)
        }
        "repair-costs" => {
            let check = rest.iter().skip(1).any(|arg| arg == "--check");
            let sets: Vec<u16> = rest
                .iter()
                .skip(1)
                .enumerate()
                .filter(|(index, _)| rest[*index] == "--set")
                .filter_map(|(index, _)| rest.get(index + 1))
                .filter_map(|value| value.parse().ok())
                .collect();
            let research_root = default_research_dir();
            let report = repair_costs::command(&cards_dir, &research_root, &sets, check)?;
            println!("{report}");
            Ok(i32::from(check && !report.contains("0 text recoveries, 0 rekindle(s)")))
        }
        "gaps" => {
            let strict = rest.iter().any(|arg| arg == "--strict");
            let gaps_remain = gaps(&cards_dir, &rest[1..])?;
            Ok(i32::from(strict && gaps_remain))
        }
        "fmt" => {
            let check = rest.iter().skip(1).any(|arg| arg == "--check");
            fmt(&cards_dir, check)
        }
        "validate" => {
            let strict = rest.iter().skip(1).any(|arg| arg == "--strict");
            validate(&cards_dir, strict)
        }
        "migrate" => migrate(&cards_dir),
        "import-set" => import_set::command(&cards_dir, &rest[1..]),
        "crosscheck" => {
            let (registry, _) = load_catalog(&cards_dir)?;
            let research_root = import_set::default_research_dir();
            crosscheck::command(&registry, &research_root, &rest[1..])
        }
        "draft" => draft_apply::command(&cards_dir, &rest[1..]),
        "import-anchors" => import_anchors::command(&cards_dir, &rest[1..]),
        "mine-synergy" => mine_synergy::command(&cards_dir, &rest[1..]),
        "compare" => compare_cmd::command(&cards_dir, &rest[1..]),
        "export-catalog" => {
            let out = rest.get(1).ok_or("export-catalog requires an output path")?;
            export_catalog(&cards_dir, Path::new(out))?;
            Ok(0)
        }
        "primitives" => {
            primitives()?;
            Ok(0)
        }
        "vocab" => vocab::command(&cards_dir, &rest[1..]),
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(0)
        }
        other => Err(format!("unknown command {other:?}\n{USAGE}")),
    }
}

pub(crate) fn default_cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

pub(crate) fn default_research_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("research").join("sets")
}

pub(crate) fn load_catalog(cards_dir: &Path) -> Result<(CardRegistry, BTreeSet<String>), String> {
    let (files, manifests, printings_files) = load_corpus(cards_dir)?;
    let unencoded = files
        .iter()
        .filter(|(path, file)| {
            lorcana_cards::semantic::validate_kind_semantics(path, &file.definition).iter().any(
                |diagnostic| {
                    diagnostic.code == lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility
                },
            )
        })
        .map(|(_, file)| file.definition.id.to_string())
        .collect();
    let registry =
        CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Lenient)
            .map_err(|diagnostics| format!("catalog validation failed: {diagnostics:?}"))?;
    Ok((registry, unencoded))
}

/// The loaded catalog corpus: definition files from the top level, and the
/// set manifests plus per-set printings files from `cards/sets/`.
type Corpus = (
    Vec<(PathBuf, lorcana_core::schema::CardFile)>,
    Vec<(PathBuf, lorcana_core::schema::SetDef)>,
    Vec<(PathBuf, lorcana_core::schema::PrintingsFile)>,
);

pub(crate) fn load_corpus(cards_dir: &Path) -> Result<Corpus, String> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(cards_dir)
        .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    paths.sort();
    for path in paths {
        let card = loader::load_card_file(&path).map_err(|diagnostic| diagnostic.to_string())?;
        files.push((path, card));
    }
    let sets_dir = cards_dir.join("sets");
    let mut manifest_paths: Vec<PathBuf> = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?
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
    manifest_paths.sort();
    let mut manifests = Vec::new();
    for path in manifest_paths {
        let manifest =
            loader::load_set_manifest(&path).map_err(|diagnostic| diagnostic.to_string())?;
        manifests.push((path, manifest));
    }
    let mut printings_files = Vec::new();
    let entries = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?;
    let mut printings_paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().ends_with("-printings.ron"))
        })
        .collect();
    printings_paths.sort();
    for path in printings_paths {
        let file =
            loader::load_printings_file(&path).map_err(|diagnostic| diagnostic.to_string())?;
        printings_files.push((path, file));
    }
    Ok((files, manifests, printings_files))
}

/// Renders one definition: its summary, canonical RON, and the printings
/// joined from the per-set printings files. Returned as text so tests can
/// assert on the join.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, the ID is
/// invalid or unknown, or the canonical RON cannot be rendered.
fn show(cards_dir: &Path, id: &str) -> Result<String, String> {
    use std::fmt::Write as _;

    let (registry, _) = load_catalog(cards_dir)?;
    let definition_id = CardDefinitionId::from_str(id)
        .map_err(|error| format!("invalid card id {id:?}: {error}"))?;
    let definition =
        registry.definition(&definition_id).ok_or_else(|| format!("unknown card id {id:?}"))?;

    // `write!` into a String is infallible; the trait import and `let _ =`
    // keep the append pattern clippy-clean without unwraps.
    let mut out = String::new();
    let _ = writeln!(out, "{}", definition.full_name());
    match &definition.kind {
        CardKind::Character { version, strength, willpower, lore } => {
            let _ = writeln!(
                out,
                "character {version}: cost {}, {strength}/{willpower}, {lore} lore, inkable: {}",
                definition.cost, definition.inkable
            );
        }
        CardKind::Action { song } => {
            let _ = writeln!(
                out,
                "action (song: {song}), cost {}, inkable: {}",
                definition.cost, definition.inkable
            );
        }
        CardKind::Item => {
            let _ =
                writeln!(out, "item, cost {}, inkable: {}", definition.cost, definition.inkable);
        }
        CardKind::Location { .. } => out.push_str("location\n"),
    }
    out.push_str(&print_keywords(definition));
    out.push('\n');
    let rendered = lorcana_cards::format::to_canonical_ron(definition)?;
    out.push_str(&rendered);
    out.push('\n');
    // The registry join: every printing of this definition, with the set
    // number from its printings file's manifest.
    out.push_str("printings:\n");
    for printing in registry.printings_of(&definition_id) {
        let rendered = lorcana_cards::format::to_canonical_ron(printing)?;
        let _ = writeln!(out, "  {rendered}");
    }
    Ok(out)
}

/// Writes every committed definition as pretty JSON, sorted by definition
/// id — the payload the wasm facade's `new_game` and `validate_deck`
/// accept, byte-identical for identical input so downstream builds can
/// hash-pin it.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, serialization
/// fails, or the output cannot be written; nothing is written on failure.
fn export_catalog(cards_dir: &Path, out: &Path) -> Result<(), String> {
    let (registry, _) = load_catalog(cards_dir)?;
    // Registry iteration is already id-sorted (BTreeMap); the explicit sort
    // pins the contract so a storage change cannot silently unsort the
    // hash-pinned payload.
    let mut definitions: Vec<&CardDefinition> = registry.definitions().collect();
    definitions.sort_by(|left, right| left.id.cmp(&right.id));
    let mut json = serde_json::to_string_pretty(&definitions)
        .map_err(|error| format!("catalog serialization failed: {error}"))?;
    json.push('\n');
    std::fs::write(out, json)
        .map_err(|error| format!("cannot write {}: {error}", out.display()))?;
    Ok(())
}

fn print_keywords(definition: &CardDefinition) -> String {
    use std::fmt::Write as _;

    if definition.keywords.is_empty() {
        return String::new();
    }
    let mut out = String::from("keywords:\n");
    for keyword in &definition.keywords {
        let _ = writeln!(out, "  - {keyword:?}");
    }
    out
}

fn triage(cards_dir: &Path, args: &[String]) -> Result<(), String> {
    let mut status_filter = None;
    let mut family_filter = None;
    let mut set = 1;
    let mut abilities = false;
    let mut json = false;
    let mut ability_sets: Vec<u16> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--abilities" => abilities = true,
            "--json" => json = true,
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                let parsed = value
                    .parse()
                    .map_err(|_| format!("--set expects a number, found {value:?}"))?;
                if abilities {
                    ability_sets.push(parsed);
                } else {
                    set = parsed;
                }
            }
            "--status" => {
                index += 1;
                let value = args.get(index).ok_or("--status requires a value")?;
                status_filter = Some(match value.as_str() {
                    "Pending" => Status::Pending,
                    "Encoded" => Status::Encoded,
                    "Verified" => Status::Verified,
                    _ => {
                        return Err(format!(
                            "unknown status {value:?}; expected Pending, Encoded, or Verified"
                        ))
                    }
                });
            }
            "--family" => {
                index += 1;
                family_filter = Some(args.get(index).ok_or("--family requires a value")?.clone());
            }
            other => return Err(format!("unknown triage option {other:?}")),
        }
        index += 1;
    }
    if abilities {
        if ability_sets.is_empty() {
            ability_sets = triage_abilities::manifested_sets(cards_dir)?;
        }
        print!("{}", triage_abilities::command(cards_dir, &ability_sets, json)?);
        return Ok(());
    }

    let (registry, _) = load_catalog(cards_dir)?;
    let matrix = load_matrix(&cards_dir.join("sets").join(format!("set-{set}-coverage.ron")))?;
    let groups = group_by_family(&matrix.entries, status_filter, family_filter.as_deref());
    for (family, entries) in &groups {
        println!("{family} ({})", entries.len());
        for entry in entries {
            let definition_id = CardDefinitionId::from_str(&entry.id)
                .map_err(|error| format!("invalid id in matrix {:?}: {error}", entry.id))?;
            let full_name = registry
                .definition(&definition_id)
                .map_or_else(|| entry.id.clone(), CardDefinition::full_name);
            println!(
                "  {} [{}] {full_name} ({}){}",
                entry.id,
                entry.status,
                entry.reference,
                if entry.interpretation.is_some() { " *interpretation recorded*" } else { "" },
            );
        }
    }
    let shown = unique_entry_count(&groups);
    println!("\n{shown} entries shown of {} total", matrix.entries.len());
    Ok(())
}

fn group_by_family<'a>(
    entries: &'a [CoverageEntry],
    status_filter: Option<Status>,
    family_filter: Option<&str>,
) -> Vec<(Family, Vec<&'a CoverageEntry>)> {
    let mut groups: Vec<(Family, Vec<&CoverageEntry>)> = Vec::new();
    for entry in entries {
        if status_filter.is_some_and(|status| entry.status != status) {
            continue;
        }
        if let Some(filter) = family_filter {
            if !entry.family.iter().any(|family| family.as_str().contains(filter)) {
                continue;
            }
        }
        for &family in &entry.family {
            match groups.iter_mut().find(|(name, _)| *name == family) {
                Some((_, group)) => group.push(entry),
                None => groups.push((family, vec![entry])),
            }
        }
    }
    groups
}

fn unique_entry_count(groups: &[(Family, Vec<&CoverageEntry>)]) -> usize {
    groups
        .iter()
        .flat_map(|(_, entries)| entries.iter().map(|entry| &entry.id))
        .collect::<BTreeSet<_>>()
        .len()
}

fn gaps(cards_dir: &Path, args: &[String]) -> Result<bool, String> {
    let mut set = 1;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            // The caller reads --strict for its exit code; here it is inert.
            "--strict" => {}
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                set = value
                    .parse()
                    .map_err(|_| format!("--set expects a number, found {value:?}"))?;
            }
            other => return Err(format!("unknown gaps option {other:?}")),
        }
        index += 1;
    }
    let (registry, unencoded) = load_catalog(cards_dir)?;
    let matrix = load_matrix(&cards_dir.join("sets").join(format!("set-{set}-coverage.ron")))?;
    let workspace = cards_dir.parent().ok_or("cards dir has no parent")?;
    let bodies = test_function_bodies(workspace)?;
    let full_name_of = |id: &str| {
        registry
            .definitions()
            .find(|definition| definition.id.to_string() == id)
            .map_or_else(|| id.to_owned(), CardDefinition::full_name)
    };
    let (pending, untested) = compute_gaps(&matrix.entries, &unencoded, &bodies);
    println!(
        "Set {set} gaps: {} Pending cards with unencoded mechanics, {} Encoded cards whose referenced tests do not exercise them",
        pending.len(),
        untested.len()
    );
    for (label, list) in [("Pending", &pending), ("Encoded", &untested)] {
        if list.is_empty() {
            continue;
        }
        println!("  {label}:");
        for id in list.iter().take(20) {
            println!("    - {}", full_name_of(id));
        }
        if list.len() > 20 {
            println!("    ... and {} more", list.len() - 20);
        }
    }
    Ok(!pending.is_empty() || !untested.is_empty())
}

/// The behavior-test sources a coverage-matrix entry may reference, keyed
/// by module name, relative to the workspace root.
fn test_function_bodies(
    workspace: &Path,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let files = [
        ("set_one_behavior", "crates/lorcana-cards/tests/set_one_behavior.rs"),
        ("set_one_abilities", "crates/lorcana-cards/tests/set_one_abilities.rs"),
        ("behavior_harness", "crates/lorcana-cards/tests/behavior_harness.rs"),
        ("set_one_shift", "crates/lorcana-cards/tests/set_one_shift.rs"),
        ("set_one_catalog", "crates/lorcana-cards/tests/set_one_catalog.rs"),
        ("set_one_representatives", "crates/lorcana-cards/tests/set_one_representatives.rs"),
        ("behavior_single_effects", "crates/lorcana-cards/tests/behavior_single_effects.rs"),
        ("behavior_clauses", "crates/lorcana-cards/tests/behavior_clauses.rs"),
        ("behavior_deck_manipulation", "crates/lorcana-cards/tests/behavior_deck_manipulation.rs"),
        ("behavior_control_flow", "crates/lorcana-cards/tests/behavior_control_flow.rs"),
        ("behavior_interactions", "crates/lorcana-cards/tests/behavior_interactions.rs"),
        ("set_two_behavior", "crates/lorcana-cards/tests/set_two_behavior.rs"),
        ("set_three_behavior", "crates/lorcana-cards/tests/set_three_behavior.rs"),
        ("set_four_behavior", "crates/lorcana-cards/tests/set_four_behavior.rs"),
        ("turn_actions", "crates/lorcana-core/tests/turn_actions"),
    ];
    let mut bodies = std::collections::BTreeMap::new();
    for (module, relative) in files {
        let source = read_test_source(&workspace.join(relative))
            .map_err(|error| format!("cannot read {relative}: {error}"))?;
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
    bodies.extend(lorcana_cards::scenario::scenario_test_bodies(&workspace.join("cards"))?);
    Ok(bodies)
}

/// Reads one test source; a directory module (e.g. `turn_actions/`) is
/// concatenated file by file, deterministically sorted, so coverage-matrix
/// references like `turn_actions::<fn>` keep resolving across the split.
fn read_test_source(path: &Path) -> Result<String, std::io::Error> {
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

fn compute_gaps(
    entries: &[CoverageEntry],
    unencoded: &BTreeSet<String>,
    bodies: &std::collections::BTreeMap<String, String>,
) -> (Vec<String>, Vec<String>) {
    let mut pending = Vec::new();
    let mut untested = Vec::new();
    for entry in entries {
        match entry.observed_status(unencoded.contains(&entry.id), bodies) {
            Status::Pending => pending.push(entry.id.clone()),
            Status::Encoded => untested.push(entry.id.clone()),
            Status::Verified => {}
        }
    }
    (pending, untested)
}

fn primitives() -> Result<(), String> {
    for (name, sample) in effect_samples()? {
        println!("// EffectExpr::{}\n{}", name, render(&sample)?);
    }
    for (name, sample) in ability_samples()? {
        println!("// AbilityExpr::{}\n{}", name, render(&sample)?);
    }
    for (name, sample) in cost_samples()? {
        println!("// CostExpr::{}\n{}", name, render(&sample)?);
    }
    for (name, sample) in play_option_samples() {
        println!("// PlayOption ({})\n{}", name, render(&sample)?);
    }
    for (name, sample) in trigger_samples() {
        println!("// TriggerExpr::{}\n{}", name, render(&sample)?);
    }
    for (name, sample) in duration_samples() {
        println!("// Duration::{}\n{}", name, render(&sample)?);
    }
    for (name, sample) in quantity_samples() {
        println!("// Quantity::{}\n{}", name, render(&sample)?);
    }
    Ok(())
}

fn render<T: serde::Serialize>(value: &T) -> Result<String, String> {
    lorcana_cards::format::to_canonical_ron(value)
}

/// Lists every unencoded placeholder in the catalog. With `--strict` the
/// command exits nonzero while any placeholder remains (the completeness
/// gate for a finished set); without it the catalog still loads for
/// testing and the placeholders are printed for the worklist.
fn validate(cards_dir: &Path, strict: bool) -> Result<i32, String> {
    let (files, manifests, printings_files) = load_corpus(cards_dir)?;

    // Build leniently first so the placeholder list is the output even
    // when strict mode will fail.
    let diagnostics =
        match CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Lenient) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics,
        };
    let placeholders: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic.code == lorcana_cards::diagnostics::DiagnosticCode::UnencodedAbility
        })
        .collect();
    for diagnostic in &placeholders {
        println!("{diagnostic}");
    }
    if placeholders.is_empty() {
        println!("no unencoded placeholders");
    }
    Ok(i32::from(strict && !placeholders.is_empty()))
}

/// Rewrites top-level `cards/*.ron` in the canonical layout, or with
/// `--check` exits nonzero while any file is unformatted.
///
/// The walk is deliberately top-level only: `cards/sets/` holds the
/// hand-maintained manifest and coverage matrix, which carry comments the
/// formatter refuses to drop, and the fixtures tree holds intentionally
/// malformed files that must never be rewritten.
fn fmt(cards_dir: &Path, check: bool) -> Result<i32, String> {
    let canonical = cards_dir.canonicalize().unwrap_or_else(|_| cards_dir.to_path_buf());
    if canonical.components().any(|component| component.as_os_str() == "fixtures") {
        return Err("fmt never touches test fixtures".to_owned());
    }
    let entries = std::fs::read_dir(cards_dir)
        .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    paths.sort();

    let read = |path: &Path| -> Result<String, String> {
        std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))
    };

    if check {
        let mut unformatted = Vec::new();
        for path in &paths {
            let input = read(path)?;
            if lorcana_cards::format::format_card_file_text(path, &input)? != input {
                unformatted.push(path.clone());
            }
        }
        for path in &unformatted {
            println!("not canonically formatted: {}", path.display());
        }
        return Ok(i32::from(!unformatted.is_empty()));
    }

    let (before, _) = load_catalog(cards_dir)?;
    for path in &paths {
        let input = read(path)?;
        let formatted = lorcana_cards::format::format_card_file_text(path, &input)?;
        if formatted != input {
            std::fs::write(path, formatted)
                .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        }
    }
    let (after, _) = load_catalog(cards_dir)?;
    if before != after {
        return Err("formatting changed the loaded registry; refusing to keep the files".to_owned());
    }
    Ok(0)
}

/// Migrates the pre-split `cards/*.ron` (embedded printings, schema
/// version 1 or 2) and `cards/sets/set-1.ron` to the current layout:
/// definition files without printings plus one per-set printings file.
/// Every output is rendered before anything is written, so a refused
/// migration leaves every file untouched.
fn migrate(cards_dir: &Path) -> Result<i32, String> {
    let entries = std::fs::read_dir(cards_dir)
        .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    paths.sort();
    let mut files = Vec::new();
    for path in &paths {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let file = lorcana_cards::migrate::parse_legacy_card_file(path, &text)
            .map_err(|diagnostic| diagnostic.to_string())?;
        files.push((path.clone(), file));
    }
    let manifest_path = cards_dir.join("sets").join("set-1.ron");
    let manifest_text = std::fs::read_to_string(&manifest_path)
        .map_err(|error| format!("cannot read {}: {error}", manifest_path.display()))?;
    let manifest = loader::parse_set_manifest(&manifest_path, &manifest_text)
        .map_err(|diagnostic| diagnostic.to_string())?;

    let migration =
        lorcana_cards::migrate::migrate_corpus(&files, &[(manifest_path.clone(), manifest)])
            .map_err(|diagnostics| {
                let lines: Vec<String> = diagnostics.iter().map(ToString::to_string).collect();
                format!("migration refused; no file was written:\n{}", lines.join("\n"))
            })?;

    let mut outputs = Vec::with_capacity(migration.files.len() + 1);
    for (path, file) in &migration.files {
        outputs.push((path.clone(), lorcana_cards::format::to_canonical_ron(file)?));
    }
    for (path, printings) in &migration.printings {
        outputs.push((path.clone(), lorcana_cards::format::to_canonical_ron(printings)?));
    }
    // The manifest is hand-maintained, so only its version line changes.
    let version_line = |version: u32| format!("schema_version: {version},");
    let migrated_manifest = manifest_text.replacen(&version_line(1), &version_line(2), 1);
    let reparsed = loader::parse_set_manifest(&manifest_path, &migrated_manifest)
        .map_err(|diagnostic| diagnostic.to_string())?;
    if migration.manifests.first().map(|(_, manifest)| manifest) != Some(&reparsed) {
        return Err(format!(
            "{}: the manifest version line is not `schema_version: 1,`",
            manifest_path.display()
        ));
    }
    outputs.push((manifest_path, migrated_manifest));

    for (path, text) in &outputs {
        std::fs::write(path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    println!(
        "migrated {} card files to schema version 2 and wrote {} printings file(s); legacy \
         condition pairs ({}):",
        migration.files.len(),
        migration.printings.len(),
        migration.conditions.len()
    );
    for mapping in &migration.conditions {
        println!("  {} / {}: {:?}", mapping.card, mapping.ability, mapping.timing);
    }
    println!("abilities reordered into printed order ({}):", migration.reordered.len());
    for card in &migration.reordered {
        println!("  {card}");
    }
    Ok(0)
}

fn binding(name: &str) -> Result<BindingId, String> {
    BindingId::new(name).map_err(|error| format!("invalid sample binding: {error:?}"))
}

fn query(zone: Zone, owner: PlayerRef, card_type: KindFilter) -> CardQuery {
    CardQuery {
        keyword: None,
        zone,
        owner,
        card_type,
        not_card_type: None,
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
        at_location: None,
    }
}

fn selection(
    zone: Zone,
    owner: PlayerRef,
    card_type: KindFilter,
    quantity: Quantity,
) -> CardSelection {
    CardSelection {
        query: query(zone, owner, card_type),
        quantity,
        chooser: Chooser::default(),
        visibility: SelectionVisibility::default(),
        distinct_by: lorcana_core::expression::values::Distinctness::default(),
    }
}

fn chosen_character() -> CardSelection {
    selection(Zone::Play, PlayerRef::Any, KindFilter::Character, Quantity::Exactly(1))
}

fn condition() -> ConditionExpr {
    ConditionExpr::Predicate(Predicate::CardExists(Box::new(query(
        Zone::Play,
        PlayerRef::You,
        KindFilter::Character,
    ))))
}

#[expect(
    clippy::unnecessary_box_returns,
    reason = "every call site stores the value in a boxed struct field"
)]
fn fixed(n: i32) -> Box<ValueExpr> {
    Box::new(ValueExpr::Fixed(n))
}

fn draw_one() -> EffectExpr {
    EffectExpr::Draw { player: PlayerRef::You, count: fixed(1), bind: None }
}

#[expect(
    clippy::too_many_lines,
    reason = "one sample per variant keeps the vocabulary reference complete"
)]
fn effect_samples() -> Result<Vec<(&'static str, EffectExpr)>, String> {
    Ok(vec![
        ("Sequence", EffectExpr::Sequence(vec![draw_one(), gain_one()])),
        ("Optional", EffectExpr::Optional { effect: Box::new(draw_one()), bind_outcome: None }),
        (
            "If",
            EffectExpr::If {
                condition: condition(),
                then_effect: Box::new(draw_one()),
                else_effect: None,
            },
        ),
        (
            "ChooseOne",
            EffectExpr::ChooseOne {
                modes: vec![draw_one(), gain_one()],
                bind_mode: None,
                chooser: Chooser::default(),
            },
        ),
        (
            "ChooseModes",
            EffectExpr::ChooseModes {
                modes: vec![draw_one()],
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
            },
        ),
        (
            "PayThen",
            EffectExpr::PayThen {
                cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(2))),
                effect: Box::new(draw_one()),
                bind_payment: None,
            },
        ),
        ("Bind", EffectExpr::Bind { name: binding("value")?, value: fixed(2) }),
        (
            "Select",
            EffectExpr::Select {
                selection: Box::new(chosen_character()),
                bind: binding("chosen")?,
            },
        ),
        (
            "ForEachPlayer",
            EffectExpr::ForEachPlayer {
                players: PerPlayerScope::AllOpponents,
                effect: Box::new(EffectExpr::LoseLore {
                    player: PlayerRef::Iterated,
                    amount: fixed(1),
                    bind: None,
                }),
                per_player_bind: None,
            },
        ),
        (
            "PhasedForEachPlayer",
            EffectExpr::PhasedForEachPlayer {
                players: PerPlayerScope::All,
                phases: vec![EffectExpr::Draw {
                    player: PlayerRef::Iterated,
                    count: fixed(7),
                    bind: None,
                }],
                per_player_bind: None,
            },
        ),
        (
            "ApplyModifier",
            EffectExpr::ApplyModifier {
                target: ObjectRef::ThisCard,
                characteristic: ModifierCharacteristic::Strength,
                amount: ValueTiming::Current(fixed(1)),
                operation: ModifierOperation::Add,
                duration: Duration::ThisTurn,
                unless: None,
            },
        ),
        (
            "ApplyModifier (quest prevention)",
            EffectExpr::ApplyModifier {
                target: ObjectRef::ThisCard,
                characteristic: ModifierCharacteristic::CanQuest,
                amount: ValueTiming::Resolved(fixed(0)),
                operation: ModifierOperation::Set,
                duration: Duration::ThisTurn,
                unless: None,
            },
        ),
        (
            "GrantAbility",
            EffectExpr::GrantAbility {
                target: ObjectRef::ThisCard,
                ability: AbilityId::new("sample_ability").map_err(|error| error.to_string())?,
                duration: Duration::IndefiniteWhileSourceInPlay,
            },
        ),
        (
            "CreateTrigger",
            EffectExpr::CreateTrigger {
                trigger: TriggerExpr::ThisCardPlayed,
                effect: Box::new(draw_one()),
                duration: Duration::ThisTurn,
                carry_bindings: Vec::new(),
            },
        ),
        (
            "CreateReplacement",
            EffectExpr::CreateReplacement {
                applies_to: condition(),
                effect: Box::new(draw_one()),
                duration: Duration::IndefiniteWhileSourceInPlay,
            },
        ),
        (
            "MoveCards",
            EffectExpr::MoveCards {
                selection: Box::new(selection(
                    Zone::Discard,
                    PlayerRef::You,
                    KindFilter::Any,
                    Quantity::Exactly(1),
                )),
                destination: Zone::Hand,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                enter_exerted: false,
                bind: None,
            },
        ),
        (
            "MoveReferencedCards",
            EffectExpr::MoveReferencedCards {
                reference: ReferenceExpr::TriggeringCard,
                expected_zone: Some(Zone::Discard),
                destination: Zone::Hand,
                placement: Placement::Top,
                destination_owner: DestinationOwner::CardOwner,
                reveal: false,
                enter_exerted: false,
                bind: None,
            },
        ),
        (
            "MoveToLocation",
            EffectExpr::MoveToLocation {
                characters: Box::new(ObjectRef::Select(Box::new(chosen_character()))),
                destination: Box::new(ObjectRef::Source),
                free_move: true,
                bind: None,
            },
        ),
        ("Exert", EffectExpr::Exert { target: ObjectRef::ThisCard, bind: None }),
        ("Ready", EffectExpr::Ready { target: ObjectRef::ThisCard }),
        (
            "DealDamage",
            EffectExpr::DealDamage {
                target: ObjectTarget::Select(Box::new(chosen_character())),
                amount: AmountSpec::Exactly(fixed(2)),
                source: Some(Box::new(ReferenceExpr::Source)),
                bind: None,
            },
        ),
        (
            "PutDamage",
            EffectExpr::PutDamage {
                target: ObjectTarget::Select(Box::new(chosen_character())),
                amount: AmountSpec::Exactly(fixed(1)),
                bind: None,
            },
        ),
        (
            "RemoveDamage",
            EffectExpr::RemoveDamage {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                amount: AmountSpec::UpTo(fixed(3)),
                bind: None,
            },
        ),
        (
            "MoveDamage",
            EffectExpr::MoveDamage {
                from: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                to: ObjectTarget::Select(Box::new(chosen_character())),
                amount: AmountSpec::UpTo(fixed(1)),
                bind: None,
            },
        ),
        ("GainLore", EffectExpr::GainLore { player: PlayerRef::You, amount: fixed(1), bind: None }),
        (
            "LoseLore",
            EffectExpr::LoseLore { player: PlayerRef::Opponent, amount: fixed(1), bind: None },
        ),
        ("Discard", EffectExpr::Discard { selection: Box::new(chosen_character()), bind: None }),
        (
            "Banish",
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                bind: None,
            },
        ),
        (
            "Banish (the triggering challenge banisher)",
            EffectExpr::Banish {
                target: ObjectTarget::Referenced(Box::new(ObjectRef::TriggeringChallengeBanisher)),
                bind: None,
            },
        ),
        (
            "Reveal",
            EffectExpr::Reveal {
                from: RevealSource::TopOfDeck { count: 2, owner: PlayerRef::You },
                visibility: SelectionVisibility::Public,
                bind: None,
                per_player_bind: None,
            },
        ),
        (
            "LookAt",
            EffectExpr::LookAt {
                from: RevealSource::TopOfDeck { count: 4, owner: PlayerRef::You },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                bind: binding("looked")?,
            },
        ),
        (
            "Search",
            EffectExpr::Search {
                from: RevealSource::Zone { zone: Zone::Deck, owner: PlayerRef::You },
                query: Box::new(query(Zone::Deck, PlayerRef::You, KindFilter::Song)),
                quantity: Quantity::Exactly(1),
                reveal: false,
                destination: Zone::Hand,
                placement: Placement::Top,
                destination_owner: DestinationOwner::EffectController,
                enter_exerted: false,
                bind: None,
            },
        ),
        (
            "Shuffle",
            EffectExpr::Shuffle { zone: Zone::Deck, owner: ShuffleScope::Player(PlayerRef::You) },
        ),
    ])
}

fn gain_one() -> EffectExpr {
    EffectExpr::GainLore { player: PlayerRef::You, amount: fixed(1), bind: None }
}

#[allow(clippy::too_many_lines)]
fn ability_samples() -> Result<Vec<(&'static str, AbilityExpr)>, String> {
    Ok(vec![
        (
            "Triggered",
            AbilityExpr::Triggered(Box::new(TriggeredAbility {
                id: None,
                trigger: TriggerExpr::ThisCardPlayed,
                triggers: Vec::new(),
                origin: None,
                name: None,
                text: None,
                condition: None,
                condition_timing: lorcana_core::expression::ability::ConditionTiming::AtTrigger,
                guard: None,
                resolution_condition: None,
                effect: draw_one(),
                usage_policy: UsagePolicy::default(),
            })),
        ),
        (
            "Activated",
            AbilityExpr::Activated(Box::new(ActivatedAbility {
                id: AbilityId::new("sample_activated").map_err(|error| error.to_string())?,
                name: None,
                text: None,
                cost: CostExpr::Exert(Box::new(selection(
                    Zone::Play,
                    PlayerRef::You,
                    KindFilter::Item,
                    Quantity::Exactly(1),
                ))),
                usage_policy: UsagePolicy::OncePerTurn,
                effect: draw_one(),
            })),
        ),
        (
            "Static",
            AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::Characteristic {
                    target: lorcana_core::expression::ability::StaticTarget::Query(Box::new(
                        CardQuery {
                            keyword: None,
                            zone: Zone::Play,
                            owner: PlayerRef::You,
                            card_type: KindFilter::Character,
                            not_card_type: None,
                            classifications: None,
                            name: Some(NameFilter {
                                name: "Sample".to_owned(),
                                mode: NameMatchMode::PrintedName,
                            }),
                            inks: None,
                            cost: None,
                            state: None,
                            stack_position: None,
                            stat: None,
                            group: None,
                            filter_group: None,
                            exclude: None,
                            at_location: None,
                        },
                    )),
                    characteristic: ModifierCharacteristic::Strength,
                    operation: ModifierOperation::Add,
                    amount: fixed(1),
                },
            })),
        ),
        (
            "Static (relational challenge prevention)",
            AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::PreventChallenge {
                    challenger: Box::new(CardQuery {
                        keyword: None,
                        zone: Zone::Play,
                        owner: PlayerRef::Any,
                        card_type: KindFilter::Character,
                        not_card_type: None,
                        classifications: None,
                        name: None,
                        inks: None,
                        cost: Some(PrintedCostFilter { op: ComparisonOp::LessOrEqual, value: 3 }),
                        state: None,
                        stack_position: None,
                        stat: None,
                        group: None,
                        filter_group: None,
                        exclude: None,
                        at_location: None,
                    }),
                    protected: lorcana_core::expression::ability::StaticTarget::Source,
                },
            })),
        ),
        (
            "Static (additional ink)",
            AbilityExpr::Static(Box::new(StaticAbility {
                id: None,
                name: None,
                text: None,
                condition: None,
                duration: Duration::IndefiniteWhileSourceInPlay,
                modifier: StaticModifier::AdditionalInk { player: PlayerRef::You, amount: 1 },
            })),
        ),
        (
            "Replacement",
            AbilityExpr::Replacement(Box::new(ReplacementAbility {
                id: None,
                name: None,
                text: None,
                applies_to: condition(),
                effect: EffectExpr::Banish {
                    target: ObjectTarget::Referenced(Box::new(ObjectRef::ThisCard)),
                    bind: None,
                },
                duration: Duration::IndefiniteWhileSourceInPlay,
            })),
        ),
    ])
}

fn cost_samples() -> Result<Vec<(&'static str, CostExpr)>, String> {
    Ok(vec![
        ("None", CostExpr::None),
        ("Ink", CostExpr::Ink(ValueExpr::Fixed(2))),
        (
            "All",
            CostExpr::All(vec![
                CostExpr::Ink(ValueExpr::Fixed(1)),
                CostExpr::Exert(Box::new(selection(
                    Zone::Play,
                    PlayerRef::You,
                    KindFilter::Character,
                    Quantity::Exactly(1),
                ))),
            ]),
        ),
        (
            "OneOf",
            CostExpr::OneOf(vec![
                CostExpr::Ink(ValueExpr::Fixed(3)),
                CostExpr::Ink(ValueExpr::Fixed(2)),
            ]),
        ),
        (
            "Exert",
            CostExpr::Exert(Box::new(selection(
                Zone::Play,
                PlayerRef::You,
                KindFilter::Character,
                Quantity::Exactly(1),
            ))),
        ),
        (
            "Discard",
            CostExpr::Discard(Box::new(selection(
                Zone::Hand,
                PlayerRef::You,
                KindFilter::Any,
                Quantity::Exactly(1),
            ))),
        ),
        (
            "Banish",
            CostExpr::Banish(Box::new(selection(
                Zone::Play,
                PlayerRef::You,
                KindFilter::Item,
                Quantity::Exactly(1),
            ))),
        ),
        (
            "MoveCards",
            CostExpr::MoveCards {
                cards: Box::new(selection(
                    Zone::Hand,
                    PlayerRef::You,
                    KindFilter::Any,
                    Quantity::Exactly(1),
                )),
                destination: Zone::Inkwell,
                placement: Placement::Top,
            },
        ),
        (
            "RemoveCounters",
            CostExpr::RemoveCounters(CounterSelection {
                counter: CounterId::new("damage").map_err(|error| error.to_string())?,
                quantity: Quantity::Exactly(1),
            }),
        ),
        (
            "LoseLore",
            CostExpr::LoseLore { player: Chooser::Controller, amount: ValueExpr::Fixed(1) },
        ),
    ])
}

fn play_option_samples() -> Vec<(&'static str, PlayOption)> {
    vec![
        (
            "normal play",
            PlayOption { kind: PlayOptionKind::Normal, cost: CostExpr::Ink(ValueExpr::Fixed(3)) },
        ),
        (
            "Shift onto a same-named character",
            PlayOption {
                kind: PlayOptionKind::Shift {
                    target_requirement: ShiftTargetRequirement::SameName,
                },
                cost: CostExpr::Ink(ValueExpr::Fixed(4)),
            },
        ),
        (
            "sing via an eligible character",
            PlayOption {
                kind: PlayOptionKind::Sing,
                cost: CostExpr::Exert(Box::new(selection(
                    Zone::Play,
                    PlayerRef::You,
                    KindFilter::Character,
                    Quantity::Exactly(1),
                ))),
            },
        ),
        ("free play", PlayOption { kind: PlayOptionKind::Free, cost: CostExpr::None }),
    ]
}

fn trigger_samples() -> Vec<(&'static str, TriggerExpr)> {
    vec![
        ("ThisCardPlayed", TriggerExpr::ThisCardPlayed),
        (
            "CardPlayed (your characters)",
            TriggerExpr::CardPlayed { kind: KindFilter::Character, player: PlayerRef::You, filter: None },
        ),
        (
            "CardPlayed (any player's items)",
            TriggerExpr::CardPlayed { kind: KindFilter::Item, player: PlayerRef::Any, filter: None },
        ),
        ("CharacterQuested (any character)", TriggerExpr::CharacterQuested { card: None, player: None }),
        (
            "CharacterQuested (your characters)",
            TriggerExpr::CharacterQuested { card: None, player: Some(PlayerRef::You) },
        ),
        (
            "CharacterQuested (the source)",
            TriggerExpr::CharacterQuested { card: Some(Box::new(ReferenceExpr::Source)), player: None },
        ),
        (
            "ChallengeDeclared (the defender)",
            TriggerExpr::ChallengeDeclared {
                participation: ChallengeDeclarationParticipation::Defender,
            },
        ),
        (
            "CharacterBanished (your characters with Bodyguard)",
            TriggerExpr::CharacterBanished {
                filter: BanishedCardFilter {
                    source: BanishedCardSource::Any,
                    owner: Some(PlayerRef::You),
                    keyword: Some(lorcana_core::expression::KeywordKind::Bodyguard),
                    classifications: None,
                    name: None,
                },
            },
        ),
        (
            "CharacterBanishedInChallenge (a controlled Broom victim)",
            TriggerExpr::CharacterBanishedInChallenge {
                participation:
                    lorcana_core::expression::values::ChallengeParticipation::AnotherControlledVictim,
                filter: Some(BanishedCardFilter {
                    classifications: Some(vec![Classification::from_unchecked("Broom".to_owned())]),
                    ..BanishedCardFilter::default()
                }),
            },
        ),
        (
            "CharacterBanishedInChallenge (the banisher)",
            TriggerExpr::CharacterBanishedInChallenge {
                participation: lorcana_core::expression::values::ChallengeParticipation::Banisher,
                filter: None,
            },
        ),
        (
            "CharacterBanishedInChallenge (a controlled victim)",
            TriggerExpr::CharacterBanishedInChallenge {
                participation:
                    lorcana_core::expression::values::ChallengeParticipation::AnotherControlledVictim,
                filter: None,
            },
        ),
    ]
}

fn duration_samples() -> Vec<(&'static str, Duration)> {
    vec![
        ("ThisTurn", Duration::ThisTurn),
        ("IndefiniteWhileSourceInPlay", Duration::IndefiniteWhileSourceInPlay),
        ("UntilStartOfNextTurn", Duration::UntilStartOfNextTurn(PlayerRef::Opponent)),
        ("DuringNextTurn", Duration::DuringNextTurn(PlayerRef::You)),
        ("DuringNextTurnOfTargetController", Duration::DuringNextTurnOfTargetController),
        ("While", Duration::While(Box::new(condition()))),
        ("UntilConsumed", Duration::UntilConsumed),
        (
            "UntilEvent",
            Duration::UntilEvent(Box::new(EventQuery::DidControllerPlayKindThisTurn {
                kind: KindFilter::Song,
            })),
        ),
    ]
}

fn quantity_samples() -> Vec<(&'static str, Quantity)> {
    vec![
        ("Exactly", Quantity::Exactly(1)),
        ("UpTo", Quantity::UpTo(2)),
        ("AtLeast", Quantity::AtLeast(1)),
        ("Between", Quantity::Between { min: 1, max: 3 }),
        ("AnyNumber", Quantity::AnyNumber),
        ("AllMatching", Quantity::AllMatching),
    ]
}

pub(crate) fn load_matrix(path: &Path) -> Result<CoverageMatrix, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    ron::from_str(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_primitive_sample_round_trips_through_serde() {
        fn round_trip<
            T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
        >(
            name: &str,
            sample: &T,
        ) {
            let rendered = render(sample).unwrap_or_else(|error| panic!("{name}: {error}"));
            let parsed: T = ron::from_str(&rendered)
                .unwrap_or_else(|error| panic!("{name}: {rendered}: {error}"));
            assert_eq!(parsed, *sample, "round-trip mismatch for {name}");
        }
        for (name, sample) in
            effect_samples().unwrap_or_else(|error| panic!("effect samples: {error}"))
        {
            round_trip(name, &sample);
        }
        for (name, sample) in
            ability_samples().unwrap_or_else(|error| panic!("ability samples: {error}"))
        {
            round_trip(name, &sample);
        }
        for (name, sample) in cost_samples().unwrap_or_else(|error| panic!("cost samples: {error}"))
        {
            round_trip(name, &sample);
        }
        for (name, sample) in play_option_samples() {
            round_trip(name, &sample);
        }
        for (name, sample) in trigger_samples() {
            round_trip(name, &sample);
        }
        for (name, sample) in duration_samples() {
            round_trip(name, &sample);
        }
        for (name, sample) in quantity_samples() {
            round_trip(name, &sample);
        }
    }

    #[test]
    fn gap_computation_splits_pending_and_untested() {
        let mut bodies = std::collections::BTreeMap::new();
        bodies.insert(
            "set_one_behavior::exercises_c".to_owned(),
            "scenario.card_in_hand(\"c\", p1, \"c\");".to_owned(),
        );
        let entries = vec![
            entry("a", Family::Vanilla, Status::Encoded, vec![]),
            entry("b", Family::Damage, Status::Pending, vec![]),
            entry(
                "c",
                Family::Damage,
                Status::Verified,
                vec!["set_one_behavior::exercises_c".to_owned()],
            ),
            entry(
                "d",
                Family::Damage,
                Status::Encoded,
                vec!["set_one_behavior::missing".to_owned()],
            ),
        ];
        let unencoded = BTreeSet::from(["b".to_owned()]);
        let (pending, untested) = compute_gaps(&entries, &unencoded, &bodies);
        assert_eq!(pending, vec!["b".to_owned()]);
        // Empty, dangling, and unexercising references leave a card Encoded;
        // Pending takes precedence rather than double-counting the card.
        assert_eq!(untested, vec!["a".to_owned(), "d".to_owned()]);
    }

    #[test]
    fn triage_grouping_filters_status_and_family() {
        let mut multi_family = entry("d", Family::Damage, Status::Verified, vec![]);
        multi_family.family.push(Family::Lore);
        let entries = vec![
            entry("a", Family::Vanilla, Status::Verified, vec![]),
            entry("b", Family::Damage, Status::Pending, vec![]),
            entry("c", Family::Damage, Status::Encoded, vec![]),
            multi_family,
        ];
        let all = group_by_family(&entries, None, None);
        assert_eq!(all.len(), 3);
        assert_eq!(unique_entry_count(&all), 4, "multi-family entries count once");
        let pending_only = group_by_family(&entries, Some(Status::Pending), None);
        assert_eq!(pending_only.len(), 1);
        assert_eq!(pending_only[0].1.len(), 1);
        let damage = group_by_family(&entries, None, Some("Damage"));
        assert_eq!(damage[0].1.len(), 3);
    }

    fn entry(id: &str, family: Family, status: Status, tests: Vec<String>) -> CoverageEntry {
        CoverageEntry {
            id: id.to_owned(),
            family: vec![family],
            status,
            reference: "TFC 001".to_owned(),
            interpretation: None,
            tests,
        }
    }

    const FMT_SAMPLE: &str = "CardFile(schema_version:2,definition:CardDefinition(id:\"fmt-sample\",name:CardName(name:\"Fmt Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Action(song:false),classifications:[],text:\"Deal 3 damage to chosen character.\",effects:[DealDamage(target:Select(CardSelection(query:CardQuery(zone:Play,owner:Any,card_type:Character),quantity:Exactly(1))),amount:Exactly(Fixed(3)))]))";

    const FMT_MANIFEST: &str = "SetDef(schema_version:2,number:1,code:Some(\"tfc\"),name:\"The First Chapter\",release_date:\"2023-08-18\",expected_gameplay_cards:Some(1))";

    const FMT_PRINTINGS: &str = "PrintingsFile(schema_version:2,printings:[PrintingEntry(definition:\"fmt-sample\",collector_number:\"099\",rarity:Uncommon,language:\"en\")])";

    fn temp_cards_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lorcana-fmt-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sets")).expect("create temp cards dir");
        dir
    }

    /// Writes the sample corpus: one definition, its manifest, and its
    /// printings file, so the registry join succeeds.
    fn write_sample(dir: &Path, sample: &str) {
        std::fs::write(dir.join("fmt-sample.ron"), sample).expect("write fixture");
        std::fs::write(dir.join("sets").join("set-1.ron"), FMT_MANIFEST).expect("write manifest");
        std::fs::write(dir.join("sets").join("set-1-printings.ron"), FMT_PRINTINGS)
            .expect("write printings");
    }

    #[test]
    fn fmt_check_fails_on_a_compact_fixture() {
        let dir = temp_cards_dir("check");
        write_sample(&dir, FMT_SAMPLE);
        assert_eq!(fmt(&dir, true), Ok(1));
        // Check mode reports without rewriting.
        assert_eq!(std::fs::read_to_string(dir.join("fmt-sample.ron")).expect("read"), FMT_SAMPLE);
    }

    #[test]
    fn fmt_writes_the_canonical_layout_and_preserves_the_registry() {
        let dir = temp_cards_dir("write");
        write_sample(&dir, FMT_SAMPLE);
        assert_eq!(fmt(&dir, false), Ok(0));
        let formatted = std::fs::read_to_string(dir.join("fmt-sample.ron")).expect("read");
        assert_ne!(formatted, FMT_SAMPLE, "the compact fixture was rewritten");
        // A second pass is a no-op and the check gate accepts the layout.
        assert_eq!(fmt(&dir, true), Ok(0));
        assert_eq!(std::fs::read_to_string(dir.join("fmt-sample.ron")).expect("read"), formatted);
    }

    #[test]
    fn fmt_refuses_files_with_comments() {
        let dir = temp_cards_dir("comments");
        write_sample(&dir, &format!("// provenance\n{FMT_SAMPLE}"));
        let error = fmt(&dir, false).expect_err("refused");
        assert!(error.contains("comments"), "{error}");
    }

    const MIGRATE_MANIFEST: &str = "SetDef(\n    schema_version: 1,\n    number: 1,\n    code: Some(\"tfc\"),\n    name: \"The First Chapter\",\n    release_date: \"2023-08-18\",\n    expected_gameplay_cards: Some(1),\n)\n";

    /// A version-1 card whose guard and resolution condition differ.
    const DIVERGENT_V1: &str = "CardFile(schema_version:1,definition:CardDefinition(id:\"divergent-sample-tester\",name:CardName(name:\"Divergent Sample\",also_named:[]),inks:[Steel],cost:3,inkable:true,kind:Character(version:\"Tester\",strength:2,willpower:2,lore:1),classifications:[],text:\"TEST RUN When you play this character, gain 1 lore.\",abilities:[Triggered(TriggeredAbility(trigger:ThisCardPlayed,guard:Some(Predicate(ControllerIsActive)),resolution_condition:Some(Not(Predicate(ControllerIsActive))),effect:GainLore(player:You,amount:Fixed(1))))]),printings:[Printing(set:1,collector_number:\"098\",rarity:Common,language:\"en\")])";

    /// The migration's input: the current definition sample re-expressed in
    /// the pre-split layout, with the printings embedded and version 1.
    fn pre_split_v1_sample() -> String {
        let mut sample = FMT_SAMPLE.replacen("schema_version:2", "schema_version:1", 1);
        sample.pop(); // the closing ')' of CardFile
        sample.push_str(
            ",printings:[Printing(set:1,collector_number:\"099\",rarity:Uncommon,language:\"en\")])",
        );
        sample
    }

    #[test]
    fn a_failing_migration_names_the_card_and_writes_nothing() {
        let dir = temp_cards_dir("migrate-refused");
        let sample = pre_split_v1_sample();
        std::fs::write(dir.join("fmt-sample.ron"), &sample).expect("write fixture");
        std::fs::write(dir.join("divergent-sample-tester.ron"), DIVERGENT_V1)
            .expect("write fixture");
        std::fs::write(dir.join("sets").join("set-1.ron"), MIGRATE_MANIFEST)
            .expect("write manifest");
        let error = migrate(&dir).expect_err("refused");
        assert!(error.contains("divergent-sample-tester"), "{error}");
        assert!(error.contains("divergent-ability-condition"), "{error}");
        assert!(!error.contains("fmt-sample"), "only the offending card is reported: {error}");
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect("read");
        assert_eq!(read("fmt-sample.ron"), sample, "a migratable card is not written either");
        assert_eq!(read("divergent-sample-tester.ron"), DIVERGENT_V1);
        assert_eq!(read("sets/set-1.ron"), MIGRATE_MANIFEST);
        assert!(
            !dir.join("sets").join("set-1-printings.ron").exists(),
            "printings are not written either"
        );
    }

    #[test]
    fn migrate_rewrites_version_one_files_to_a_loadable_version_two_catalog() {
        let dir = temp_cards_dir("migrate-ok");
        let sample = pre_split_v1_sample();
        std::fs::write(dir.join("fmt-sample.ron"), &sample).expect("write fixture");
        std::fs::write(dir.join("sets").join("set-1.ron"), MIGRATE_MANIFEST)
            .expect("write manifest");
        assert!(load_catalog(&dir).is_err(), "version 1 no longer loads");
        assert_eq!(migrate(&dir), Ok(0));
        let (registry, _) = load_catalog(&dir).expect("version 2 loads");
        assert_eq!(registry.definition_count(), 1);
        assert_eq!(registry.printings_in_set(1).count(), 1, "printings survive the migration");
        assert_eq!(fmt(&dir, true), Ok(0), "the output is canonically formatted");
        let manifest = std::fs::read_to_string(dir.join("sets").join("set-1.ron")).expect("read");
        assert_eq!(manifest, MIGRATE_MANIFEST.replace("schema_version: 1", "schema_version: 2"));
    }

    #[test]
    fn show_joins_a_definition_with_its_enchanted_printing() {
        let dir = temp_cards_dir("show-join");
        std::fs::write(dir.join("fmt-sample.ron"), FMT_SAMPLE).expect("write fixture");
        std::fs::write(dir.join("sets").join("set-1.ron"), FMT_MANIFEST).expect("write manifest");
        std::fs::write(
            dir.join("sets").join("set-1-printings.ron"),
            "PrintingsFile(schema_version:2,printings:[PrintingEntry(definition:\"fmt-sample\",collector_number:\"099\",rarity:Uncommon,language:\"en\"),PrintingEntry(definition:\"fmt-sample\",collector_number:\"216\",rarity:Enchanted,language:\"en\")])",
        )
        .expect("write printings");
        let output = show(&dir, "fmt-sample").expect("shows");
        assert!(output.contains("printings:"), "{output}");
        assert!(output.contains("collector_number: \"099\""), "{output}");
        assert!(output.contains("rarity: Enchanted"), "{output}");
        assert!(output.contains("set: 1"), "the set number joins from the manifest: {output}");
    }

    #[test]
    fn fmt_refuses_the_fixtures_tree() {
        let dir = temp_cards_dir("fixtures-guard");
        let nested = dir.join("fixtures");
        std::fs::create_dir_all(&nested).expect("create nested");
        let error = fmt(&nested, true).expect_err("refused");
        assert!(error.contains("fixtures"), "{error}");
    }

    #[test]
    fn export_catalog_is_deterministic_sorted_and_facade_shaped() {
        let dir = temp_cards_dir("export-ok");
        write_sample(&dir, FMT_SAMPLE);
        // A second card whose id sorts before the sample's: the output
        // order must be by definition id, not file discovery order. The
        // id must equal the full-name slug and every definition needs a
        // printing, so both cards get their entries.
        let earlier =
            FMT_SAMPLE.replace("fmt-sample", "aaa-earlier").replace("Fmt Sample", "Aaa Earlier");
        std::fs::write(dir.join("aaa-earlier.ron"), &earlier).expect("write fixture");
        std::fs::write(
            dir.join("sets").join("set-1.ron"),
            FMT_MANIFEST
                .replace("expected_gameplay_cards:Some(1)", "expected_gameplay_cards:Some(2)"),
        )
        .expect("write manifest");
        std::fs::write(
            dir.join("sets").join("set-1-printings.ron"),
            FMT_PRINTINGS.replace(
                "printings:[PrintingEntry(definition:\"fmt-sample\",collector_number:\"099\",rarity:Uncommon,language:\"en\")]",
                "printings:[PrintingEntry(definition:\"aaa-earlier\",collector_number:\"001\",rarity:Uncommon,language:\"en\"),PrintingEntry(definition:\"fmt-sample\",collector_number:\"099\",rarity:Uncommon,language:\"en\")]",
            ),
        )
        .expect("write printings");

        let out = dir.join("catalog.json");
        export_catalog(&dir, &out).expect("exports");
        let first = std::fs::read(&out).expect("read");
        export_catalog(&dir, &out).expect("exports again");
        assert_eq!(first, std::fs::read(&out).expect("reread"), "byte-identical rerun");

        let parsed: Vec<CardDefinition> =
            serde_json::from_slice(&first).expect("the facade payload parses");
        let ids: Vec<&str> = parsed.iter().map(|definition| definition.id.as_str()).collect();
        assert_eq!(ids, ["aaa-earlier", "fmt-sample"], "ascending, unique ids");

        // The full round trip: the payload is the registry's definitions,
        // not just their ids. The skipped-empty serde fields (`text`,
        // `keywords`, ...) deserialize back to the same empty defaults, so
        // the comparison holds field by field.
        let (registry, _) = load_catalog(&dir).expect("the catalog loads");
        let registry_definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
        assert_eq!(parsed, registry_definitions);
    }

    #[test]
    fn export_catalog_reports_a_broken_catalog_without_writing() {
        let dir = temp_cards_dir("export-broken");
        std::fs::write(dir.join("broken-sample.ron"), "CardFile(schema_version:2,")
            .expect("write fixture");
        let out = dir.join("catalog.json");
        let error = export_catalog(&dir, &out).expect_err("refused");
        assert!(error.contains("broken-sample"), "{error}");
        assert!(!out.exists(), "no output is written on failure");
    }
}
