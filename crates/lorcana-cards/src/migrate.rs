//! Schema migration to the current version-2 layout.
//!
//! The migration accepts the pre-split card layout — a card file with
//! embedded printings, at schema version 1 or 2 — and writes the current
//! layout: definition files without printings plus one per-set printings
//! file per set (the `extract-printings` split), sharing the version-2
//! bump with `simplify-card-expression-schema`, whose ability, text, and
//! condition transformations still apply to version-1 input.
//!
//! The migrator rewrites the typed values and refuses the whole corpus —
//! naming each offending card — unless:
//!
//! - every card's printed text reassembles exactly from the new layout
//!   ([`CardDefinition::rules_text`], version-1 input only), and
//! - the loaded registry is semantically equal before and after: the same
//!   effective conditions per timing, effects, keywords, play options,
//!   stats and printings, with every existing ability ID still resolving.
//!
//! Printed ability names come from the version-1 display text. Reading
//! that text here is a one-off authoring step, never runtime behavior.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_core::expression::{
    effective_ability_id, keyword_reminder_text, song_reminder_text, AbilityExpr, AbilityId,
    AmountSpec, BindingId, CardSelection, ConditionTiming, EffectExpr, ObjectRef, ObjectTarget,
    PlayOptionKind, TriggeredAbility,
};
use lorcana_core::schema::{
    CardDefinition, CardFile, CardKind, Printing, PrintingEntry, PrintingsFile, SchemaVersion,
    SetDef,
};

use crate::diagnostics::{Diagnostic, DiagnosticCode};
use crate::loader;
use crate::registry::{CardRegistry, Strictness};

/// The binding name the version-1 single-target templates use. Only
/// selections bound under this name are inlined: other names (`taken`,
/// `exerted`, ...) denote multi-step reuse and stay bound.
const SINGLE_TARGET_BINDING: &str = "chosen";

/// How one legacy `guard`/`resolution_condition` pair was mapped, for the
/// migration report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionMapping {
    /// The card definition ID.
    pub card: String,
    /// The printed ability name.
    pub ability: String,
    /// The timing the pair maps to.
    pub timing: ConditionTiming,
}

/// A pre-split card file with embedded printings: the migration's input
/// layout. Current card files keep printings in per-set printings files
/// instead, so this type exists only for the migration. Renamed to
/// `CardFile` so the pre-split files' RON headers deserialize unchanged.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename = "CardFile", deny_unknown_fields)]
pub struct LegacyCardFile {
    /// File schema version.
    pub schema_version: SchemaVersion,
    /// Gameplay definition.
    pub definition: CardDefinition,
    /// Physical printings of the definition, embedded in the old layout.
    /// A pre-split file without any is refused later as a definition with
    /// no printing, with a clearer diagnostic than a parse error.
    #[serde(default)]
    pub printings: Vec<Printing>,
}

/// Parses a pre-split card file (embedded printings) for migration.
///
/// # Errors
///
/// Returns a [`Diagnostic`] with code [`DiagnosticCode::Parse`] when the
/// text is malformed, uses unknown fields, or contains unknown variants.
pub fn parse_legacy_card_file(file: &Path, input: &str) -> Result<LegacyCardFile, Diagnostic> {
    loader::parse_ron(file, input)
}

/// A successful corpus migration, not yet written anywhere.
#[derive(Clone, Debug)]
pub struct CorpusMigration {
    /// Every card file in the current layout, in input order.
    pub files: Vec<(PathBuf, CardFile)>,
    /// Every manifest in the current version, in input order.
    pub manifests: Vec<(PathBuf, SetDef)>,
    /// One printings file per set the input prints, paired with its
    /// manifest by name and sorted by collector number.
    pub printings: Vec<(PathBuf, PrintingsFile)>,
    /// How each legacy condition pair was mapped.
    pub conditions: Vec<ConditionMapping>,
    /// Cards whose abilities were reordered into printed order, for review.
    pub reordered: Vec<String>,
}

/// One migrated card file with its report entries.
#[derive(Clone, Debug)]
pub struct CardMigration {
    /// The migrated file: definition only, printings split out.
    pub file: CardFile,
    /// How each legacy condition pair was mapped.
    pub conditions: Vec<ConditionMapping>,
    /// Whether the abilities were reordered into printed order.
    pub reordered: bool,
}

/// Migrates a whole corpus, proving it loads to the same semantics.
///
/// # Errors
///
/// Returns one diagnostic per offending card (or the registry diagnostics
/// when the input or output does not load); nothing is migrated then.
pub fn migrate_corpus(
    files: &[(PathBuf, LegacyCardFile)],
    manifests: &[(PathBuf, SetDef)],
) -> Result<CorpusMigration, Vec<Diagnostic>> {
    // Before-snapshot: the input corpus in the current layout, printings
    // regrouped into per-set files. Building it validates the input and is
    // the equality gate's left side.
    let (stripped, printings) = split_corpus(files, manifests);
    let before =
        CardRegistry::build_with(&stripped, manifests, &printings, Strictness::MigrationInput)?;

    let mut errors = Vec::new();
    let mut migrated = Vec::new();
    let mut conditions = Vec::new();
    let mut reordered = Vec::new();
    for (path, file) in files {
        match migrate_card_file(path, file) {
            Ok(card) => {
                if card.reordered {
                    reordered.push(card.file.definition.id.as_str().to_owned());
                }
                migrated.push((path.clone(), card.file));
                conditions.extend(card.conditions);
            }
            Err(diagnostic) => errors.push(diagnostic),
        }
    }
    let manifests: Vec<(PathBuf, SetDef)> = manifests
        .iter()
        .map(|(path, manifest)| {
            let mut manifest = manifest.clone();
            manifest.schema_version = SchemaVersion::CURRENT;
            (path.clone(), manifest)
        })
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }

    let after = CardRegistry::build_with(&migrated, &manifests, &printings, Strictness::Lenient)?;
    for (path, file) in files {
        let id = &file.definition.id;
        let result = match (before.definition(id), after.definition(id)) {
            (Some(old), Some(new)) => compare_semantics(old, new).and_then(|()| {
                // The embedded printings, with their authored set numbers,
                // must reappear unchanged in the joined per-set view: this
                // is the split-and-join round trip.
                let mut embedded = file.printings.clone();
                embedded.sort_by(|a, b| {
                    (a.set.get(), &a.collector_number).cmp(&(b.set.get(), &b.collector_number))
                });
                (embedded == after.printings_of(id))
                    .then_some(())
                    .ok_or_else(|| "the printings differ after the split".to_owned())
            }),
            _ => Err("the definition is missing after migration".to_owned()),
        };
        if let Err(message) = result {
            errors.push(mismatch(path, id.as_str(), &message));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(CorpusMigration { files: migrated, manifests, printings, conditions, reordered })
}

/// The two halves of the current layout that one split produces:
/// definition files and per-set printings files.
type SplitLayout = (Vec<(PathBuf, CardFile)>, Vec<(PathBuf, PrintingsFile)>);

/// Splits the pre-split corpus into the current layout: definition files
/// without printings, and one printings file per set with its entries
/// sorted by collector number. A printings file derives its name from the
/// manifest of its set, so the registry's name-based pairing finds it.
fn split_corpus(
    files: &[(PathBuf, LegacyCardFile)],
    manifests: &[(PathBuf, SetDef)],
) -> SplitLayout {
    let stripped: Vec<(PathBuf, CardFile)> = files
        .iter()
        .map(|(path, file)| {
            (
                path.clone(),
                CardFile {
                    schema_version: file.schema_version,
                    definition: file.definition.clone(),
                },
            )
        })
        .collect();
    let manifest_paths: BTreeMap<u16, &Path> =
        manifests.iter().map(|(path, manifest)| (manifest.number.get(), path.as_path())).collect();
    let mut grouped: BTreeMap<u16, Vec<PrintingEntry>> = BTreeMap::new();
    for (_, file) in files {
        for printing in &file.printings {
            grouped.entry(printing.set.get()).or_default().push(PrintingEntry {
                definition: file.definition.id.clone(),
                collector_number: printing.collector_number.clone(),
                rarity: printing.rarity,
                language: printing.language.clone(),
            });
        }
    }
    let printings = grouped
        .into_iter()
        .map(|(set, mut entries)| {
            entries.sort_by(|a, b| a.collector_number.cmp(&b.collector_number));
            // A set without a manifest cannot pair by name; the name still
            // identifies the set so the registry's diagnostic is specific.
            let path = manifest_paths.get(&set).map_or_else(
                || {
                    let dir = manifests.first().and_then(|(path, _)| path.parent());
                    dir.map_or_else(
                        || PathBuf::from(format!("sets/set-{set}-printings.ron")),
                        |dir| dir.join(format!("set-{set}-printings.ron")),
                    )
                },
                |manifest_path| {
                    let stem = manifest_path
                        .file_stem()
                        .and_then(std::ffi::OsStr::to_str)
                        .unwrap_or("set");
                    manifest_path.with_file_name(format!("{stem}-printings.ron"))
                },
            );
            (path, PrintingsFile { schema_version: SchemaVersion::CURRENT, printings: entries })
        })
        .collect();
    (stripped, printings)
}

/// Migrates one pre-split card file to the current layout.
///
/// # Errors
///
/// Returns a diagnostic naming the card when the file's schema version is
/// neither 1 nor current, its printed text cannot be placed on its
/// abilities, a legacy condition pair is divergent or mixed with
/// `condition`, or the printed text does not reassemble exactly. Version-2
/// input already carries the ability shape, so only the printings split
/// applies to it.
pub fn migrate_card_file(path: &Path, file: &LegacyCardFile) -> Result<CardMigration, Diagnostic> {
    let card = file.definition.id.as_str();
    if file.schema_version != SchemaVersion::new(1) && !file.schema_version.is_current() {
        return Err(Diagnostic::at_file(
            DiagnosticCode::UnsupportedSchemaVersion,
            path,
            format!(
                "{card}: only version-1 and version-2 files migrate; this file is version {}",
                file.schema_version.get()
            ),
        ));
    }
    // Version-1-only transformations: a version-2 file already carries
    // named abilities, timed conditions, derived play options, and inline
    // selections, so rewriting them again would corrupt valid data.
    let is_version_one = file.schema_version == SchemaVersion::new(1);
    let mut definition = file.definition.clone();
    let mut conditions = Vec::new();
    let mut reordered = false;
    if is_version_one {
        reordered = place_text(path, &mut definition)?;

        for ability in &mut definition.abilities {
            if let AbilityExpr::Triggered(triggered) = ability {
                if let Some(timing) = map_condition(path, card, triggered)? {
                    conditions.push(ConditionMapping {
                        card: card.to_owned(),
                        ability: triggered.name.clone().unwrap_or_default(),
                        timing,
                    });
                }
            }
        }
        if matches!(definition.kind, CardKind::Action { song: true }) {
            definition.play_options.retain(|option| option.kind != PlayOptionKind::Sing);
        }
        inline_single_use_selections(&mut definition);

        let printed = definition.rules_text();
        if printed != file.definition.text {
            return Err(mismatch(
                path,
                card,
                &format!(
                    "the printed text does not reassemble:\n  before: {:?}\n  after:  {printed:?}",
                    file.definition.text
                ),
            ));
        }
    }
    Ok(CardMigration {
        file: CardFile { schema_version: SchemaVersion::CURRENT, definition },
        conditions,
        reordered,
    })
}

fn mismatch(path: &Path, card: &str, message: &str) -> Diagnostic {
    Diagnostic::at_file(DiagnosticCode::MigrationMismatch, path, format!("{card}: {message}"))
}

// --- printed text ----------------------------------------------------------

/// Which ability kind a printed line belongs to. Only the three kinds Set 1
/// prints are recognised; a replacement ability fails loudly instead.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LineKind {
    Triggered,
    Activated,
    Static,
}

/// Splits `NAME rules text` at the end of the leading run of ALL-CAPS
/// tokens. A `{E}`-style symbol starts the rules text (activated costs).
fn split_ability_line(line: &str) -> Option<(String, String)> {
    let mut name: Vec<&str> = Vec::new();
    let mut rest = line;
    for token in line.split(' ') {
        let has_letter = token.chars().any(char::is_alphabetic);
        let all_upper = !token.chars().any(char::is_lowercase);
        if !has_letter || !all_upper || token.starts_with('{') {
            break;
        }
        name.push(token);
        rest = rest[token.len()..].strip_prefix(' ').unwrap_or("");
    }
    (!name.is_empty()).then(|| (name.join(" "), rest.to_owned()))
}

fn line_kind(text: &str) -> LineKind {
    if text.contains(" \u{2014} ") {
        LineKind::Activated
    } else if ["When ", "Whenever ", "During your turn, whenever ", "At the start ", "At the end "]
        .iter()
        .any(|opening| text.starts_with(opening))
    {
        LineKind::Triggered
    } else {
        LineKind::Static
    }
}

fn ability_line_kind(ability: &AbilityExpr) -> Option<LineKind> {
    match ability {
        AbilityExpr::Triggered(_) => Some(LineKind::Triggered),
        AbilityExpr::Activated(_) => Some(LineKind::Activated),
        AbilityExpr::Static(_) => Some(LineKind::Static),
        AbilityExpr::Replacement(_) | AbilityExpr::Unencoded { .. } => None,
    }
}

/// Moves the version-1 card text onto the abilities: generated reminder
/// lines are dropped (after checking they are exactly what the generator
/// writes), each named line becomes its ability's `name` and `text` in
/// printed order, and only an action keeps definition-level text. Returns
/// whether the abilities were reordered.
fn place_text(path: &Path, definition: &mut CardDefinition) -> Result<bool, Diagnostic> {
    let card = definition.id.as_str().to_owned();
    let fail = |message: String| mismatch(path, &card, &message);
    let original = definition.text.clone();
    let lines: Vec<&str> =
        if original.is_empty() { Vec::new() } else { original.split('\n').collect() };
    let mut cursor = 0;
    let mut expect_line = |expected: String, what: &str| -> Result<(), Diagnostic> {
        match lines.get(cursor) {
            Some(line) if *line == expected => {
                cursor += 1;
                Ok(())
            }
            found => Err(fail(format!(
                "the {what} line {found:?} is not the generated text {expected:?}"
            ))),
        }
    };
    if matches!(definition.kind, CardKind::Action { song: true }) {
        expect_line(song_reminder_text(definition.cost), "song reminder")?;
    }
    for keyword in &definition.keywords {
        expect_line(keyword_reminder_text(keyword, &definition.name.name), "keyword")?;
    }
    let rest = &lines[cursor..];

    if definition.abilities.is_empty() {
        if !rest.is_empty() && !matches!(definition.kind, CardKind::Action { .. }) {
            return Err(fail(format!("printed lines {rest:?} belong to no encoded ability")));
        }
        definition.text = rest.join("\n");
        return Ok(false);
    }
    if !definition.effects.is_empty() {
        return Err(fail("a card with both abilities and action effects needs review".to_owned()));
    }

    let mut parsed = Vec::with_capacity(rest.len());
    for line in rest {
        let (name, text) = split_ability_line(line)
            .ok_or_else(|| fail(format!("the printed line {line:?} has no ability name")))?;
        let kind = line_kind(&text);
        parsed.push((name, text, kind));
    }

    // ability index -> printed line index
    let mut line_of: Vec<Option<usize>> = vec![None; definition.abilities.len()];
    let mut used = vec![false; parsed.len()];
    for (ability_index, ability) in definition.abilities.iter().enumerate() {
        match ability {
            AbilityExpr::Unencoded { name, .. } => {
                let line = parsed
                    .iter()
                    .enumerate()
                    .position(|(index, (printed, _, _))| !used[index] && printed == name)
                    .ok_or_else(|| fail(format!("placeholder {name:?} has no printed line")))?;
                used[line] = true;
                line_of[ability_index] = Some(line);
            }
            AbilityExpr::Replacement(_) => {
                return Err(fail("replacement-ability text placement needs review".to_owned()));
            }
            _ => {}
        }
    }
    for kind in [LineKind::Triggered, LineKind::Activated, LineKind::Static] {
        let abilities: Vec<usize> = (0..definition.abilities.len())
            .filter(|&index| ability_line_kind(&definition.abilities[index]) == Some(kind))
            .collect();
        let printed: Vec<usize> =
            (0..parsed.len()).filter(|&index| !used[index] && parsed[index].2 == kind).collect();
        if abilities.len() != printed.len() {
            return Err(fail(format!(
                "{} {kind:?} abilities are encoded but {} {kind:?} lines are printed",
                abilities.len(),
                printed.len()
            )));
        }
        let assigned =
            match_lines(&definition.abilities, &abilities, &parsed, &printed).map_err(&fail)?;
        for (ability_index, line) in abilities.into_iter().zip(assigned) {
            used[line] = true;
            line_of[ability_index] = Some(line);
        }
    }

    for (ability, line) in definition.abilities.iter_mut().zip(&line_of) {
        let Some(line) = line else { continue };
        let (name, text, _) = &parsed[*line];
        set_printed(ability, name, text).map_err(&fail)?;
    }
    // Abilities follow the printed order; the equality gate compares them
    // independently of order and the report lists every reordered card.
    let mut ordered: Vec<(usize, AbilityExpr)> = line_of
        .into_iter()
        .map(|line| line.unwrap_or(usize::MAX))
        .zip(std::mem::take(&mut definition.abilities))
        .collect();
    let reordered = ordered.windows(2).any(|pair| pair[0].0 > pair[1].0);
    ordered.sort_by_key(|(line, _)| *line);
    definition.abilities = ordered.into_iter().map(|(_, ability)| ability).collect();
    definition.text = String::new();
    Ok(reordered)
}

/// The leading variant name of a value's RON form (`CardPlayed(..)` ->
/// `CardPlayed`).
fn variant_name<T: serde::Serialize>(value: &T) -> String {
    ron::to_string(value)
        .unwrap_or_default()
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

/// Whether a printed line can belong to an ability, judged independently
/// of position: an explicit ID must be the printed name's spelling, else a
/// trigger or static-modifier family the wording names must match. `None`
/// when the wording is not one the table knows.
fn line_fits(name: &str, text: &str, ability: &AbilityExpr) -> Option<bool> {
    let squash = |value: &str| value.replace('_', "");
    let explicit = match ability {
        AbilityExpr::Triggered(ability) => ability.id.as_ref(),
        AbilityExpr::Activated(ability) => Some(&ability.id),
        AbilityExpr::Static(ability) => ability.id.as_ref(),
        AbilityExpr::Replacement(ability) => ability.id.as_ref(),
        AbilityExpr::Unencoded { .. } => None,
    };
    if let Some(id) = explicit {
        let derived = AbilityId::from_name(name).ok()?;
        return Some(squash(derived.as_str()) == squash(id.as_str()));
    }
    match ability {
        AbilityExpr::Triggered(triggered) => {
            const TRIGGERS: &[(&str, &str)] = &[
                ("When you play this character", "ThisCardPlayed"),
                ("Whenever this character quests", "CharacterQuested"),
                ("Whenever you play ", "CardPlayed"),
                (
                    "During your turn, whenever this character banishes another character in a \
                     challenge",
                    "CharacterBanishedInChallenge",
                ),
            ];
            let (_, expected) = TRIGGERS.iter().find(|(opening, _)| text.starts_with(opening))?;
            Some(variant_name(&triggered.trigger) == *expected)
        }
        AbilityExpr::Static(static_ability) => {
            // First match wins; reminder parentheses are ignored because a
            // granted keyword's reminder repeats stat wording.
            const MODIFIERS: &[(&str, &str)] = &[
                ("ink an additional card", "AdditionalInk"),
                (" gain ", "GrantKeyword"),
                (" gains ", "GrantKeyword"),
                (" get +", "Characteristic"),
                (" gets +", "Characteristic"),
                (" less to play", "PaymentReduction"),
            ];
            let rules = text.split('(').next().unwrap_or(text);
            let (_, expected) = MODIFIERS.iter().find(|(wording, _)| rules.contains(wording))?;
            Some(variant_name(&static_ability.modifier) == *expected)
        }
        _ => None,
    }
}

/// Assigns the printed lines of one kind to that kind's abilities. One
/// ability takes its one line unless the wording contradicts it; several
/// abilities need exactly one assignment every line demonstrably fits, so
/// vector order never silently decides which ability gets which name.
fn match_lines(
    all: &[AbilityExpr],
    abilities: &[usize],
    parsed: &[(String, String, LineKind)],
    printed: &[usize],
) -> Result<Vec<usize>, String> {
    let fits = |ability: usize, line: usize| {
        let (name, text, _) = &parsed[line];
        line_fits(name, text, &all[ability])
    };
    if let ([ability], [line]) = (abilities, printed) {
        return if fits(*ability, *line) == Some(false) {
            Err(format!("the printed line {:?} contradicts its only candidate", parsed[*line].0))
        } else {
            Ok(vec![*line])
        };
    }
    if abilities.len() > 4 {
        return Err("too many abilities of one kind to assign printed names".to_owned());
    }
    let mut found: Vec<Vec<usize>> = Vec::new();
    let mut permutation: Vec<usize> = printed.to_vec();
    permutations(&mut permutation, 0, &mut |candidate| {
        if abilities.iter().zip(candidate).all(|(&a, &l)| fits(a, l) == Some(true)) {
            found.push(candidate.to_vec());
        }
    });
    match found.as_slice() {
        [single] => Ok(single.clone()),
        [] => Err(format!(
            "cannot tell which printed line {:?} belongs to which ability; review by hand",
            printed.iter().map(|&line| &parsed[line].0).collect::<Vec<_>>()
        )),
        _ => Err("several printed-name assignments fit; review by hand".to_owned()),
    }
}

fn permutations(items: &mut [usize], start: usize, visit: &mut dyn FnMut(&[usize])) {
    if start == items.len() {
        visit(items);
        return;
    }
    for index in start..items.len() {
        items.swap(start, index);
        permutations(items, start + 1, visit);
        items.swap(start, index);
    }
}

/// Sets the printed name and text, dropping an explicit ID that the name
/// derives anyway. Activated abilities keep their required ID.
fn set_printed(ability: &mut AbilityExpr, name: &str, text: &str) -> Result<(), String> {
    fn apply(
        id: &mut Option<AbilityId>,
        slot_name: &mut Option<String>,
        slot_text: &mut Option<String>,
        name: &str,
        text: &str,
    ) -> Result<(), String> {
        if let Some(existing) = slot_name {
            if existing != name {
                return Err(format!("ability named {existing:?} is printed as {name:?}"));
            }
        }
        *slot_name = Some(name.to_owned());
        *slot_text = (!text.is_empty()).then(|| text.to_owned());
        if id.is_some() && *id == AbilityId::from_name(name).ok() {
            *id = None;
        }
        Ok(())
    }
    match ability {
        AbilityExpr::Triggered(ability) => {
            apply(&mut ability.id, &mut ability.name, &mut ability.text, name, text)
        }
        AbilityExpr::Static(ability) => {
            apply(&mut ability.id, &mut ability.name, &mut ability.text, name, text)
        }
        AbilityExpr::Activated(ability) => {
            let mut id = None;
            apply(&mut id, &mut ability.name, &mut ability.text, name, text)
        }
        AbilityExpr::Replacement(ability) => {
            apply(&mut ability.id, &mut ability.name, &mut ability.text, name, text)
        }
        AbilityExpr::Unencoded { .. } => Ok(()),
    }
}

// --- conditions ------------------------------------------------------------

/// Maps a legacy pair to one timed condition: guard only checks at
/// trigger time, resolution only at resolution, and an identical pair at
/// both (intervening). A divergent pair is refused for review.
fn map_condition(
    path: &Path,
    card: &str,
    triggered: &mut TriggeredAbility,
) -> Result<Option<ConditionTiming>, Diagnostic> {
    let name = triggered.name.clone().unwrap_or_default();
    let (condition, timing) = match (triggered.guard.take(), triggered.resolution_condition.take())
    {
        (None, None) => return Ok(None),
        _ if triggered.condition.is_some() => {
            return Err(Diagnostic::at_file(
                DiagnosticCode::MixedAbilityCondition,
                path,
                format!("{card}: ability {name:?} sets `condition` and the legacy pair"),
            ));
        }
        (Some(guard), None) => (guard, ConditionTiming::AtTrigger),
        (None, Some(resolution)) => (resolution, ConditionTiming::AtResolution),
        (Some(guard), Some(resolution)) if guard == resolution => {
            (guard, ConditionTiming::Intervening)
        }
        (Some(guard), Some(resolution)) => {
            return Err(Diagnostic::at_file(
                DiagnosticCode::DivergentAbilityCondition,
                path,
                format!(
                    "{card}: ability {name:?} has a guard and a resolution condition that \
                         differ; review against the official text\n  guard: {guard:?}\n  \
                         resolution_condition: {resolution:?}"
                ),
            ));
        }
    };
    triggered.condition = Some(condition);
    triggered.condition_timing = timing;
    Ok(Some(timing))
}

// --- inline selections -----------------------------------------------------

fn single_target_binding() -> BindingId {
    BindingId::new(SINGLE_TARGET_BINDING).unwrap_or_else(|_| unreachable!("valid binding"))
}

/// Whether the clause tree references the single-target binding exactly
/// once besides binding it, so the selection is single-use.
fn single_use<T: serde::Serialize>(scope: &T) -> bool {
    ron::to_string(scope)
        .is_ok_and(|text| text.matches(&format!("\"{SINGLE_TARGET_BINDING}\"")).count() == 2)
}

fn inline_single_use_selections(definition: &mut CardDefinition) {
    for ability in &mut definition.abilities {
        let effect = match ability {
            AbilityExpr::Triggered(ability) => &mut ability.effect,
            AbilityExpr::Activated(ability) => &mut ability.effect,
            AbilityExpr::Replacement(ability) => &mut ability.effect,
            AbilityExpr::Static(_) | AbilityExpr::Unencoded { .. } => continue,
        };
        if single_use(effect) {
            *effect = inline(std::mem::replace(effect, EffectExpr::Sequence(Vec::new())), false);
        }
    }
    // Action roots share one binding scope, so the use count spans them;
    // a pair split across two roots is never inlined.
    if single_use(&definition.effects) {
        definition.effects =
            std::mem::take(&mut definition.effects).into_iter().map(|e| inline(e, false)).collect();
    }
}

/// Rewrites `Sequence([.., Select(bind: chosen), Op(target: chosen), ..])`
/// to `Op(target: Select(..))`. A rewritten sequence left with one clause
/// unwraps unless it is itself a sequence item, so the inverse in
/// [`expand`] is unambiguous.
fn inline(effect: EffectExpr, in_list: bool) -> EffectExpr {
    match effect {
        EffectExpr::Sequence(items) => {
            let mut out = Vec::with_capacity(items.len());
            let mut changed = false;
            let mut items = items.into_iter().map(|item| inline(item, true)).peekable();
            while let Some(item) = items.next() {
                if let EffectExpr::Select { selection, bind } = &item {
                    if bind.as_str() == SINGLE_TARGET_BINDING {
                        if let Some(inlined) =
                            items.peek().and_then(|next| with_inline_target(next, selection))
                        {
                            items.next();
                            out.push(inlined);
                            changed = true;
                            continue;
                        }
                    }
                }
                out.push(item);
            }
            if changed && !in_list && out.len() == 1 {
                out.pop().unwrap_or_else(|| unreachable!("one clause"))
            } else {
                EffectExpr::Sequence(out)
            }
        }
        other => map_children(other, &|child| inline(child, false)),
    }
}

/// Applies `f` to the standalone clause slots of the containers whose
/// clauses resolve in the ability's own binding scope.
fn map_children(effect: EffectExpr, f: &dyn Fn(EffectExpr) -> EffectExpr) -> EffectExpr {
    match effect {
        EffectExpr::Optional { effect, bind_outcome } => {
            EffectExpr::Optional { effect: Box::new(f(*effect)), bind_outcome }
        }
        EffectExpr::If { condition, then_effect, else_effect } => EffectExpr::If {
            condition,
            then_effect: Box::new(f(*then_effect)),
            else_effect: else_effect.map(|clause| Box::new(f(*clause))),
        },
        EffectExpr::ChooseOne { modes, bind_mode, chooser } => {
            EffectExpr::ChooseOne { modes: modes.into_iter().map(f).collect(), bind_mode, chooser }
        }
        EffectExpr::ChooseModes { modes, quantity, chooser } => {
            EffectExpr::ChooseModes { modes: modes.into_iter().map(f).collect(), quantity, chooser }
        }
        EffectExpr::PayThen { cost, effect, bind_payment } => {
            EffectExpr::PayThen { cost, effect: Box::new(f(*effect)), bind_payment }
        }
        other => other,
    }
}

fn is_single_target_ref(target: &ObjectRef) -> bool {
    matches!(target, ObjectRef::Binding(binding) if binding.as_str() == SINGLE_TARGET_BINDING)
}

fn is_single_target(target: &ObjectTarget) -> bool {
    matches!(target, ObjectTarget::Referenced(reference) if is_single_target_ref(reference))
}

/// The effect with its single-target binding replaced by the inline
/// selection, for the effects whose inline form resolves like the bound
/// form: no own `bind` (an inline selection would bind the selected cards
/// instead of the outcome) and exact damage amounts.
fn with_inline_target(effect: &EffectExpr, selection: &CardSelection) -> Option<EffectExpr> {
    let inline_ref = || ObjectRef::Select(Box::new(selection.clone()));
    let inline_target = || ObjectTarget::Select(Box::new(selection.clone()));
    let mut effect = effect.clone();
    let rewritten = match &mut effect {
        EffectExpr::ApplyModifier { target, .. }
        | EffectExpr::GrantAbility { target, .. }
        | EffectExpr::GrantKeyword { target, .. }
        | EffectExpr::Ready { target }
        | EffectExpr::Exert { target, bind: None }
            if is_single_target_ref(target) =>
        {
            *target = inline_ref();
            true
        }
        EffectExpr::Banish { target, bind: None }
        | EffectExpr::DealDamage { target, amount: AmountSpec::Exactly(_), bind: None, .. }
        | EffectExpr::PutDamage { target, amount: AmountSpec::Exactly(_), bind: None }
            if is_single_target(target) =>
        {
            *target = inline_target();
            true
        }
        _ => false,
    };
    rewritten.then_some(effect)
}

/// The inverse of [`inline`], used only by the equality gate: every inline
/// selection becomes `Select(bind: chosen)` followed by its bound effect,
/// spliced into an enclosing sequence or wrapped in one.
fn expand(effect: EffectExpr, in_list: bool) -> Vec<EffectExpr> {
    match effect {
        EffectExpr::Sequence(items) => vec![EffectExpr::Sequence(
            items.into_iter().flat_map(|item| expand(item, true)).collect(),
        )],
        other => {
            let other = map_children(other, &expand_standalone);
            match split_inline(other) {
                (Some(select), bound) if in_list => vec![select, bound],
                (Some(select), bound) => vec![EffectExpr::Sequence(vec![select, bound])],
                (None, effect) => vec![effect],
            }
        }
    }
}

fn expand_standalone(effect: EffectExpr) -> EffectExpr {
    let mut expanded = expand(effect, false);
    expanded.pop().unwrap_or_else(|| unreachable!("expansion yields one clause standalone"))
}

fn split_inline(mut effect: EffectExpr) -> (Option<EffectExpr>, EffectExpr) {
    let bound_ref = || ObjectRef::Binding(single_target_binding());
    let selection = match &mut effect {
        EffectExpr::ApplyModifier { target, .. }
        | EffectExpr::GrantAbility { target, .. }
        | EffectExpr::GrantKeyword { target, .. }
        | EffectExpr::Ready { target }
        | EffectExpr::Exert { target, .. } => match std::mem::replace(target, bound_ref()) {
            ObjectRef::Select(selection) => Some(selection),
            original => {
                *target = original;
                None
            }
        },
        EffectExpr::Banish { target, .. }
        | EffectExpr::DealDamage { target, .. }
        | EffectExpr::PutDamage { target, .. } => {
            match std::mem::replace(target, ObjectTarget::Referenced(Box::new(bound_ref()))) {
                ObjectTarget::Select(selection) => Some(selection),
                original @ ObjectTarget::Referenced(_) => {
                    *target = original;
                    None
                }
            }
        }
        _ => None,
    };
    let select =
        selection.map(|selection| EffectExpr::Select { selection, bind: single_target_binding() });
    (select, effect)
}

// --- semantic equality -----------------------------------------------------

fn kind_rank(ability: &AbilityExpr) -> u8 {
    match ability {
        AbilityExpr::Triggered(_) => 0,
        AbilityExpr::Activated(_) => 1,
        AbilityExpr::Static(_) => 2,
        AbilityExpr::Replacement(_) => 3,
        AbilityExpr::Unencoded { .. } => 4,
    }
}

/// What the engine reads from a definition: display text, printed names
/// and optional IDs erased (IDs are checked separately), each trigger's
/// queue-time and resolution-time conditions read through the engine's
/// own accessors, and inline selections expanded to the bound form.
fn semantic_view(definition: &CardDefinition) -> CardDefinition {
    let mut view = definition.clone();
    view.text = String::new();
    view.abilities = definition
        .abilities
        .iter()
        .map(|ability| {
            let mut ability = ability.clone();
            match &mut ability {
                AbilityExpr::Triggered(triggered) => {
                    let queue = triggered.queue_condition().cloned();
                    let resolve = triggered.resolve_condition().cloned();
                    triggered.guard = queue;
                    triggered.resolution_condition = resolve;
                    triggered.condition = None;
                    triggered.condition_timing = ConditionTiming::default();
                    triggered.id = None;
                    triggered.name = None;
                    triggered.text = None;
                    triggered.effect = expand_standalone(triggered.effect.clone());
                }
                AbilityExpr::Activated(activated) => {
                    activated.name = None;
                    activated.text = None;
                    activated.effect = expand_standalone(activated.effect.clone());
                }
                AbilityExpr::Static(static_ability) => {
                    static_ability.id = None;
                    static_ability.name = None;
                    static_ability.text = None;
                }
                AbilityExpr::Replacement(replacement) => {
                    replacement.id = None;
                    replacement.name = None;
                    replacement.text = None;
                    replacement.effect = expand_standalone(replacement.effect.clone());
                }
                AbilityExpr::Unencoded { text, .. } => text.clear(),
            }
            ability
        })
        .collect();
    // Order-independent: printed order may differ from the version-1
    // vector order, which `migrate` reports for review.
    view.abilities.sort_by_cached_key(|ability| (kind_rank(ability), format!("{ability:?}")));
    view.effects = definition.effects.iter().cloned().map(expand_standalone).collect();
    view
}

fn explicit_and_effective_ids(ability: &AbilityExpr) -> (Option<AbilityId>, Option<AbilityId>) {
    let (id, name) = match ability {
        AbilityExpr::Triggered(ability) => (ability.id.clone(), ability.name.as_deref()),
        AbilityExpr::Activated(ability) => (Some(ability.id.clone()), ability.name.as_deref()),
        AbilityExpr::Static(ability) => (ability.id.clone(), ability.name.as_deref()),
        AbilityExpr::Replacement(ability) => (ability.id.clone(), ability.name.as_deref()),
        AbilityExpr::Unencoded { .. } => (None, None),
    };
    let effective = effective_ability_id(id.as_ref(), name);
    (id, effective)
}

fn compare_semantics(before: &CardDefinition, after: &CardDefinition) -> Result<(), String> {
    let (old, new) = (semantic_view(before), semantic_view(after));
    if old.abilities != new.abilities {
        return Err(format!(
            "the abilities' loaded semantics differ\n  before: {:?}\n  after:  {:?}",
            old.abilities, new.abilities
        ));
    }
    if old != new {
        return Err(format!(
            "the definition's loaded semantics differ\n  before: {old:?}\n  after:  {new:?}"
        ));
    }
    // Every ID an ability was addressable by stays some ability's
    // effective ID.
    let effective: Vec<AbilityId> = after
        .abilities
        .iter()
        .filter_map(|ability| explicit_and_effective_ids(ability).1)
        .collect();
    for ability in &before.abilities {
        if let (Some(explicit), _) = explicit_and_effective_ids(ability) {
            if !effective.contains(&explicit) {
                return Err(format!("ability ID {explicit:?} no longer resolves"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader;

    fn manifest() -> (PathBuf, SetDef) {
        let path = PathBuf::from("cards/sets/set-1.ron");
        let manifest = loader::parse_set_manifest(
            &path,
            "SetDef(schema_version: 1, number: 1, code: Some(\"tfc\"), name: \"The First \
             Chapter\", release_date: \"2023-08-18\", expected_gameplay_cards: None)",
        )
        .expect("manifest parses");
        (path, manifest)
    }

    const ANNA_V1: &str = r#"CardFile(schema_version: 1, definition: CardDefinition(
        id: "anna-heir-to-arendelle", name: CardName(name: "Anna", also_named: []),
        inks: [Amethyst], cost: 4, inkable: true,
        kind: Character(version: "Heir to Arendelle", strength: 2, willpower: 4, lore: 2),
        classifications: ["Storyborn", "Hero", "Queen"],
        text: "LOVING HEART When you play this character, if you have a character named Elsa in play, choose an opposing character. The chosen character doesn't ready at the start of their next turn.",
        abilities: [Triggered(TriggeredAbility(
            trigger: ThisCardPlayed,
            guard: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Elsa", mode: PrintedName)))))),
            resolution_condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You, card_type: Character, name: Some(NameFilter(name: "Elsa", mode: PrintedName)))))),
            effect: Sequence([
                Select(selection: CardSelection(query: CardQuery(zone: Play, owner: Opponent, card_type: Character), quantity: Exactly(1)), bind: "chosen"),
                ApplyModifier(target: Binding("chosen"), characteristic: CanReady, amount: Resolved(Fixed(0)), operation: Set, duration: DuringNextTurnOfTargetController),
            ]),
        ))],
    ), printings: [Printing(set: 1, collector_number: "035", rarity: Uncommon, language: "en")])"#;

    fn anna() -> (PathBuf, LegacyCardFile) {
        let path = PathBuf::from("cards/anna-heir-to-arendelle.ron");
        let file = parse_legacy_card_file(&path, ANNA_V1).expect("v1 parses");
        (path, file)
    }

    #[test]
    fn a_version_one_card_migrates_to_the_version_two_shape() {
        let (path, file) = anna();
        let migration = migrate_corpus(&[(path, file)], &[manifest()]).expect("migrates");
        let (_, migrated) = &migration.files[0];
        assert_eq!(migrated.schema_version, SchemaVersion::CURRENT);
        assert_eq!(migrated.definition.text, "");
        let AbilityExpr::Triggered(triggered) = &migrated.definition.abilities[0] else {
            panic!("triggered ability expected");
        };
        assert_eq!(triggered.name.as_deref(), Some("LOVING HEART"));
        assert!(triggered.text.as_deref().is_some_and(|text| text.starts_with("When you play")));
        assert_eq!(triggered.condition_timing, ConditionTiming::Intervening);
        assert!(triggered.guard.is_none() && triggered.resolution_condition.is_none());
        assert!(
            matches!(
                &triggered.effect,
                EffectExpr::ApplyModifier { target: ObjectRef::Select(_), .. }
            ),
            "the single-use selection is inlined: {:?}",
            triggered.effect
        );
        assert_eq!(
            migration.conditions,
            vec![ConditionMapping {
                card: "anna-heir-to-arendelle".to_owned(),
                ability: "LOVING HEART".to_owned(),
                timing: ConditionTiming::Intervening,
            }]
        );
        let rendered = crate::format::to_canonical_ron(migrated).expect("renders");
        assert!(rendered.contains("query: OpposingCharacter"), "{rendered}");
        // The printings split out into one per-set file, sorted by
        // collector number and named after the manifest.
        assert_eq!(migration.printings.len(), 1);
        let (printings_path, printings) = &migration.printings[0];
        assert_eq!(printings_path, &PathBuf::from("cards/sets/set-1-printings.ron"));
        assert_eq!(printings.schema_version, SchemaVersion::CURRENT);
        assert_eq!(
            printings.printings,
            vec![PrintingEntry {
                definition: "anna-heir-to-arendelle".parse().expect("id"),
                collector_number: "035".to_owned(),
                rarity: lorcana_core::schema::Rarity::Uncommon,
                language: "en".to_owned(),
            }]
        );
    }

    #[test]
    fn a_version_two_card_only_splits_its_printings() {
        // The repository state the printings split migrates: a current-
        // version card with embedded printings and the finished ability
        // shape, derived here from the v1 card's migrated definition.
        let path = PathBuf::from("cards/anna-heir-to-arendelle.ron");
        let v1 = parse_legacy_card_file(&path, ANNA_V1).expect("v1 parses");
        let migrated_definition = migrate_card_file(&path, &v1).expect("migrates").file.definition;
        let file = LegacyCardFile {
            schema_version: SchemaVersion::CURRENT,
            definition: migrated_definition,
            printings: v1.printings.clone(),
        };
        let migration =
            migrate_corpus(&[(path.clone(), file.clone())], &[manifest()]).expect("migrates");
        let (migrated_path, migrated) = &migration.files[0];
        assert_eq!(migrated_path, &path);
        assert_eq!(migrated.schema_version, SchemaVersion::CURRENT);
        assert_eq!(migrated.definition, file.definition, "no ability rewriting for version 2");
        assert!(migration.conditions.is_empty() && migration.reordered.is_empty());
        let (_, printings) = &migration.printings[0];
        assert_eq!(printings.printings.len(), 1);
        assert_eq!(printings.printings[0].definition.as_str(), "anna-heir-to-arendelle");
        assert_eq!(printings.printings[0].collector_number, "035");
    }

    #[test]
    fn printings_group_into_one_sorted_file_per_set() {
        let manifest_one = manifest();
        let manifest_two_path = PathBuf::from("cards/sets/set-2.ron");
        let manifest_two = loader::parse_set_manifest(
            &manifest_two_path,
            "SetDef(schema_version: 1, number: 2, code: None, name: \"Rise of the \
             Floodborn\", release_date: \"2023-11-17\", expected_gameplay_cards: None)",
        )
        .expect("manifest parses");
        let path = PathBuf::from("cards/anna-heir-to-arendelle.ron");
        let file = parse_legacy_card_file(&path, ANNA_V1).expect("v1 parses");
        let mut reprinted = file.clone();
        reprinted.printings.push(Printing {
            set: lorcana_core::schema::SetNumber::new(2).expect("set"),
            collector_number: "101".to_owned(),
            rarity: lorcana_core::schema::Rarity::Rare,
            language: "en".to_owned(),
        });
        let migration = migrate_corpus(
            &[(path, reprinted)],
            &[manifest_one, (manifest_two_path, manifest_two)],
        )
        .expect("migrates");
        let paths: Vec<&Path> =
            migration.printings.iter().map(|(path, _)| path.as_path()).collect();
        assert_eq!(
            paths,
            vec![
                &PathBuf::from("cards/sets/set-1-printings.ron"),
                &PathBuf::from("cards/sets/set-2-printings.ron"),
            ]
        );
        let (_, set_two) = &migration.printings[1];
        assert_eq!(set_two.printings.len(), 1);
        assert_eq!(set_two.printings[0].definition.as_str(), "anna-heir-to-arendelle");
    }

    #[test]
    fn a_printings_set_without_a_manifest_is_refused() {
        let path = PathBuf::from("cards/anna-heir-to-arendelle.ron");
        let mut file = parse_legacy_card_file(&path, ANNA_V1).expect("v1 parses");
        file.printings[0].set = lorcana_core::schema::SetNumber::new(9).expect("set");
        let error = migrate_corpus(&[(path, file)], &[manifest()]).expect_err("no manifest");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::UnknownSetReference));
    }

    #[test]
    fn a_divergent_condition_pair_fails_naming_the_card() {
        let (path, _) = anna();
        let divergent = ANNA_V1.replacen(
            "resolution_condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: You,",
            "resolution_condition: Some(Predicate(CardExists(CardQuery(zone: Play, owner: Opponent,",
            1,
        );
        let file = parse_legacy_card_file(&path, &divergent).expect("v1 parses");
        let errors = migrate_corpus(&[(path, file)], &[manifest()]).expect_err("refused");
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, DiagnosticCode::DivergentAbilityCondition);
        assert!(errors[0].message.contains("anna-heir-to-arendelle"), "{}", errors[0].message);
        assert!(errors[0].message.contains("LOVING HEART"), "{}", errors[0].message);
    }

    #[test]
    fn unplaceable_printed_text_fails_naming_the_card() {
        let (path, _) = anna();
        let unnamed = ANNA_V1.replacen("LOVING HEART When", "When", 1);
        let file = parse_legacy_card_file(&path, &unnamed).expect("v1 parses");
        let errors = migrate_corpus(&[(path, file)], &[manifest()]).expect_err("refused");
        assert_eq!(errors[0].code, DiagnosticCode::MigrationMismatch);
        assert!(errors[0].message.starts_with("anna-heir-to-arendelle:"), "{}", errors[0].message);
    }

    #[test]
    fn the_equality_gate_reads_conditions_through_the_engine_accessors() {
        let (_, file) = anna();
        let migrated = migrate_card_file(Path::new("cards/anna-heir-to-arendelle.ron"), &file)
            .expect("migrates")
            .file;
        assert_eq!(compare_semantics(&file.definition, &migrated.definition), Ok(()));
        // Dropping the resolution-time half of the intervening check is a
        // semantic change the gate must see.
        let mut changed = migrated.definition.clone();
        if let AbilityExpr::Triggered(triggered) = &mut changed.abilities[0] {
            triggered.condition_timing = ConditionTiming::AtTrigger;
        }
        assert!(compare_semantics(&file.definition, &changed).is_err());
    }

    #[test]
    fn inline_and_expand_are_inverse_on_sequence_items_and_standalone_slots() {
        let (_, file) = anna();
        let AbilityExpr::Triggered(triggered) = &file.definition.abilities[0] else {
            panic!("triggered ability expected");
        };
        let bound = triggered.effect.clone();
        let standalone = inline(bound.clone(), false);
        assert!(!matches!(standalone, EffectExpr::Sequence(_)), "unwrapped: {standalone:?}");
        assert_eq!(expand_standalone(standalone), bound);

        let EffectExpr::Sequence(mut items) = bound.clone() else { panic!("sequence") };
        items.push(EffectExpr::Draw {
            player: lorcana_core::expression::PlayerRef::You,
            count: Box::new(lorcana_core::expression::ValueExpr::Fixed(1)),
            bind: None,
        });
        let longer = EffectExpr::Sequence(items);
        let nested = EffectExpr::Sequence(vec![bound]);
        for original in [longer, nested] {
            let inlined = inline(original.clone(), false);
            assert_ne!(inlined, original);
            assert_eq!(expand_standalone(inlined), original);
        }
    }

    /// Regression: Maurice's version-1 abilities are stored in the reverse
    /// of printed order. Assigning names by position swapped them; the
    /// wording must decide.
    #[test]
    fn printed_names_follow_the_wording_not_the_vector_order() {
        const MAURICE_V1: &str = r#"CardFile(schema_version: 1, definition: CardDefinition(
            id: "maurice-world-famous-inventor", name: CardName(name: "Maurice", also_named: []),
            inks: [Sapphire], cost: 6, inkable: true,
            kind: Character(version: "World-Famous Inventor", strength: 2, willpower: 7, lore: 2),
            classifications: ["Storyborn"],
            text: "GIVE IT A TRY Whenever this character quests, you pay 2 {I} less for the next item you play this turn.\nIT WORKS! Whenever you play an item, you may draw a card.",
            abilities: [
                Triggered(TriggeredAbility(trigger: CardPlayed(kind: Item, player: You), effect: Optional(effect: Draw(player: You, count: Fixed(1)), bind_outcome: None))),
                Triggered(TriggeredAbility(trigger: CharacterQuested(card: Some(Source)), effect: CreatePaymentReduction(amount: Fixed(2), kind: Some(Item), duration: ThisTurn))),
            ],
        ), printings: [Printing(set: 1, collector_number: "142", rarity: Rare, language: "en")])"#;
        let path = PathBuf::from("cards/maurice-world-famous-inventor.ron");
        let file = parse_legacy_card_file(&path, MAURICE_V1).expect("v1 parses");
        let card = migrate_card_file(&path, &file).expect("migrates");
        assert!(card.reordered);
        let named: Vec<(String, String)> = card
            .file
            .definition
            .abilities
            .iter()
            .map(|ability| {
                let AbilityExpr::Triggered(triggered) = ability else { panic!("triggered") };
                (triggered.name.clone().unwrap_or_default(), variant_name(&triggered.trigger))
            })
            .collect();
        assert_eq!(
            named,
            vec![
                ("GIVE IT A TRY".to_owned(), "CharacterQuested".to_owned()),
                ("IT WORKS!".to_owned(), "CardPlayed".to_owned()),
            ]
        );
    }

    #[test]
    fn ability_lines_split_at_the_end_of_the_printed_name() {
        assert_eq!(
            split_ability_line("SHOW ME {E}, 3 {I} \u{2014} Draw a card."),
            Some(("SHOW ME".to_owned(), "{E}, 3 {I} \u{2014} Draw a card.".to_owned()))
        );
        assert_eq!(
            split_ability_line("TAKE A BITE... 1 {I}, Banish this item \u{2014} Exert."),
            Some((
                "TAKE A BITE...".to_owned(),
                "1 {I}, Banish this item \u{2014} Exert.".to_owned()
            ))
        );
        assert_eq!(split_ability_line("Banish chosen item."), None);
    }
}
