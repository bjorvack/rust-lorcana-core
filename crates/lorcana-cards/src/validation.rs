//! Structural validation of loaded card files and set manifests.
//!
//! Structural checks prove the loaded data is coherent per the schema:
//! identity (filename and ID versus full-name slug), ink collections, kind
//! statistics and bounds, keyword parameters, printing uniqueness, and set
//! manifest shape. Every rejection is a collected diagnostic with a stable
//! code, so authors can fix a whole file in one pass instead of failing on
//! the first unrelated error.
//!
//! `serde(transparent)` newtypes deserialize as their inner values, which
//! bypasses the checked constructors in `lorcana-core`; these checks
//! restore those invariants on the loading side.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_core::expression::Keyword;
use lorcana_core::schema::{
    CardDefinition, CardFile, CardKind, PrintingsFile, SchemaVersion, SetDef,
};

use crate::diagnostics::{Diagnostic, DiagnosticCode};

/// The highest sensible ink cost for a card.
pub const MAX_COST: u8 = 10;
/// The highest sensible printed value for a character statistic.
pub const MAX_STAT: i32 = 99;

/// Validates one card file against all structural rules.
#[must_use]
pub fn validate_card_file(path: &Path, card: &CardFile) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if let Some(diagnostic) = validate_schema_version(path, card.schema_version) {
        diagnostics.push(diagnostic);
    }
    validate_filename(path, card, &mut diagnostics);
    validate_definition(path, &card.definition, &mut diagnostics);
    diagnostics
}

/// Validates one per-set printings file against all structural rules:
/// version, file naming, and non-empty collector numbers and languages.
/// Joining (manifest pairing, dangling references, duplicates) happens when
/// the registry is built.
#[must_use]
pub fn validate_printings_file(path: &Path, file: &PrintingsFile) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if let Some(diagnostic) = validate_schema_version(path, file.schema_version) {
        diagnostics.push(diagnostic);
    }
    validate_printings_file_name(path, &mut diagnostics);
    for entry in &file.printings {
        if entry.collector_number.trim().is_empty() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::EmptyName,
                path,
                "collector number must not be empty",
            ));
        }
        if entry.language.trim().is_empty() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::EmptyName,
                path,
                "language must not be empty",
            ));
        }
    }
    diagnostics
}

/// The suffix that pairs a printings file with its set manifest:
/// `set-1-printings.ron` belongs to `set-1.ron`.
const PRINTINGS_FILE_SUFFIX: &str = "-printings";

/// The manifest stem a printings file at `path` must pair with, or `None`
/// when the stem does not carry the `-printings` suffix.
pub(crate) fn printings_file_manifest_stem(path: &Path) -> Option<String> {
    let stem = path.file_stem().and_then(std::ffi::OsStr::to_str)?;
    stem.strip_suffix(PRINTINGS_FILE_SUFFIX).map(str::to_owned)
}

/// A printings file is named after its set manifest, so the pairing is
/// navigational data the loader can validate without parsing set numbers.
fn validate_printings_file_name(path: &Path, diagnostics: &mut Vec<Diagnostic>) {
    if printings_file_manifest_stem(path).is_none() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::FilenameMismatch,
            path,
            format!(
                "printings file stem must be its set manifest's stem plus \
                 {PRINTINGS_FILE_SUFFIX:?}, as in set-1{PRINTINGS_FILE_SUFFIX}.ron"
            ),
        ));
    }
}

/// Validates the schema version against the loader's supported version.
///
/// This is the migration hook: additive evolution keeps the version and
/// loads, while semantic changes bump the version and must extend this
/// check with an explicit migration before old files load again.
#[must_use]
pub fn validate_schema_version(path: &Path, version: SchemaVersion) -> Option<Diagnostic> {
    (!version.is_current()).then(|| {
        Diagnostic::at_file(
            DiagnosticCode::UnsupportedSchemaVersion,
            path,
            format!(
                "schema version {} is not understood; this loader understands version {}",
                version.get(),
                SchemaVersion::CURRENT.get()
            ),
        )
    })
}

/// Validates a set manifest.
#[must_use]
pub fn validate_set_manifest(path: &Path, manifest: &SetDef) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    if let Some(diagnostic) = validate_schema_version(path, manifest.schema_version) {
        diagnostics.push(diagnostic);
    }
    if let Some(code) = &manifest.code {
        let valid = !code.as_str().is_empty()
            && code.as_str().bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !valid {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidSetCode,
                path,
                format!("set code {:?} must be non-empty lowercase alphanumeric", code.as_str()),
            ));
        }
    }
    if manifest.name.trim().is_empty() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::EmptySetName,
            path,
            "set name must not be empty",
        ));
    }
    if !is_calendar_shaped_date(&manifest.release_date) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidReleaseDate,
            path,
            format!(
                "release date {:?} must be a YYYY-MM-DD calendar-shaped date",
                manifest.release_date
            ),
        ));
    }
    if manifest.expected_gameplay_cards == Some(0) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::NumericBound,
            path,
            "expected gameplay cards must be at least one when present",
        ));
    }
    diagnostics
}

/// Validates every file in a corpus and rejects duplicate gameplay IDs,
/// identifying both sources of each duplicate.
#[must_use]
pub fn validate_corpus(files: &[(PathBuf, CardFile)]) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen_ids: BTreeMap<&str, &Path> = BTreeMap::new();
    for (path, card) in files {
        diagnostics.extend(validate_card_file(path, card));
        let id = card.definition.id.as_str();
        if let Some(first_path) = seen_ids.get(id) {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::DuplicateDefinitionId,
                path,
                format!("gameplay ID {id:?} is already defined in {}", first_path.display()),
            ));
        } else {
            seen_ids.insert(id, path);
        }
    }
    diagnostics
}

fn validate_filename(path: &Path, card: &CardFile, diagnostics: &mut Vec<Diagnostic>) {
    let Some(stem) = path.file_stem().and_then(std::ffi::OsStr::to_str) else {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::FilenameMismatch,
            path,
            "file path has no usable stem to compare with the definition ID",
        ));
        return;
    };
    if stem != card.definition.id.as_str() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::FilenameMismatch,
            path,
            format!(
                "filename stem {stem:?} must equal the definition ID {:?}",
                card.definition.id.as_str()
            ),
        ));
    }
}

fn validate_definition(
    path: &Path,
    definition: &CardDefinition,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match definition.expected_id() {
        Ok(expected) if expected == definition.id => {}
        Ok(expected) => diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::DefinitionIdMismatch,
            path,
            format!(
                "definition ID {:?} must equal the full-name slug {:?}",
                definition.id.as_str(),
                expected.as_str()
            ),
        )),
        Err(_) => diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::DefinitionIdMismatch,
            path,
            "full name produces an empty slug, so no valid definition ID exists",
        )),
    }

    if definition.name.name.trim().is_empty() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::EmptyName,
            path,
            "main name must not be empty",
        ));
    }
    for name in &definition.name.also_named {
        if name.trim().is_empty() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::EmptyName,
                path,
                "additional matching names must not be empty",
            ));
        }
    }

    let inks = definition.inks.as_slice();
    if inks.is_empty() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::InvalidInkSet,
            path,
            "ink collection must not be empty",
        ));
    } else {
        for (index, ink) in inks.iter().enumerate() {
            if inks[..index].contains(ink) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidInkSet,
                    path,
                    format!("ink collection lists {ink:?} more than once"),
                ));
            }
        }
    }

    if definition.cost > MAX_COST {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::NumericBound,
            path,
            format!("cost {} exceeds the maximum of {MAX_COST}", definition.cost),
        ));
    }

    if definition.deck_copy_limit == Some(0) {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::NumericBound,
            path,
            "deck copy limit must be at least one when present",
        ));
    }

    validate_kind(path, &definition.kind, diagnostics);
    validate_keywords(path, &definition.keywords, diagnostics);
    validate_play_option_costs(path, definition, diagnostics);
    for classification in &definition.classifications {
        if !classification.is_known() {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidClassification,
                path,
                format!(
                    "classification {:?} is not in the allowed-value registry",
                    classification.as_str()
                ),
            ));
        }
    }
}

fn validate_kind(path: &Path, kind: &CardKind, diagnostics: &mut Vec<Diagnostic>) {
    match kind {
        CardKind::Character { version, strength, willpower, lore } => {
            check_version(path, version, diagnostics);
            check_stats(
                path,
                &[("strength", *strength), ("willpower", *willpower), ("lore", *lore)],
                diagnostics,
            );
        }
        CardKind::Location { version, move_cost, willpower, lore } => {
            check_version(path, version, diagnostics);
            check_stats(
                path,
                &[("move_cost", *move_cost), ("willpower", *willpower), ("lore", *lore)],
                diagnostics,
            );
        }
        CardKind::Action { .. } | CardKind::Item => {}
    }
}

fn check_version(path: &Path, version: &str, diagnostics: &mut Vec<Diagnostic>) {
    if version.trim().is_empty() {
        diagnostics.push(Diagnostic::at_file(
            DiagnosticCode::EmptyName,
            path,
            "version must not be empty",
        ));
    }
}

fn check_stats(path: &Path, stats: &[(&str, i32)], diagnostics: &mut Vec<Diagnostic>) {
    for (name, value) in stats {
        if !(0..=MAX_STAT).contains(value) {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::NumericBound,
                path,
                format!("{name} {value} is outside 0..={MAX_STAT}"),
            ));
        }
    }
}

/// The shared message for a Shift declared with no cost, used by both the
/// keyword-instance check and the play-option check.
const FREE_SHIFT_COST_MESSAGE: &str =
    "Shift cost must not be free; free play is a play option, not a cost";

/// Rejects a Shift play option declared with no cost: free play is its own
/// play option, not an empty cost expression.
fn validate_play_option_costs(
    path: &Path,
    definition: &CardDefinition,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for option in &definition.play_options {
        if matches!(option.kind, lorcana_core::expression::PlayOptionKind::Shift { .. })
            && matches!(option.cost, lorcana_core::expression::cost::CostExpr::None)
        {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidPlayOption,
                path,
                FREE_SHIFT_COST_MESSAGE,
            ));
        }
    }
}

fn validate_keywords(path: &Path, keywords: &[Keyword], diagnostics: &mut Vec<Diagnostic>) {
    for keyword in keywords {
        match keyword {
            Keyword::Challenger(amount) if *amount <= 0 => diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidKeywordParameter,
                path,
                format!("Challenger parameter {amount} must be positive"),
            )),
            Keyword::Singer(amount) if *amount == 0 => diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidKeywordParameter,
                path,
                "Singer parameter must be at least one",
            )),
            Keyword::SingTogether(amount) if *amount == 0 => diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidKeywordParameter,
                path,
                "Sing Together parameter must be at least one",
            )),
            Keyword::Resist(amount) if *amount <= 0 => diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::InvalidKeywordParameter,
                path,
                format!("Resist parameter {amount} must be positive"),
            )),
            Keyword::Shift { cost, .. }
                if matches!(&**cost, lorcana_core::expression::cost::CostExpr::None) =>
            {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidKeywordParameter,
                    path,
                    FREE_SHIFT_COST_MESSAGE,
                ));
            }
            Keyword::Shift {
                target_requirement:
                    lorcana_core::expression::cost::ShiftTargetRequirement::Named(names),
                ..
            } if names.is_empty() || names.iter().any(|name| name.trim().is_empty()) => {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::InvalidKeywordParameter,
                    path,
                    "a named Shift target requires at least one non-empty name",
                ));
            }
            Keyword::Bodyguard
            | Keyword::Challenger(_)
            | Keyword::Evasive
            | Keyword::Reckless
            | Keyword::Rush
            | Keyword::Resist(_)
            | Keyword::Shift { .. }
            | Keyword::Singer(_)
            | Keyword::Support
            | Keyword::SingTogether(_)
            | Keyword::Vanish
            | Keyword::Alert
            | Keyword::Adventurous
            | Keyword::Ward => {}
        }
    }
}

/// Whether the string is a `YYYY-MM-DD` calendar-shaped date. This is a
/// shape and range check, not a full calendar validation.
fn is_calendar_shaped_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = |slice: &[u8]| slice.iter().all(u8::is_ascii_digit);
    if !(digits(&bytes[..4]) && digits(&bytes[5..7]) && digits(&bytes[8..10])) {
        return false;
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    // Digits are verified above, so these parses cannot fail; the fallbacks
    // only satisfy the type checker and fall outside the valid ranges.
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use lorcana_core::expression::Keyword;
    use lorcana_core::schema::{
        CardDefinition, CardDefinitionId, CardName, Classification, Ink, InkSet, PrintingEntry,
        PrintingsFile, Rarity, SchemaVersion, SetCode, SetNumber,
    };

    /// A valid character definition whose ID matches its full-name slug.
    fn character_definition() -> CardDefinition {
        CardDefinition {
            id: CardDefinitionId::from_full_name("Parse Proof \u{2013} Healer").expect("valid id"),
            name: CardName { name: "Parse Proof".to_owned(), also_named: vec![] },
            inks: InkSet::from_vec(vec![Ink::Amethyst]).expect("inks"),
            cost: 3,
            inkable: true,
            kind: CardKind::Character {
                version: "Healer".to_owned(),
                strength: 2,
                willpower: 3,
                lore: 1,
            },
            classifications: vec![Classification::from_unchecked("Dreamborn".to_owned())],
            text: String::new(),
            keywords: vec![],
            abilities: vec![],
            effects: vec![],
            play_options: vec![],
            deck_copy_limit: None,
        }
    }

    fn card_file(definition: CardDefinition) -> CardFile {
        CardFile { schema_version: SchemaVersion::CURRENT, definition }
    }

    fn printings_file() -> PrintingsFile {
        PrintingsFile {
            schema_version: SchemaVersion::CURRENT,
            printings: vec![PrintingEntry {
                definition: CardDefinitionId::from_full_name("Parse Proof \u{2013} Healer")
                    .expect("valid id"),
                collector_number: "001".to_owned(),
                rarity: Rarity::Rare,
                language: "en".to_owned(),
            }],
        }
    }

    fn codes(diagnostics: &[Diagnostic]) -> Vec<DiagnosticCode> {
        diagnostics.iter().map(|d| d.code).collect()
    }

    #[test]
    fn valid_card_file_produces_no_diagnostics() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let diagnostics = validate_card_file(path, &card_file(character_definition()));
        assert_eq!(diagnostics, Vec::new());
    }

    #[test]
    fn valid_printings_file_produces_no_diagnostics() {
        let path = Path::new("sets/parse-proof-set-printings.ron");
        assert_eq!(validate_printings_file(path, &printings_file()), Vec::new());
    }

    #[test]
    fn printings_file_stem_must_pair_with_a_manifest() {
        let path = Path::new("sets/printings.ron");
        let diagnostics = validate_printings_file(path, &printings_file());
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::FilenameMismatch]);
    }

    #[test]
    fn printings_entries_reject_empty_collector_numbers_and_languages() {
        let path = Path::new("sets/parse-proof-set-printings.ron");
        let mut file = printings_file();
        file.printings[0].collector_number = "  ".to_owned();
        file.printings[0].language = String::new();
        let diagnostics = validate_printings_file(path, &file);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::EmptyName, DiagnosticCode::EmptyName]);
    }

    #[test]
    fn filename_must_equal_the_definition_id() {
        let path = Path::new("cards/wrong-name.ron");
        let diagnostics = validate_card_file(path, &card_file(character_definition()));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::FilenameMismatch]);
    }

    #[test]
    fn definition_id_must_equal_the_full_name_slug() {
        let path = Path::new("cards/mismatched-id.ron");
        let mut definition = character_definition();
        definition.id = CardDefinitionId::from_str("mismatched-id").expect("valid id");
        let diagnostics = validate_card_file(path, &card_file(definition));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::DefinitionIdMismatch]);
    }

    #[test]
    fn location_kind_validates_and_checks_its_version_and_stats() {
        let path = Path::new("cards/parse-proof-concert-hall.ron");
        let mut definition = character_definition();
        // Locations carry a version that participates in the full name just
        // like characters do, per the real official data.
        definition.name.name = "Parse Proof".to_owned();
        definition.kind = CardKind::Location {
            version: "Concert Hall".to_owned(),
            move_cost: 2,
            willpower: 4,
            lore: 1,
        };
        definition.id =
            CardDefinitionId::from_full_name("Parse Proof \u{2013} Concert Hall").expect("id");
        assert_eq!(validate_card_file(path, &card_file(definition.clone())), Vec::new());
        assert_eq!(definition.kind.version(), Some("Concert Hall"));

        definition.kind = CardKind::Location {
            version: "Concert Hall".to_owned(),
            move_cost: -1,
            willpower: 4,
            lore: 1,
        };
        assert_eq!(
            codes(&validate_card_file(path, &card_file(definition))),
            vec![DiagnosticCode::NumericBound]
        );
    }

    #[test]
    fn costs_and_statistics_respect_bounds() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let mut definition = character_definition();
        definition.cost = MAX_COST + 1;
        let diagnostics = validate_card_file(path, &card_file(definition.clone()));
        assert!(codes(&diagnostics).contains(&DiagnosticCode::NumericBound));

        let CardKind::Character { strength, .. } = &mut definition.kind else {
            panic!("expected character");
        };
        *strength = MAX_STAT + 1;
        let diagnostics = validate_card_file(path, &card_file(definition));
        assert!(codes(&diagnostics).contains(&DiagnosticCode::NumericBound));
    }

    #[test]
    fn deck_copy_limits_validate_when_present() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let mut definition = character_definition();
        definition.deck_copy_limit = Some(99);
        assert_eq!(validate_card_file(path, &card_file(definition.clone())), Vec::new());

        definition.deck_copy_limit = Some(0);
        let diagnostics = validate_card_file(path, &card_file(definition));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::NumericBound]);
    }

    #[test]
    fn keyword_parameters_must_be_positive() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let mut definition = character_definition();
        definition.keywords = vec![Keyword::Challenger(0), Keyword::Singer(0)];
        let diagnostics = validate_card_file(path, &card_file(definition));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::InvalidKeywordParameter, DiagnosticCode::InvalidKeywordParameter,]
        );
    }

    #[test]
    fn sing_together_parameter_must_be_positive() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let mut definition = character_definition();
        definition.keywords = vec![Keyword::SingTogether(0)];
        let diagnostics = validate_card_file(path, &card_file(definition.clone()));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidKeywordParameter]);

        definition.keywords =
            vec![Keyword::SingTogether(6), Keyword::Vanish, Keyword::Alert, Keyword::Adventurous];
        assert_eq!(codes(&validate_card_file(path, &card_file(definition))), vec![]);
    }

    #[test]
    fn resist_parameters_must_be_positive() {
        let path = Path::new("cards/parse-proof-healer.ron");
        let mut definition = character_definition();
        definition.keywords = vec![Keyword::Resist(0)];
        let diagnostics = validate_card_file(path, &card_file(definition.clone()));
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::InvalidKeywordParameter]);

        definition.keywords = vec![Keyword::Resist(-1)];
        let diagnostics = validate_card_file(path, &card_file(definition));
        assert_eq!(
            codes(&diagnostics),
            vec![DiagnosticCode::InvalidKeywordParameter],
            "a negative Resist would increase damage instead of reducing it"
        );
    }

    #[test]
    fn corpus_rejects_duplicate_gameplay_ids_and_identifies_both_sources() {
        let first = PathBuf::from("cards-a/parse-proof-healer.ron");
        let second = PathBuf::from("cards-b/parse-proof-healer.ron");
        let files = vec![
            (first.clone(), card_file(character_definition())),
            (second.clone(), card_file(character_definition())),
        ];
        let diagnostics = validate_corpus(&files);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::DuplicateDefinitionId]);
        let message = diagnostics[0].message.clone();
        assert!(message.contains("cards-a"));
    }

    #[test]
    fn set_manifests_validate_name_release_date_and_bounds() {
        let path = Path::new("sets/invalid-set.ron");
        let manifest = SetDef {
            schema_version: SchemaVersion::CURRENT,
            number: SetNumber::new(1).expect("set"),
            code: Some(SetCode::new("tfc").expect("valid code")),
            name: "  ".to_owned(),
            release_date: "August 18, 2023".to_owned(),
            expected_gameplay_cards: Some(0),
        };
        let diagnostics = validate_set_manifest(path, &manifest);
        assert_eq!(
            codes(&diagnostics),
            vec![
                DiagnosticCode::EmptySetName,
                DiagnosticCode::InvalidReleaseDate,
                DiagnosticCode::NumericBound,
            ]
        );
    }

    #[test]
    fn other_schema_versions_fail_with_a_stable_code() {
        let path = Path::new("cards/future-version.ron");
        let mut card = card_file(character_definition());
        card.schema_version = SchemaVersion::new(3);
        let diagnostics = validate_card_file(path, &card);
        assert!(codes(&diagnostics).contains(&DiagnosticCode::UnsupportedSchemaVersion));

        // Version 1 is rejected once the version-2 loader lands; only
        // `lorcana-cli migrate` reads it.
        card.schema_version = SchemaVersion::new(1);
        let diagnostics = validate_card_file(path, &card);
        assert!(codes(&diagnostics).contains(&DiagnosticCode::UnsupportedSchemaVersion));

        let manifest_path = Path::new("sets/future-version.ron");
        let mut manifest = SetDef {
            schema_version: SchemaVersion::CURRENT,
            number: SetNumber::new(1).expect("set"),
            code: None,
            name: "Set".to_owned(),
            release_date: "2023-08-18".to_owned(),
            expected_gameplay_cards: None,
        };
        manifest.schema_version = SchemaVersion::new(99);
        let diagnostics = validate_set_manifest(manifest_path, &manifest);
        assert_eq!(codes(&diagnostics), vec![DiagnosticCode::UnsupportedSchemaVersion]);
    }

    #[test]
    fn calendar_shaped_dates_are_checked_by_shape_and_range() {
        assert!(is_calendar_shaped_date("2023-08-18"));
        assert!(!is_calendar_shaped_date("2023-13-18"));
        assert!(!is_calendar_shaped_date("2023-08-32"));
        assert!(!is_calendar_shaped_date("August 18, 2023"));
        assert!(!is_calendar_shaped_date("2023-8-8"));
    }
}
