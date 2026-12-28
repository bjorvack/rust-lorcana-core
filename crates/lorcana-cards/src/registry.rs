//! The validated card registry: deterministic ordering, stable lookup, and
//! derived per-set views.
//!
//! The registry is built from already-loaded card files, set manifests, and
//! per-set printings files. Building runs structural and semantic
//! validation over the whole corpus, joins printings to their definitions
//! and set manifests, rejects duplicate gameplay IDs and duplicate
//! printings, and requires every definition to be printed and every
//! printing to reference a defined card and a manifested set. Iteration
//! order is defined by the data — definitions ordered by ID, printings by
//! set and collector number — so repeated loading produces identical
//! registries regardless of file order.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lorcana_core::expression::cost::{CostExpr, PlayOption, PlayOptionKind};
use lorcana_core::expression::keyword::Keyword;
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardFile, CardKind, Printing, PrintingsFile, SchemaVersion,
    SetDef,
};

use crate::diagnostics::{Diagnostic, DiagnosticCode};
use crate::semantic;
use crate::validation;

/// How a registry build treats unencoded placeholders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Strictness {
    /// Any diagnostic fails the build; the default for completed sets.
    Strict,
    /// Unencoded placeholders are reported but tolerated, so an in-progress
    /// set can load for testing.
    Lenient,
    /// The schema migration's before-snapshot: version-1 files and
    /// manifests load (only their version is checked against the current
    /// authoring shape), and placeholders are tolerated as in `Lenient`.
    MigrationInput,
}

/// The validated, deterministically ordered card catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardRegistry {
    definitions: BTreeMap<CardDefinitionId, CardDefinition>,
    printings: BTreeMap<CardDefinitionId, Vec<Printing>>,
    sets: BTreeMap<u16, SetDef>,
}

impl CardRegistry {
    /// Builds a registry from loaded card files, set manifests, and per-set
    /// printings files.
    ///
    /// # Errors
    ///
    /// Returns every collected diagnostic when any file fails structural or
    /// semantic validation, two definitions share a gameplay ID, two
    /// printings share a set and collector number, a printing references a
    /// definition with no card file, a definition has no printing, two
    /// manifests declare the same set number, or a printings file pairs
    /// with no manifest.
    pub fn build(
        files: &[(PathBuf, CardFile)],
        manifests: &[(PathBuf, SetDef)],
        printings_files: &[(PathBuf, PrintingsFile)],
    ) -> Result<Self, Vec<Diagnostic>> {
        Self::build_with(files, manifests, printings_files, Strictness::Strict)
    }

    /// Builds a registry with the given strictness. Strict mode fails on
    /// every diagnostic; lenient mode tolerates only unencoded
    /// placeholders, so a set that is still being encoded can be loaded
    /// and tested while every other failure stays fatal.
    ///
    /// A printings file pairs with the set manifest whose stem it carries
    /// (`set-1-printings.ron` with `set-1.ron`); that manifest supplies the
    /// set number its entries no longer author.
    ///
    /// # Errors
    ///
    /// Returns every diagnostic when strict, or every diagnostic that is
    /// not an unencoded placeholder when lenient.
    pub fn build_with(
        files: &[(PathBuf, CardFile)],
        manifests: &[(PathBuf, SetDef)],
        printings_files: &[(PathBuf, PrintingsFile)],
        strictness: Strictness,
    ) -> Result<Self, Vec<Diagnostic>> {
        // The authoring shape is checked on the files as written, before
        // the Sing expansion below. An older file is only checked for its
        // version: its shape is the migration's input.
        let mut diagnostics = Vec::new();
        for (path, file) in files {
            if file.schema_version.is_current() {
                diagnostics.extend(semantic::validate_authoring_shape(path, &file.definition));
            }
        }
        // Load-time expansion: every song carries its Sing play option
        // derived from the song kind, replacing any explicit option, so the
        // singing rules have exactly one source. Non-song play options stay
        // explicit; a Sing option on a non-song is left for validation to
        // reject.
        let files: Vec<(PathBuf, CardFile)> = files
            .iter()
            .map(|(path, file)| (path.clone(), derive_play_options(file.clone())))
            .collect();
        diagnostics.extend(validation::validate_corpus(&files));
        for (path, manifest) in manifests {
            diagnostics.extend(validation::validate_set_manifest(path, manifest));
        }
        for (path, file) in &files {
            diagnostics.extend(semantic::validate_kind_semantics(path, &file.definition));
            diagnostics.extend(semantic::validate_references(path, &file.definition));
        }

        let mut sets: BTreeMap<u16, SetDef> = BTreeMap::new();
        for (path, manifest) in manifests {
            let number = manifest.number.get();
            if sets.insert(number, manifest.clone()).is_some() {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::DuplicateSetNumber,
                    path,
                    format!("set {number} is declared by more than one manifest"),
                ));
            }
        }

        // Printings join: each file pairs with one set manifest by name
        // (`set-1-printings.ron` with `set-1.ron`), and the manifest
        // supplies the set number its entries no longer carry.
        let printings_by_definition =
            join_printings(&files, manifests, printings_files, &mut diagnostics);
        for (path, file) in &files {
            if !printings_by_definition.contains_key(&file.definition.id) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::MissingPrinting,
                    path,
                    format!(
                        "definition {:?} has no printing in any set printings file",
                        file.definition.id.as_str()
                    ),
                ));
            }
        }

        if strictness == Strictness::MigrationInput {
            let version_one: Vec<&Path> = files
                .iter()
                .filter(|(_, file)| file.schema_version == SchemaVersion::new(1))
                .map(|(path, _)| path.as_path())
                .chain(
                    manifests
                        .iter()
                        .filter(|(_, manifest)| manifest.schema_version == SchemaVersion::new(1))
                        .map(|(path, _)| path.as_path()),
                )
                .collect();
            diagnostics.retain(|diagnostic| {
                diagnostic.code != DiagnosticCode::UnsupportedSchemaVersion
                    || !version_one.contains(&diagnostic.file.as_path())
            });
        }
        if !diagnostics.is_empty() {
            // Lenient modes tolerate only placeholder diagnostics; every
            // other failure stays fatal.
            let all_tolerated = strictness != Strictness::Strict
                && diagnostics.iter().all(|d| d.code == DiagnosticCode::UnencodedAbility);
            if !all_tolerated {
                return Err(diagnostics);
            }
        }

        let mut definitions = BTreeMap::new();
        for (_, file) in &files {
            definitions.insert(file.definition.id.clone(), file.definition.clone());
        }

        Ok(Self { definitions, printings: printings_by_definition, sets })
    }

    /// Builds a definitions-only registry without printings: the shape
    /// wasm clients carry. Only gameplay lookups are supported; printing
    /// queries return nothing.
    ///
    /// # Errors
    ///
    /// Returns diagnostics when two definitions claim one gameplay ID.
    pub fn build_from_definitions(
        definitions: impl IntoIterator<Item = CardDefinition>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut map = BTreeMap::new();
        let mut duplicate: Option<String> = None;
        for definition in definitions {
            let id = definition.id.clone();
            if map.insert(id.clone(), definition).is_some() {
                duplicate = Some(id.as_str().to_owned());
                break;
            }
        }
        if let Some(id) = duplicate {
            return Err(vec![Diagnostic::at_file(
                DiagnosticCode::DuplicateDefinitionId,
                Path::new("<definitions>"),
                format!("gameplay ID {id:?} appears twice"),
            )]);
        }
        Ok(Self { definitions: map, printings: BTreeMap::new(), sets: BTreeMap::new() })
    }

    /// All definitions, ordered by gameplay ID.
    pub fn definitions(&self) -> impl Iterator<Item = &CardDefinition> {
        self.definitions.values()
    }

    /// The definition with the given gameplay ID, if present.
    #[must_use]
    pub fn definition(&self, id: &CardDefinitionId) -> Option<&CardDefinition> {
        self.definitions.get(id)
    }

    /// All declared sets, ordered by number.
    pub fn sets(&self) -> impl Iterator<Item = &SetDef> {
        self.sets.values()
    }

    /// The set manifest with the given number, if present.
    #[must_use]
    pub fn set(&self, number: u16) -> Option<&SetDef> {
        self.sets.get(&number)
    }

    /// Every printing of a definition, ordered by set and collector number.
    #[must_use]
    pub fn printings_of(&self, id: &CardDefinitionId) -> &[Printing] {
        self.printings.get(id).map_or(&[], Vec::as_slice)
    }

    /// The definitions and printings belonging to a set, derived from
    /// printing data and ordered deterministically by gameplay ID, then
    /// collector number.
    pub fn printings_in_set(&self, set: u16) -> impl Iterator<Item = (&CardDefinition, &Printing)> {
        self.definitions.values().flat_map(move |definition| {
            self.printings
                .get(&definition.id)
                .into_iter()
                .flatten()
                .filter(move |printing| printing.set.get() == set)
                .map(move |printing| (definition, printing))
        })
    }

    /// The number of gameplay definitions in the registry.
    #[must_use]
    pub fn definition_count(&self) -> usize {
        self.definitions.len()
    }
}

/// Replaces any explicit Sing play option on a song with the derived
/// option, so the singing rules come from the song kind alone, and gives
/// every Shift character the Shift play option derived from its keyword,
/// so the shifting rules come from the keyword alone. A character without
/// the keyword keeps its authored option: dropping it would silently
/// discard the mechanic, so the authoring shape check reports it instead.
fn derive_play_options(mut file: CardFile) -> CardFile {
    let is_song = matches!(file.definition.kind, CardKind::Action { song: true });
    let has_shift_keyword =
        file.definition.keywords.iter().any(|keyword| matches!(keyword, Keyword::Shift { .. }));
    if is_song {
        file.definition.play_options.retain(|option| option.kind != PlayOptionKind::Sing);
        file.definition
            .play_options
            .push(PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None });
    } else if has_shift_keyword {
        file.definition
            .play_options
            .retain(|option| !matches!(option.kind, PlayOptionKind::Shift { .. }));
        for keyword in &file.definition.keywords {
            if let Keyword::Shift { cost, target_requirement } = keyword {
                file.definition.play_options.push(PlayOption {
                    kind: PlayOptionKind::Shift { target_requirement: target_requirement.clone() },
                    cost: (**cost).clone(),
                });
            }
        }
    }
    file
}

/// Joins the printings files with their set manifests and definitions:
/// pairs each file with the manifest whose stem it carries, checks
/// dangling definition references and duplicate collector numbers, and
/// returns every printing keyed by definition in canonical (set, collector
/// number) order. Diagnostics are appended to `diagnostics`.
fn join_printings(
    files: &[(PathBuf, CardFile)],
    manifests: &[(PathBuf, SetDef)],
    printings_files: &[(PathBuf, PrintingsFile)],
    diagnostics: &mut Vec<Diagnostic>,
) -> BTreeMap<CardDefinitionId, Vec<Printing>> {
    let mut manifests_by_stem: BTreeMap<&str, &SetDef> = BTreeMap::new();
    for (path, manifest) in manifests {
        if let Some(stem) = path.file_stem().and_then(std::ffi::OsStr::to_str) {
            manifests_by_stem.insert(stem, manifest);
        }
    }
    let definition_ids: BTreeSet<&str> =
        files.iter().map(|(_, file)| file.definition.id.as_str()).collect();
    let mut printings_uniqueness: BTreeMap<(u16, &str), &Path> = BTreeMap::new();
    let mut printings_by_definition: BTreeMap<CardDefinitionId, Vec<Printing>> = BTreeMap::new();
    for (path, file) in printings_files {
        diagnostics.extend(validation::validate_printings_file(path, file));
        let Some(manifest_stem) = validation::printings_file_manifest_stem(path) else {
            // The bad name is already reported; nothing to pair.
            continue;
        };
        let Some(manifest) = manifests_by_stem.get(manifest_stem.as_str()) else {
            diagnostics.push(Diagnostic::at_file(
                DiagnosticCode::UnknownSetReference,
                path,
                format!(
                    "printings file pairs with no set manifest; no manifest declares the set \
                     {manifest_stem:?}"
                ),
            ));
            continue;
        };
        let set = manifest.number;
        for entry in &file.printings {
            if !definition_ids.contains(entry.definition.as_str()) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::DanglingDefinitionReference,
                    path,
                    format!(
                        "printing {:?} references definition {:?}, which has no card file",
                        entry.collector_number,
                        entry.definition.as_str()
                    ),
                ));
            }
            let key = (set.get(), entry.collector_number.as_str());
            if let Some(first_path) = printings_uniqueness.get(&key) {
                diagnostics.push(Diagnostic::at_file(
                    DiagnosticCode::DuplicatePrinting,
                    path,
                    format!(
                        "set {} collector number {:?} is already printed in {}",
                        set.get(),
                        entry.collector_number,
                        first_path.display()
                    ),
                ));
            } else {
                printings_uniqueness.insert(key, path);
            }
            printings_by_definition.entry(entry.definition.clone()).or_default().push(Printing {
                set,
                collector_number: entry.collector_number.clone(),
                rarity: entry.rarity,
                language: entry.language.clone(),
            });
        }
    }
    for printings in printings_by_definition.values_mut() {
        printings.sort_by(|a, b| {
            (a.set.get(), &a.collector_number).cmp(&(b.set.get(), &b.collector_number))
        });
    }
    printings_by_definition
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use lorcana_core::expression::cost::{
        CostExpr, PlayOption, PlayOptionKind, ShiftTargetRequirement,
    };
    use lorcana_core::expression::keyword::Keyword;
    use lorcana_core::expression::values::{BindingId, PlayerRef, ValueExpr};
    use lorcana_core::expression::EffectExpr;
    use lorcana_core::schema::{
        CardKind, CardName, Ink, InkSet, PrintingEntry, PrintingsFile, Rarity, SchemaVersion,
        SetNumber,
    };

    fn minimal_card(id: &str, name: &str) -> CardFile {
        CardFile {
            schema_version: SchemaVersion::CURRENT,
            definition: CardDefinition {
                id: CardDefinitionId::from_str(id).expect("valid id"),
                name: CardName { name: name.to_owned(), also_named: vec![] },
                inks: InkSet::from_vec(vec![Ink::Steel]).expect("inks"),
                cost: 1,
                inkable: true,
                kind: CardKind::Item,
                classifications: vec![],
                text: String::new(),
                keywords: vec![],
                abilities: vec![],
                effects: vec![],
                play_options: vec![],
                deck_copy_limit: None,
            },
        }
    }

    fn printing_entry(id: &str, collector: &str) -> PrintingEntry {
        PrintingEntry {
            definition: CardDefinitionId::from_str(id).expect("valid id"),
            collector_number: collector.to_owned(),
            rarity: Rarity::Common,
            language: "en".to_owned(),
        }
    }

    fn printings_file(pairs: &[(&str, &str)]) -> PrintingsFile {
        PrintingsFile {
            schema_version: SchemaVersion::CURRENT,
            printings: pairs.iter().map(|(id, collector)| printing_entry(id, collector)).collect(),
        }
    }

    fn manifest(number: u16) -> SetDef {
        SetDef {
            schema_version: SchemaVersion::CURRENT,
            number: SetNumber::new(number).expect("set"),
            code: None,
            name: format!("Set {number}"),
            release_date: "2023-08-18".to_owned(),
            expected_gameplay_cards: None,
        }
    }

    fn file_pair(id: &str, name: &str) -> (PathBuf, CardFile) {
        (PathBuf::from(format!("cards/{id}.ron")), minimal_card(id, name))
    }

    /// Builds with one manifest and its printings file, paired by stem.
    fn build_simple(
        files: &[(PathBuf, CardFile)],
        printings: &PrintingsFile,
    ) -> Result<CardRegistry, Vec<Diagnostic>> {
        CardRegistry::build(
            files,
            &[(PathBuf::from("sets/set-1.ron"), manifest(1))],
            &[(PathBuf::from("sets/set-1-printings.ron"), printings.clone())],
        )
    }

    fn song_card(id: &str, name: &str, explicit_sing: bool) -> CardFile {
        let mut file = minimal_card(id, name);
        file.definition.kind = CardKind::Action { song: true };
        if explicit_sing {
            file.definition.play_options =
                vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }];
        }
        file
    }

    #[test]
    fn a_song_without_options_gains_the_derived_sing_option() {
        let files = vec![(
            PathBuf::from("cards/test-song.ron"),
            song_card("test-song", "Test Song", false),
        )];
        let printings = printings_file(&[("test-song", "001")]);
        let registry = build_simple(&files, &printings).expect("valid corpus");
        let definition =
            registry.definition(&"test-song".parse().expect("id")).expect("definition");
        assert_eq!(
            definition.play_options,
            vec![PlayOption { kind: PlayOptionKind::Sing, cost: CostExpr::None }],
            "the Sing option is derived from the song kind"
        );
    }

    fn shift_card(id: &str, name: &str, explicit_option: bool) -> CardFile {
        let mut file = minimal_card(id, name);
        file.definition.kind =
            CardKind::Character { version: "Shift".to_owned(), strength: 1, willpower: 1, lore: 1 };
        file.definition.keywords = vec![Keyword::Shift {
            cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(4))),
            target_requirement: ShiftTargetRequirement::SameName,
        }];
        if explicit_option {
            file.definition.play_options = vec![PlayOption {
                kind: PlayOptionKind::Shift {
                    target_requirement: ShiftTargetRequirement::SameName,
                },
                cost: CostExpr::None,
            }];
        }
        file
    }

    #[test]
    fn a_shift_character_gains_the_derived_shift_option() {
        let files =
            vec![(PathBuf::from("cards/test-shift.ron"), shift_card("test-shift", "Test", false))];
        let printings = printings_file(&[("test-shift", "001")]);
        let registry = build_simple(&files, &printings).expect("valid corpus");
        let definition =
            registry.definition(&"test-shift".parse().expect("id")).expect("definition");
        assert_eq!(
            definition.play_options,
            vec![PlayOption {
                kind: PlayOptionKind::Shift {
                    target_requirement: ShiftTargetRequirement::SameName
                },
                cost: CostExpr::Ink(ValueExpr::Fixed(4)),
            }],
            "the Shift option is derived from the Shift keyword with its cost"
        );
    }

    #[test]
    fn an_explicit_shift_option_on_a_shift_character_is_rejected_as_redundant() {
        let files =
            vec![(PathBuf::from("cards/test-shift.ron"), shift_card("test-shift", "Test", true))];
        let printings = printings_file(&[("test-shift", "001")]);
        let error = build_simple(&files, &printings).expect_err("redundant option");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::RedundantPlayOption));
    }

    #[test]
    fn an_explicit_shift_option_without_the_keyword_is_kept_and_reported() {
        // Dropping the authored option would silently discard the
        // mechanic; derivation keeps it and the authoring shape check
        // reports the mismatch.
        let mut file = shift_card("test-shift", "Test", true);
        file.definition.keywords = vec![];
        let files = vec![(PathBuf::from("cards/test-shift.ron"), file)];
        let printings = printings_file(&[("test-shift", "001")]);
        let error = build_simple(&files, &printings).expect_err("shift option without keyword");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::ShiftOptionWithoutKeyword));
    }

    #[test]
    fn an_explicit_sing_option_on_a_song_is_rejected_as_redundant() {
        let files =
            vec![(PathBuf::from("cards/test-song.ron"), song_card("test-song", "Test Song", true))];
        let printings = printings_file(&[("test-song", "001")]);
        let error = build_simple(&files, &printings).expect_err("redundant option");
        let codes: Vec<DiagnosticCode> = error.iter().map(|d| d.code).collect();
        assert_eq!(codes, vec![DiagnosticCode::RedundantPlayOption]);
    }

    #[test]
    fn registry_builds_with_deterministic_definition_order() {
        let files = vec![
            file_pair("zeta-card", "Zeta Card"),
            file_pair("alpha-card", "Alpha Card"),
            file_pair("mid-card", "Mid Card"),
        ];
        let printings =
            printings_file(&[("zeta-card", "003"), ("alpha-card", "001"), ("mid-card", "002")]);
        let registry = build_simple(&files, &printings).expect("valid corpus");
        let ids: Vec<&str> = registry.definitions().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, vec!["alpha-card", "mid-card", "zeta-card"]);
        assert_eq!(registry.definition_count(), 3);
    }

    #[test]
    fn lookup_by_gameplay_id_is_stable() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let printings = printings_file(&[("alpha-card", "001")]);
        let registry = build_simple(&files, &printings).expect("valid corpus");
        let id = CardDefinitionId::from_str("alpha-card").expect("valid id");
        assert_eq!(registry.definition(&id).map(|d| d.name.name.as_str()), Some("Alpha Card"));
        assert!(registry
            .definition(&CardDefinitionId::from_str("missing").expect("valid"))
            .is_none());
    }

    #[test]
    fn per_set_views_are_derived_and_deterministic() {
        let files =
            vec![file_pair("zeta-card", "Zeta Card"), file_pair("alpha-card", "Alpha Card")];
        let set_one = printings_file(&[("alpha-card", "001"), ("zeta-card", "003")]);
        let set_two = PrintingsFile {
            schema_version: SchemaVersion::CURRENT,
            printings: vec![PrintingEntry {
                definition: CardDefinitionId::from_str("alpha-card").expect("id"),
                collector_number: "050".to_owned(),
                rarity: Rarity::Rare,
                language: "de".to_owned(),
            }],
        };
        let registry = CardRegistry::build(
            &files,
            &[
                (PathBuf::from("sets/set-1.ron"), manifest(1)),
                (PathBuf::from("sets/set-2.ron"), manifest(2)),
            ],
            &[
                (PathBuf::from("sets/set-1-printings.ron"), set_one),
                (PathBuf::from("sets/set-2-printings.ron"), set_two),
            ],
        )
        .expect("valid corpus");

        let set_one_view: Vec<(&str, &str)> = registry
            .printings_in_set(1)
            .map(|(d, p)| (d.id.as_str(), p.collector_number.as_str()))
            .collect();
        assert_eq!(set_one_view, vec![("alpha-card", "001"), ("zeta-card", "003")]);

        let set_two_view: Vec<(&str, &str)> = registry
            .printings_in_set(2)
            .map(|(d, p)| (d.id.as_str(), p.collector_number.as_str()))
            .collect();
        assert_eq!(set_two_view, vec![("alpha-card", "050")]);

        // Reprints reuse the definition across sets; each printing joins the
        // set number of the manifest its file pairs with.
        let printings =
            registry.printings_of(&CardDefinitionId::from_str("alpha-card").expect("id"));
        assert_eq!(printings.len(), 2);
        assert_eq!(printings[0].set.get(), 1);
        assert_eq!(printings[0].language, "en");
        assert_eq!(printings[1].set.get(), 2);
        assert_eq!(printings[1].language, "de");
    }

    #[test]
    fn duplicate_gameplay_ids_identify_both_sources() {
        let files =
            vec![file_pair("alpha-card", "Alpha Card"), file_pair("alpha-card", "Alpha Card Two")];
        let printings = printings_file(&[("alpha-card", "001")]);
        let error = build_simple(&files, &printings).expect_err("duplicate ids must fail");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::DuplicateDefinitionId));
    }

    #[test]
    fn a_printings_file_without_a_manifest_is_rejected() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let printings = printings_file(&[("alpha-card", "001")]);
        let error = CardRegistry::build(
            &files,
            &[(PathBuf::from("sets/set-2.ron"), manifest(2))],
            &[(PathBuf::from("sets/set-1-printings.ron"), printings)],
        )
        .expect_err("printings file pairs with no manifest");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::UnknownSetReference));
    }

    #[test]
    fn a_dangling_printing_reference_names_the_printing() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let printings = printings_file(&[("alpha-card", "001"), ("ghost-card", "002")]);
        let error = build_simple(&files, &printings).expect_err("no card file for ghost-card");
        let dangling: Vec<_> = error
            .iter()
            .filter(|d| d.code == DiagnosticCode::DanglingDefinitionReference)
            .collect();
        assert_eq!(dangling.len(), 1);
        assert_eq!(dangling[0].code.as_str(), "dangling-definition-reference");
        assert!(dangling[0].message.contains("ghost-card"), "{}", dangling[0].message);
        assert!(dangling[0].message.contains("002"), "{}", dangling[0].message);
    }

    #[test]
    fn a_definition_without_a_printing_is_rejected() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let printings = printings_file(&[]);
        let error = build_simple(&files, &printings).expect_err("no printing anywhere");
        let missing: Vec<_> =
            error.iter().filter(|d| d.code == DiagnosticCode::MissingPrinting).collect();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].code.as_str(), "missing-printing");
        assert!(missing[0].message.contains("alpha-card"), "{}", missing[0].message);
    }

    #[test]
    fn duplicate_set_manifests_are_rejected() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let manifests = vec![
            (PathBuf::from("sets/set-1-a.ron"), manifest(1)),
            (PathBuf::from("sets/set-1-b.ron"), manifest(1)),
        ];
        let printings = printings_file(&[("alpha-card", "001")]);
        let error = CardRegistry::build(
            &files,
            &manifests,
            &[(PathBuf::from("sets/set-1-a-printings.ron"), printings)],
        )
        .expect_err("duplicate manifests");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::DuplicateSetNumber));
    }

    #[test]
    fn semantic_diagnostics_block_registry_construction() {
        let mut dangling = minimal_card("alpha-card", "Alpha Card");
        dangling.definition.effects = vec![EffectExpr::Draw {
            player: PlayerRef::You,
            count: Box::new(ValueExpr::BoundValue(BindingId::new("never_bound").expect("valid"))),
            bind: None,
        }];
        let files = vec![(PathBuf::from("cards/alpha-card.ron"), dangling)];
        let printings = printings_file(&[("alpha-card", "001")]);
        let error = build_simple(&files, &printings)
            .expect_err("unresolved binding must block construction");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::UnresolvedBinding));
    }

    #[test]
    fn duplicate_collector_numbers_within_a_set_are_rejected() {
        let files =
            vec![file_pair("alpha-card", "Alpha Card"), file_pair("beta-card", "Beta Card")];
        let printings = printings_file(&[("alpha-card", "001"), ("beta-card", "001")]);
        let error =
            build_simple(&files, &printings).expect_err("same set and collector number twice");
        assert!(error.iter().any(|d| d.code == DiagnosticCode::DuplicatePrinting));
    }

    #[test]
    fn duplicate_printings_within_one_file_are_reported_once() {
        let files = vec![file_pair("alpha-card", "Alpha Card")];
        let printings = printings_file(&[("alpha-card", "001"), ("alpha-card", "001")]);
        let error = build_simple(&files, &printings).expect_err("identical entries twice");
        let duplicates =
            error.iter().filter(|d| d.code == DiagnosticCode::DuplicatePrinting).count();
        assert_eq!(duplicates, 1);
    }
}
