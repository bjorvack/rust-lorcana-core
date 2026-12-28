//! Name and version resolution against the real official corpus.
//!
//! The fixture carries every unique First Chapter definition and the
//! Ursula's Return locations as recorded by the Lorcast API, including the
//! real edge cases: apostrophes, periods, exclamation marks, and the
//! non-ASCII Te Ka with a version. The test resolves each entry through the
//! actual schema types and proves per-kind version rules, slug validity,
//! and uniqueness.

use std::collections::BTreeSet;
use std::path::Path;
use std::str::FromStr;

use serde::Deserialize;

use lorcana_core::expression::{Keyword, PlayOption};
use lorcana_core::schema::{
    CardDefinition, CardDefinitionId, CardKind, CardName, Classification, Ink, InkSet,
};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct NameEntry {
    name: String,
    version: Option<String>,
    kind: CatalogKind,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
enum CatalogKind {
    Character,
    Action,
    Song,
    Item,
    Location,
}

impl CatalogKind {
    /// Whether the kind carries a version that participates in the full name.
    fn has_version(self) -> bool {
        matches!(self, Self::Character | Self::Location)
    }

    fn card_kind(self, version: Option<String>) -> CardKind {
        match self {
            Self::Character => CardKind::Character {
                version: version.unwrap_or_default(),
                strength: 0,
                willpower: 0,
                lore: 0,
            },
            Self::Location => CardKind::Location {
                version: version.unwrap_or_default(),
                move_cost: 0,
                willpower: 0,
                lore: 0,
            },
            Self::Action => CardKind::Action { song: false },
            Self::Song => CardKind::Action { song: true },
            Self::Item => CardKind::Item,
        }
    }
}

fn load_corpus() -> Result<Vec<NameEntry>, Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("real-name-corpus.ron");
    Ok(ron::from_str(&std::fs::read_to_string(path)?)?)
}

fn full_name_of(entry: &NameEntry) -> String {
    match entry.version.as_deref() {
        Some(version) if entry.kind.has_version() => {
            format!("{} \u{2013} {}", entry.name, version)
        }
        _ => entry.name.clone(),
    }
}

fn definition_of(entry: &NameEntry) -> Result<CardDefinition, Box<dyn std::error::Error>> {
    Ok(CardDefinition {
        id: CardDefinitionId::from_full_name(&full_name_of(entry))?,
        name: CardName { name: entry.name.clone(), also_named: vec![] },
        inks: InkSet::from_vec(vec![Ink::Amber])?,
        cost: 1,
        inkable: true,
        kind: entry.kind.card_kind(entry.version.clone()),
        classifications: vec![Classification::from_unchecked("Storyborn".to_owned())],
        text: String::new(),
        keywords: Vec::<Keyword>::new(),
        abilities: vec![],
        effects: vec![],
        play_options: Vec::<PlayOption>::new(),
        deck_copy_limit: None,
    })
}

#[test]
fn corpus_covers_every_first_chapter_kind_with_documented_counts(
) -> Result<(), Box<dyn std::error::Error>> {
    let entries = load_corpus()?;
    let count = |kind: CatalogKind| entries.iter().filter(|e| e.kind == kind).count();
    assert_eq!(count(CatalogKind::Character), 149);
    assert_eq!(count(CatalogKind::Action), 23);
    assert_eq!(count(CatalogKind::Song), 12);
    assert_eq!(count(CatalogKind::Item), 20);
    assert_eq!(count(CatalogKind::Location), 12);
    assert_eq!(entries.len(), 216);
    Ok(())
}

#[test]
fn versions_follow_the_kind_rules_across_the_real_corpus() -> Result<(), Box<dyn std::error::Error>>
{
    for entry in load_corpus()? {
        let carries_version = entry.version.is_some();
        assert_eq!(
            carries_version,
            entry.kind.has_version(),
            "for {:?} / {:?}",
            entry.name,
            entry.version
        );
    }
    Ok(())
}

#[test]
fn every_real_name_resolves_through_the_schema_types() -> Result<(), Box<dyn std::error::Error>> {
    for entry in load_corpus()? {
        let definition = definition_of(&entry)?;
        assert_eq!(definition.full_name(), full_name_of(&entry), "for {entry:?}");
        assert_eq!(
            definition.expected_id(),
            Ok(definition.id.clone()),
            "for {:?}",
            definition.full_name()
        );
    }
    Ok(())
}

#[test]
fn real_full_names_resolve_to_unique_definition_ids() -> Result<(), Box<dyn std::error::Error>> {
    let ids: BTreeSet<String> = load_corpus()?
        .iter()
        .map(|entry| definition_of(entry).map(|d| d.id.as_str().to_owned()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .collect();
    assert_eq!(ids.len(), 216);
    Ok(())
}

#[test]
fn documented_slug_edge_cases_come_from_real_cards() {
    let cases = [
        ("Mr. Smee", Some("Loyal First Mate"), "mr-smee-loyal-first-mate"),
        ("Control Your Temper!", None, "control-your-temper"),
        ("Dr. Facilier", Some("Agent Provocateur"), "dr-facilier-agent-provocateur"),
        ("Dr. Facilier's Cards", None, "dr-faciliers-cards"),
        ("Te K\u{101}", Some("The Burning One"), "te-ka-the-burning-one"),
        ("Hundred Acre Island", Some("Pooh's Home"), "hundred-acre-island-poohs-home"),
        ("A Whole New World", None, "a-whole-new-world"),
    ];
    for (name, version, expected_slug) in cases {
        let full = match version {
            Some(v) => format!("{name} \u{2013} {v}"),
            None => name.to_owned(),
        };
        assert_eq!(
            CardDefinitionId::from_full_name(&full),
            Ok(CardDefinitionId::from_str(expected_slug).unwrap()),
            "for {full:?}"
        );
    }
}

#[test]
fn slugs_are_separator_agnostic_between_dash_styles() {
    let hyphen = CardDefinitionId::from_full_name("Ariel - On Human Legs");
    let en_dash = CardDefinitionId::from_full_name("Ariel \u{2013} On Human Legs");
    assert_eq!(hyphen, en_dash);
}

#[test]
fn slugs_transliterate_latin_letters_instead_of_dropping_them() {
    let cases = [
        ("\u{00C6}mber Hunt", "aember-hunt"),
        ("Stra\u{00DF}e", "strasse"),
        ("S\u{00F8}ren's Sky", "sorens-sky"),
    ];
    for (full_name, expected) in cases {
        assert_eq!(
            lorcana_core::schema::slug_from_full_name(full_name),
            Ok(expected.to_owned()),
            "for {full_name:?}"
        );
    }
    // A letter outside ASCII and the mapping table must fail loudly instead
    // of being dropped from the identity.
    assert_eq!(
        lorcana_core::schema::slug_from_full_name("Te \u{0416}"),
        Err(lorcana_core::schema::InvalidDefinitionId { unmapped: Some('\u{0416}') })
    );
}
