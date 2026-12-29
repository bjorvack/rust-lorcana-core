//! Registry-versus-snapshot drift detection (`lorcana-cli crosscheck`).
//!
//! Diffs the committed card registry against a Lorcast snapshot — the
//! pinned research snapshot by default, an explicit JSON file, or a fresh
//! fetch — over identity, inks, cost, inkwell, type line,
//! classifications, set membership, collector numbers, rarity, and the
//! generated reminder text. Drift is classified, reported, and reflected
//! in the exit code; `--strict` additionally treats reminder-text drift as
//! fatal. The comparison validates the committed catalog against official
//! data; it never writes card files.
//!
//! `crosscheck --completed` runs the pinned offline crosscheck for exactly
//! the shared completed-set registry
//! (`lorcana_cards::coverage::devtool::completed_sets`) — the one list the
//! catalog tests and the gate consume. Error-level findings fail;
//! reminder-text findings remain warnings unless `--strict` makes the
//! audit explicit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_cards::coverage::devtool;
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardKind, Ink, Printing, Rarity};

use crate::snapshot::{load_snapshot, LorcastPrinting};

const LORCAST_API: &str = "https://api.lorcast.com/v0/cards/search";

/// One classified drift finding.
#[derive(Debug)]
pub(crate) struct Finding {
    /// The report class the finding belongs to.
    pub(crate) class: Class,
    /// The human-readable detail.
    pub(crate) message: String,
}

/// A report class; the class string is the report's stable label.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Class {
    /// Name or version mismatch.
    Identity,
    /// Ink mismatch.
    Inks,
    /// Ink cost mismatch.
    Cost,
    /// Inkwell eligibility mismatch.
    Inkwell,
    /// Type line mismatch.
    TypeLine,
    /// Classification mismatch.
    Classifications,
    /// Rarity mismatch, or a rarity the catalog cannot represent.
    Rarity,
    /// A snapshot printing the registry does not have.
    CollectorNumber,
    /// Generated reminder text differs from the printed text.
    ReminderText,
}

impl Class {
    fn as_str(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Inks => "inks",
            Self::Cost => "cost",
            Self::Inkwell => "inkwell",
            Self::TypeLine => "type-line",
            Self::Classifications => "classifications",
            Self::Rarity => "rarity",
            Self::CollectorNumber => "collector-number",
            Self::ReminderText => "reminder-text",
        }
    }
}

/// Everything one crosscheck run needs.
pub(crate) struct Options<'a> {
    /// The loaded card registry.
    pub(crate) registry: &'a CardRegistry,
    /// The research root holding the pinned `set-N/` snapshots.
    pub(crate) research_root: &'a Path,
    /// The fixtures root for refreshed snapshots.
    pub(crate) fixtures_root: &'a Path,
    /// The set to crosscheck.
    pub(crate) set: u16,
    /// Treat reminder-text drift as fatal.
    pub(crate) strict: bool,
    /// Crosscheck an explicit snapshot JSON instead of the pinned one.
    pub(crate) snapshot: Option<PathBuf>,
    /// Fetch a fresh snapshot from the Lorcast API first, storing it under
    /// the fixtures root with its fetch date and source.
    pub(crate) refresh: bool,
}

/// Which sets one crosscheck invocation covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scope {
    /// One explicit set.
    Single(u16),
    /// Every set in the shared completed-set registry, against its pinned
    /// snapshot.
    Completed,
}

/// One parsed crosscheck invocation.
pub(crate) struct Invocation {
    /// The sets the run covers.
    pub(crate) scope: Scope,
    /// Treat reminder-text drift as fatal.
    pub(crate) strict: bool,
    /// Crosscheck an explicit snapshot JSON instead of the pinned one.
    pub(crate) snapshot: Option<PathBuf>,
    /// Fetch a fresh snapshot from the Lorcast API first, storing it under
    /// the fixtures root with its fetch date and source.
    pub(crate) refresh: bool,
    /// The research root holding the pinned `set-N/` snapshots.
    pub(crate) research_root: PathBuf,
    /// The fixtures root for refreshed snapshots.
    pub(crate) fixtures_root: PathBuf,
}

/// Parses `crosscheck` arguments.
///
/// # Errors
///
/// Returns an error message on an unknown argument, a missing or invalid
/// `--set`, or `--completed` combined with `--set`.
pub(crate) fn parse(args: &[String], default_research: &Path) -> Result<Invocation, String> {
    let mut set: Option<u16> = None;
    let mut completed = false;
    let mut strict = false;
    let mut snapshot: Option<PathBuf> = None;
    let mut refresh = false;
    let mut research_root = default_research.to_path_buf();
    let mut fixtures_root = default_fixtures_root();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                set = Some(
                    value.parse().map_err(|_| format!("--set expects a number, got {value:?}"))?,
                );
            }
            "--completed" => completed = true,
            "--strict" => strict = true,
            "--refresh" => refresh = true,
            "--snapshot" => {
                index += 1;
                let value = args.get(index).ok_or("--snapshot requires a path")?;
                snapshot = Some(PathBuf::from(value));
            }
            "--research" => {
                index += 1;
                let value = args.get(index).ok_or("--research requires a path")?;
                research_root = PathBuf::from(value);
            }
            "--fixtures" => {
                index += 1;
                let value = args.get(index).ok_or("--fixtures requires a path")?;
                fixtures_root = PathBuf::from(value);
            }
            other => return Err(format!("unknown crosscheck argument {other:?}")),
        }
        index += 1;
    }
    if completed && set.is_some() {
        return Err("--completed and --set are mutually exclusive".to_owned());
    }
    let scope = match (completed, set) {
        (true, None) => Scope::Completed,
        (false, Some(set)) => Scope::Single(set),
        (false, None) => return Err("crosscheck requires --set N or --completed".to_owned()),
        (true, Some(_)) => return Err("--completed and --set are mutually exclusive".to_owned()),
    };
    if scope == Scope::Completed && (snapshot.is_some() || refresh) {
        return Err(
            "--completed runs the pinned offline crosscheck; --snapshot and --refresh do not apply"
                .to_owned(),
        );
    }
    Ok(Invocation { scope, strict, snapshot, refresh, research_root, fixtures_root })
}

/// Parses `crosscheck` arguments and runs the comparison.
///
/// # Errors
///
/// Returns an error message on unreadable or unparseable inputs, an unknown
/// argument, a failed live fetch, or input too long to hash.
pub(crate) fn command(
    cards_registry: &CardRegistry,
    cards_default_research: &Path,
    args: &[String],
) -> Result<i32, String> {
    let invocation = parse(args, cards_default_research)?;
    match invocation.scope {
        Scope::Completed => run_completed(cards_registry, &invocation),
        Scope::Single(set) => {
            let options = Options {
                registry: cards_registry,
                research_root: &invocation.research_root,
                fixtures_root: &invocation.fixtures_root,
                set,
                strict: invocation.strict,
                snapshot: invocation.snapshot,
                refresh: invocation.refresh,
            };
            run(&options)
        }
    }
}

/// Runs the pinned offline crosscheck for exactly the shared completed-set
/// registry. Error-level findings fail the run; reminder-text findings
/// stay visible warnings unless `--strict` makes the audit explicit.
///
/// # Errors
///
/// Returns an error message when a pinned snapshot cannot be loaded.
fn run_completed(registry: &CardRegistry, invocation: &Invocation) -> Result<i32, String> {
    let sets = devtool::completed_sets();
    let list = sets.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    println!("completed-set crosscheck over sets: {list}");
    let mut failed = Vec::new();
    for &set in sets {
        let printings = load_snapshot(&invocation.research_root, set)?.printings;
        let findings = compare(registry, set, &printings);
        if findings.is_empty() {
            println!("set {set}: crosscheck clean");
            continue;
        }
        print_findings(&findings);
        let fatal = findings.iter().any(|finding| finding.class != Class::ReminderText);
        if !fatal && !invocation.strict {
            println!(
                "set {set}: {} reminder-text finding(s) (warnings; --strict makes them fatal)",
                findings.len()
            );
            continue;
        }
        println!(
            "set {set}: {} finding(s){}",
            findings.len(),
            if invocation.strict { " (strict)" } else { "" }
        );
        failed.push(set);
    }
    if failed.is_empty() {
        println!("completed-set crosscheck passed");
        Ok(0)
    } else {
        let names = failed.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
        println!("completed-set crosscheck failed for set(s): {names}");
        Ok(1)
    }
}

/// Runs the comparison and reports the findings.
///
/// # Errors
///
/// Returns an error message when the snapshot cannot be loaded, parsed, or
/// fetched.
pub(crate) fn run(options: &Options) -> Result<i32, String> {
    let printings: Vec<LorcastPrinting> = if options.refresh {
        let (fetched, source) = fetch_live(options.set)?;
        let dir = options.fixtures_root.join("lorcast");
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
        let path = dir.join(format!("set-{}.json", options.set));
        std::fs::write(&path, &fetched)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        let meta_path = dir.join(format!("set-{}.meta.ron", options.set));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| format!("system clock is before the epoch: {error}"))?
            .as_secs();
        let meta = format!("(\n    source: \"{source}\",\n    fetched_unix: {now},\n)\n");
        std::fs::write(&meta_path, meta)
            .map_err(|error| format!("cannot write {}: {error}", meta_path.display()))?;
        println!("fetched {} prints -> {}", fetched.len(), path.display());
        parse_printings(&path, fetched.as_bytes())?
    } else if let Some(path) = &options.snapshot {
        let bytes = std::fs::read(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        parse_printings(path, &bytes)?
    } else {
        load_snapshot(options.research_root, options.set)?.printings
    };

    let findings = compare(options.registry, options.set, &printings);
    Ok(report(&findings, options.strict))
}

/// Parses one Lorcast `cards.json` payload, naming the file on failure.
fn parse_printings(path: &Path, bytes: &[u8]) -> Result<Vec<LorcastPrinting>, String> {
    serde_json::de::from_slice(bytes)
        .map_err(|error| format!("{}: invalid Lorcast cards JSON: {error}", path.display()))
}

/// Fetches the set's prints from the Lorcast API via `curl`, keeping the
/// dependency footprint at zero.
fn fetch_live(set: u16) -> Result<(String, String), String> {
    let source = format!("{LORCAST_API}?q=set:{set}&unique=prints");
    let output = std::process::Command::new("curl")
        .args(["-fsSL", &source])
        .output()
        .map_err(|error| format!("cannot run curl for the live fetch: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "lorcast fetch failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let body = String::from_utf8(output.stdout)
        .map_err(|_| "lorcast fetch returned non-UTF-8".to_owned())?;
    Ok((body, source))
}

/// Joins the registry's set printings with the snapshot on zero-stripped
/// collector numbers and classifies every drift.
fn compare(registry: &CardRegistry, set: u16, printings: &[LorcastPrinting]) -> Vec<Finding> {
    let mut findings = Vec::new();
    let by_number: BTreeMap<String, &LorcastPrinting> = printings
        .iter()
        .map(|printing| (zero_stripped(&printing.collector_number), printing))
        .collect();
    let mut joined_numbers: Vec<String> = Vec::new();

    for (definition, printing) in registry.printings_in_set(set) {
        let Some(source) = by_number.get(&zero_stripped(&printing.collector_number)) else {
            findings.push(Finding {
                class: Class::CollectorNumber,
                message: format!(
                    "{}: collector number {} has no snapshot entry",
                    definition.id, printing.collector_number
                ),
            });
            continue;
        };
        joined_numbers.push(zero_stripped(&printing.collector_number));
        compare_definition(definition, source, &mut findings);
        compare_rarity(definition, printing, source, &mut findings);
    }

    for (number, source) in &by_number {
        if !joined_numbers.contains(number) {
            findings.push(Finding {
                class: Class::CollectorNumber,
                message: format!(
                    "snapshot print {} ({}) has no registry printing in set {set}",
                    number, source.name
                ),
            });
        }
    }
    findings
}

/// Compares one definition's gameplay fields against its snapshot entry.
fn compare_definition(
    definition: &CardDefinition,
    source: &LorcastPrinting,
    findings: &mut Vec<Finding>,
) {
    // Identity compares case-insensitively: the definition slug is
    // case-independent, and upstream databases disagree on title casing
    // (lorcast spells "If it's Not Baroque" where LorcanaJSON and the
    // committed catalog spell "If It's Not Baroque").
    if !lorcast_full_name(source).eq_ignore_ascii_case(&definition.full_name()) {
        findings.push(Finding {
            class: Class::Identity,
            message: format!(
                "{}: full name {:?} but snapshot spells {:?}",
                definition.id,
                definition.full_name(),
                lorcast_full_name(source)
            ),
        });
    }

    let mut registry_inks: Vec<String> =
        definition.inks.as_slice().iter().map(|ink| ink_name(*ink)).collect();
    registry_inks.sort();
    let mut snapshot_inks = source_inks(source);
    snapshot_inks.sort();
    if snapshot_inks != registry_inks {
        findings.push(Finding {
            class: Class::Inks,
            message: format!(
                "{}: inks {:?} but snapshot spells {:?}",
                definition.id,
                registry_inks,
                source_inks(source)
            ),
        });
    }

    if definition.cost != source.cost {
        findings.push(Finding {
            class: Class::Cost,
            message: format!(
                "{}: cost {} but snapshot spells {}",
                definition.id, definition.cost, source.cost
            ),
        });
    }

    if definition.inkable != source.inkwell {
        findings.push(Finding {
            class: Class::Inkwell,
            message: format!(
                "{}: inkable {} but snapshot spells {}",
                definition.id, definition.inkable, source.inkwell
            ),
        });
    }

    let registry_types = type_line(definition);
    let snapshot_types: Vec<String> =
        source.card_type.iter().map(String::as_str).map(str::to_owned).collect();
    if registry_types != snapshot_types {
        findings.push(Finding {
            class: Class::TypeLine,
            message: format!(
                "{}: type line {:?} but snapshot spells {:?}",
                definition.id, registry_types, snapshot_types
            ),
        });
    }

    let mut registry_classifications: Vec<String> =
        definition.classifications.iter().map(|value| value.as_str().to_owned()).collect();
    registry_classifications.sort();
    let mut snapshot_classifications: Vec<String> =
        source.classifications.clone().unwrap_or_default();
    snapshot_classifications.sort();
    if registry_classifications != snapshot_classifications {
        findings.push(Finding {
            class: Class::Classifications,
            message: format!(
                "{}: classifications {:?} but snapshot spells {:?}",
                definition.id, registry_classifications, snapshot_classifications
            ),
        });
    }

    // Reminder text: generated wording versus printed wording, normalized
    // to one whitespace-collapsed, braced-glyph string. A warning unless
    // the run is strict.
    let registry_text = normalize_text(&definition.rules_text());
    let snapshot_text = normalize_text(source.text.as_deref().unwrap_or_default());
    if registry_text != snapshot_text {
        findings.push(Finding {
            class: Class::ReminderText,
            message: format!(
                "{}: generated text {:?} differs from printed text {:?}",
                definition.id, registry_text, snapshot_text
            ),
        });
    }
}

/// Compares one printing's rarity.
fn compare_rarity(
    definition: &CardDefinition,
    printing: &Printing,
    source: &LorcastPrinting,
    findings: &mut Vec<Finding>,
) {
    let Some(mapped) = map_rarity(&source.rarity) else {
        findings.push(Finding {
            class: Class::Rarity,
            message: format!(
                "{} ({}): snapshot rarity {:?} is not representable in the catalog",
                definition.id, printing.collector_number, source.rarity
            ),
        });
        return;
    };
    if mapped != printing.rarity {
        findings.push(Finding {
            class: Class::Rarity,
            message: format!(
                "{} ({}): rarity {:?} but snapshot spells {:?}",
                definition.id, printing.collector_number, printing.rarity, source.rarity
            ),
        });
    }
}

/// The snapshot's full printed name: main name plus the version.
fn lorcast_full_name(source: &LorcastPrinting) -> String {
    match &source.version {
        Some(version) => format!("{} \u{2013} {version}", source.name),
        None => source.name.clone(),
    }
}

/// The snapshot's inks, singular or collection spelling.
fn source_inks(source: &LorcastPrinting) -> Vec<String> {
    match (&source.ink, &source.inks) {
        (Some(ink), _) => vec![ink.clone()],
        (None, Some(inks)) => inks.clone(),
        (None, None) => Vec::new(),
    }
}

/// The registry type line for one definition.
fn type_line(definition: &CardDefinition) -> Vec<String> {
    match &definition.kind {
        CardKind::Character { .. } => vec!["Character".to_owned()],
        CardKind::Action { song } => {
            let mut types = vec!["Action".to_owned()];
            if *song {
                types.push("Song".to_owned());
            }
            types
        }
        CardKind::Item => vec!["Item".to_owned()],
        CardKind::Location { .. } => vec!["Location".to_owned()],
    }
}

/// The canonical ink name, matching the snapshot's spelling.
fn ink_name(ink: Ink) -> String {
    match ink {
        Ink::Amber => "Amber".to_owned(),
        Ink::Amethyst => "Amethyst".to_owned(),
        Ink::Emerald => "Emerald".to_owned(),
        Ink::Ruby => "Ruby".to_owned(),
        Ink::Sapphire => "Sapphire".to_owned(),
        Ink::Steel => "Steel".to_owned(),
    }
}

/// Maps the snapshot's rarity spelling to the catalog's rarity.
fn map_rarity(rarity: &str) -> Option<Rarity> {
    match rarity {
        "Common" => Some(Rarity::Common),
        "Uncommon" => Some(Rarity::Uncommon),
        "Rare" => Some(Rarity::Rare),
        "Super_rare" => Some(Rarity::SuperRare),
        "Legendary" => Some(Rarity::Legendary),
        "Enchanted" => Some(Rarity::Enchanted),
        "Epic" => Some(Rarity::Epic),
        "Iconic" => Some(Rarity::Iconic),
        _ => None,
    }
}

/// Normalizes rules text for comparison: braced glyphs, one whitespace run,
/// and the officially-varying Challenger reminder phrasing folded to one
/// form (CR 1.1.7: reminder text may vary; the Set-1 Simba printings spell
/// "When challenging" and "While challenging" for the same keyword).
fn normalize_text(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\u{00a4}' => normalized.push_str("{S}"),
            '\u{2bd7}' => normalized.push_str("{I}"),
            '\u{27f3}' => normalized.push_str("{E}"),
            '\u{25ca}' => normalized.push_str("{L}"),
            _ => normalized.push(character),
        }
    }
    normalized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
        .replace("when challenging", "while challenging")
}

/// Lorcast writes collector numbers unpadded; the printings files pad to
/// three digits. Join on the zero-stripped form.
fn zero_stripped(number: &str) -> String {
    let stripped = number.trim_start_matches('0');
    if stripped.is_empty() {
        "0".to_owned()
    } else {
        stripped.to_owned()
    }
}

/// Prints the findings grouped by class.
fn print_findings(findings: &[Finding]) {
    let mut by_class: BTreeMap<Class, Vec<&Finding>> = BTreeMap::new();
    for finding in findings {
        by_class.entry(finding.class).or_default().push(finding);
    }
    for (class, class_findings) in &by_class {
        println!("{} ({}):", class.as_str(), class_findings.len());
        for finding in class_findings {
            println!("  - {}", finding.message);
        }
    }
}

/// Prints the findings grouped by class and returns the exit code.
fn report(findings: &[Finding], strict: bool) -> i32 {
    if findings.is_empty() {
        println!("crosscheck clean");
        return 0;
    }
    print_findings(findings);
    let fatal = findings.iter().any(|finding| finding.class != Class::ReminderText);
    if fatal || (strict && !findings.is_empty()) {
        println!(
            "crosscheck found {} finding(s){}",
            findings.len(),
            if strict { " (strict)" } else { "" }
        );
        return 1;
    }
    println!(
        "crosscheck found {} reminder-text finding(s) (warnings; --strict makes them fatal)",
        findings.len()
    );
    0
}

fn default_fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("fixtures")
}

#[cfg(test)]
mod tests;
