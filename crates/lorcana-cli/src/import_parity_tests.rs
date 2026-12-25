//! Set 1 import parity: the pinned research snapshot must map, through an
//! independent mapping path, to exactly the committed catalog.
//!
//! The assertions re-derive the snapshot's typed view with local helpers
//! instead of reusing `import_set`'s mapping, so a regression on either
//! side (snapshot data, importer, or hand-authored catalog) breaks this
//! test rather than passing silently.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lorcana_cards::loader;
use lorcana_core::expression::{AbilityExpr, CostExpr, Keyword, ShiftTargetRequirement, ValueExpr};
use lorcana_core::schema::{
    slug_from_full_name, CardDefinition, CardDefinitionId, CardKind, CardName, Classification, Ink,
    InkSet, PrintingEntry, Rarity,
};

use crate::import_set::command;
use crate::snapshot::{load_snapshot, LorcanaAbility, LorcanaCard, LorcastPrinting, Snapshot};

/// The repository root: the CLI crate's manifest sits two levels below it.
fn repo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// One snapshot card mapped to typed data. Only the fields the import
/// owns are carried; abilities, effects, and play options are
/// hand-encoded and compared by ability name alone.
struct SnapshotCard {
    id: CardDefinitionId,
    /// Full printed name, for assertion messages.
    label: String,
    name: CardName,
    inks: InkSet,
    cost: u8,
    inkable: bool,
    kind: CardKind,
    classifications: Vec<Classification>,
    keywords: Vec<Keyword>,
    /// Action effect text with the generated sing reminder stripped;
    /// empty for every other kind.
    text: String,
    /// This card's printings, sorted by collector number.
    printings: Vec<PrintingEntry>,
    /// Display names of the source's non-keyword abilities.
    source_ability_names: Vec<String>,
}

#[test]
fn set_1_import_matches_the_committed_catalog() {
    let cards_dir = repo_dir().join("cards");
    let research_root = repo_dir().join("research").join("sets");

    // The real import, in dry-run mode (`--write` and `--check` absent):
    // it must succeed against the pinned snapshot and the committed
    // catalog without writing anything.
    let code = command(&cards_dir, &["--set".to_owned(), "1".to_owned()]).expect("import runs");
    assert_eq!(code, 0, "the dry-run import must succeed");

    let snapshot = load_snapshot(&research_root, 1).expect("snapshot loads");
    let snapshot_cards = map_snapshot(&snapshot);
    assert_eq!(snapshot_cards.len(), 204, "snapshot definition count");
    assert_eq!(snapshot.printings.len(), 216, "snapshot printing count");

    let committed = load_committed_definitions(&cards_dir);
    assert_eq!(committed.len(), 204, "committed definition count");
    let committed_printings = load_committed_printings(&cards_dir);
    assert_eq!(committed_printings.len(), 216, "committed printing count");

    let snapshot_ids: BTreeSet<&str> = snapshot_cards.iter().map(|card| card.id.as_str()).collect();
    let committed_ids: BTreeSet<&str> = committed.keys().map(String::as_str).collect();
    assert_eq!(snapshot_ids, committed_ids, "definition id sets must match");

    let definitions_compared = assert_definition_parity(&snapshot_cards, &committed);
    let printings_compared = assert_printings_parity(&snapshot_cards, &committed_printings);
    let abilities_checked = assert_ability_name_parity(&snapshot_cards, &committed);
    assert_text_parity(&snapshot_cards, &committed);

    // Sanity: the parity checks must not be vacuous.
    assert_eq!(definitions_compared, 204);
    assert_eq!(printings_compared, 216);
    assert!(abilities_checked > 0);
}

/// Typed-field parity for every definition: name (including `also_named`,
/// always empty on both sides), inks, cost, inkable, kind statistics,
/// classifications, and keywords with their values. Returns the
/// definition count.
fn assert_definition_parity(
    snapshot_cards: &[SnapshotCard],
    committed: &BTreeMap<String, CardDefinition>,
) -> usize {
    for card in snapshot_cards {
        let definition = committed_definition(committed, card);
        assert_eq!(card.name, definition.name, "{}: name", card.label);
        assert_eq!(card.inks, definition.inks, "{}: inks", card.label);
        assert_eq!(card.cost, definition.cost, "{}: cost", card.label);
        assert_eq!(card.inkable, definition.inkable, "{}: inkable", card.label);
        assert_eq!(card.kind, definition.kind, "{}: kind", card.label);
        assert_eq!(
            card.classifications, definition.classifications,
            "{}: classifications",
            card.label
        );
        assert_eq!(card.keywords, definition.keywords, "{}: keywords", card.label);
    }
    snapshot_cards.len()
}

/// Printings parity: the snapshot's printings equal the committed set 1
/// printings as the same multiset of (definition, collector number,
/// rarity, language). Returns the entry count.
fn assert_printings_parity(
    snapshot_cards: &[SnapshotCard],
    committed_printings: &[PrintingEntry],
) -> usize {
    let mut snapshot_keys: Vec<(String, String, Rarity, String)> =
        snapshot_cards.iter().flat_map(|card| card.printings.iter().map(printing_key)).collect();
    snapshot_keys.sort();
    let mut committed_keys: Vec<_> = committed_printings.iter().map(printing_key).collect();
    committed_keys.sort();
    assert_eq!(snapshot_keys, committed_keys, "printings must match as a multiset");
    committed_keys.len()
}

/// One-directional ability-name parity: every non-keyword source ability
/// name must have an encoded or placeholder counterpart in the committed
/// card. Returns the number of source names checked.
fn assert_ability_name_parity(
    snapshot_cards: &[SnapshotCard],
    committed: &BTreeMap<String, CardDefinition>,
) -> usize {
    let mut checked = 0usize;
    for card in snapshot_cards {
        if card.source_ability_names.is_empty() {
            continue;
        }
        let definition = committed_definition(committed, card);
        let committed_names: BTreeSet<String> = definition
            .abilities
            .iter()
            .filter_map(AbilityExpr::name)
            .filter(|name| !name.is_empty())
            .map(normalize_name)
            .collect();
        for name in &card.source_ability_names {
            assert!(
                committed_names.contains(&normalize_name(name)),
                "{}: source ability {name:?} has no encoded or placeholder counterpart",
                card.id
            );
            checked += 1;
        }
    }
    checked
}

/// Text parity: Befuddle's hand-corrected wording is the only
/// definition-level text difference between the snapshot view and the
/// committed catalog.
fn assert_text_parity(
    snapshot_cards: &[SnapshotCard],
    committed: &BTreeMap<String, CardDefinition>,
) {
    let mut text_drifts: Vec<(&str, String, String)> = Vec::new();
    for card in snapshot_cards {
        let definition = committed_definition(committed, card);
        if card.text != definition.text {
            text_drifts.push((card.id.as_str(), card.text.clone(), definition.text.clone()));
        }
    }
    assert_eq!(text_drifts.len(), 1, "only befuddle's text may drift; found {text_drifts:?}");
    assert_eq!(text_drifts[0].0, "befuddle");
    assert_eq!(
        text_drifts[0].1,
        "Return a character or item with cost 2 or less to their player's hand."
    );
    assert_eq!(
        text_drifts[0].2,
        "Return chosen character or item with cost 2 or less to their player's hand."
    );
}

/// The committed definitions of set 1: card files whose definition has a
/// printing in set 1, so later sets' imported placeholder files stay out
/// of the parity comparison.
fn load_committed_definitions(cards_dir: &Path) -> BTreeMap<String, CardDefinition> {
    let set_one_ids: BTreeSet<String> =
        loader::load_printings_file(&cards_dir.join("sets").join("set-1-printings.ron"))
            .expect("set 1 printings parse")
            .printings
            .into_iter()
            .map(|entry| entry.definition.to_string())
            .collect();
    let entries = std::fs::read_dir(cards_dir).expect("cards directory reads");
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    paths.sort();
    let mut definitions = BTreeMap::new();
    for path in paths {
        let file = loader::load_card_file(&path).expect("card file parses");
        if set_one_ids.contains(file.definition.id.as_str()) {
            definitions.insert(file.definition.id.to_string(), file.definition);
        }
    }
    definitions
}

/// The committed set 1 printings.
fn load_committed_printings(cards_dir: &Path) -> Vec<PrintingEntry> {
    let file = loader::load_printings_file(&cards_dir.join("sets").join("set-1-printings.ron"))
        .expect("printings file parses");
    file.printings
}

/// The committed definition of a snapshot card; the ID-set equality
/// asserted up front guarantees presence.
fn committed_definition<'a>(
    committed: &'a BTreeMap<String, CardDefinition>,
    card: &SnapshotCard,
) -> &'a CardDefinition {
    committed.get(card.id.as_str()).expect("id set equality guarantees presence")
}

/// The comparable identity of a printing.
fn printing_key(entry: &PrintingEntry) -> (String, String, Rarity, String) {
    (
        entry.definition.to_string(),
        entry.collector_number.clone(),
        entry.rarity,
        entry.language.clone(),
    )
}

/// Normalizes an ability name for comparison: case-insensitive, ignoring
/// everything but letters and digits (printed names differ in punctuation
/// and casing between research and authored data).
fn normalize_name(name: &str) -> String {
    name.to_lowercase().chars().filter(|character| character.is_alphanumeric()).collect()
}

/// Maps every snapshot printing group to one typed card, ordered by the
/// grouped (name, version) key for determinism.
fn map_snapshot(snapshot: &Snapshot) -> Vec<SnapshotCard> {
    let lorcana = index_lorcana(snapshot);
    let mut groups: BTreeMap<(String, Option<String>), Vec<&LorcastPrinting>> = BTreeMap::new();
    for printing in &snapshot.printings {
        groups.entry((printing.name.clone(), printing.version.clone())).or_default().push(printing);
    }
    let mut cards = Vec::new();
    for ((name, version), printings) in &groups {
        cards.push(map_card(name, version.as_deref(), printings, &lorcana));
    }
    cards
}

/// Indexes the `LorcanaJSON` cards by definition slug, keeping the first
/// entry of each gameplay card (special printings are skipped).
fn index_lorcana(snapshot: &Snapshot) -> BTreeMap<String, &LorcanaCard> {
    let mut index: BTreeMap<String, &LorcanaCard> = BTreeMap::new();
    for card in &snapshot.lorcana.cards {
        if card.rarity == "Special" {
            continue;
        }
        let slug = slug_from_full_name(&card.full_name).expect("lorcana full name slugs");
        index.entry(slug).or_insert(card);
    }
    index
}

fn map_card(
    name: &str,
    version: Option<&str>,
    printings: &[&LorcastPrinting],
    lorcana: &BTreeMap<String, &LorcanaCard>,
) -> SnapshotCard {
    let base = printings[0];
    let name = official_name(name, version);
    let (full_name, kind) = map_kind(&name, version, base);
    let label = full_name.clone();
    let id = CardDefinitionId::from_full_name(&full_name).expect("full name slugs");
    let source = lorcana.get(id.as_str()).copied();
    assert!(
        source.is_some() || !base.text.as_deref().is_some_and(|text| !text.trim().is_empty()),
        "{label}: no LorcanaJSON entry for a card with rules text"
    );

    let keywords = match source {
        Some(card) => map_keywords(card, base, &label),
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
        let Ok(number) = printing.collector_number.parse::<u32>() else {
            panic!("{label}: collector number {:?} is not an integer", printing.collector_number);
        };
        sorted.push((number, printing));
    }
    sorted.sort_by_key(|(number, _)| *number);
    let printings: Vec<PrintingEntry> = sorted
        .iter()
        .map(|(number, printing)| PrintingEntry {
            definition: id.clone(),
            collector_number: format!("{number:03}"),
            rarity: map_rarity(&printing.rarity, &label),
            language: "en".to_owned(),
        })
        .collect();

    let text =
        if matches!(kind, CardKind::Action { .. }) { action_text(base) } else { String::new() };
    let inks = map_inks(base, &label);
    let classifications = base
        .classifications
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|value| Classification::from_unchecked(value.clone()))
        .collect();

    SnapshotCard {
        id,
        label,
        name: CardName { name, also_named: Vec::new() },
        inks,
        cost: base.cost,
        inkable: base.inkwell,
        kind,
        classifications,
        text,
        keywords,
        printings,
        source_ability_names,
    }
}

/// Official capitalization corrections over the research source, applied
/// to the printed name only (the slug is unaffected).
fn official_name(name: &str, version: Option<&str>) -> String {
    match (name, version) {
        ("If it's Not Baroque", None) => "If It's Not Baroque".to_owned(),
        _ => name.to_owned(),
    }
}

/// The full printed name and typed kind of one card. Characters join
/// name and version with an en dash.
fn map_kind(name: &str, version: Option<&str>, base: &LorcastPrinting) -> (String, CardKind) {
    let types: BTreeSet<&str> = base.card_type.iter().map(String::as_str).collect();
    if types.contains("Character") {
        let version = version.expect("character has a version");
        let strength = base.strength.expect("character has strength");
        let willpower = base.willpower.expect("character has willpower");
        let lore = base.lore.expect("character has lore");
        (
            format!("{name} \u{2013} {version}"),
            CardKind::Character { version: version.to_owned(), strength, willpower, lore },
        )
    } else if types.contains("Action") {
        (name.to_owned(), CardKind::Action { song: types.contains("Song") })
    } else if types == BTreeSet::from(["Item"]) {
        (name.to_owned(), CardKind::Item)
    } else {
        panic!("{name}: unsupported card kind {:?}", base.card_type);
    }
}

fn map_inks(base: &LorcastPrinting, label: &str) -> InkSet {
    let names: Vec<&str> = if let Some(ink) = &base.ink {
        vec![ink.as_str()]
    } else {
        base.inks.as_deref().unwrap_or(&[]).iter().map(String::as_str).collect()
    };
    let inks = names
        .into_iter()
        .map(|name| match name {
            "Amber" => Ink::Amber,
            "Amethyst" => Ink::Amethyst,
            "Emerald" => Ink::Emerald,
            "Ruby" => Ink::Ruby,
            "Sapphire" => Ink::Sapphire,
            "Steel" => Ink::Steel,
            other => panic!("{label}: unknown ink {other:?}"),
        })
        .collect();
    InkSet::from_vec(inks).expect("snapshot inks form a valid set")
}

/// The action's effect text: the source display text minus the generated
/// sing reminder, which the song kind produces.
fn action_text(base: &LorcastPrinting) -> String {
    let text = base.text.as_deref().unwrap_or("");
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
        lines.join("\n")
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
/// mentions singing stays a visible placeholder. This mirrors
/// `import_set::is_sing_static`.
fn is_sing_static(ability: &LorcanaAbility) -> bool {
    ability.ability_type == "static"
        && ability.effect.as_deref().is_some_and(|text| {
            text.starts_with("A character with cost") && text.contains("sing this song")
        })
}

/// The printed value of a keyword instance; keyword parameters are
/// positive by schema bounds.
fn keyword_value<T>(ability: &LorcanaAbility, label: &str, keyword: &str) -> T
where
    T: TryFrom<i64>,
    T::Error: std::fmt::Display,
{
    let Some(value) = ability.keyword_value_number else {
        panic!("{label}: keyword {keyword} without a printed value");
    };
    assert!(value > 0, "{label}: keyword {keyword} value {value} is not positive");
    T::try_from(value)
        .unwrap_or_else(|error| panic!("{label}: keyword {keyword} value {value}: {error}"))
}

fn map_keywords(card: &LorcanaCard, base: &LorcastPrinting, label: &str) -> Vec<Keyword> {
    let instances: Vec<&LorcanaAbility> =
        card.abilities.iter().filter(|ability| is_keyword(ability)).collect();
    // The two research sources must agree on which keywords exist.
    let listed: BTreeSet<&str> = base.keywords.iter().map(String::as_str).collect();
    let structured: BTreeSet<&str> =
        instances.iter().filter_map(|ability| ability.keyword.as_deref()).collect();
    assert_eq!(listed, structured, "{label}: research sources disagree on keywords");
    let mut keywords = Vec::new();
    for instance in &instances {
        let name = instance.keyword.as_deref().unwrap_or("");
        let keyword = match name {
            "Bodyguard" => Keyword::Bodyguard,
            "Challenger" => Keyword::Challenger(keyword_value::<i32>(instance, label, name)),
            "Evasive" => Keyword::Evasive,
            "Reckless" => Keyword::Reckless,
            "Rush" => Keyword::Rush,
            "Shift" => {
                // Set 1 Shift always targets a character sharing the
                // card's name; the committed catalog pins the
                // requirement, so any snapshot drift fails parity there.
                Keyword::Shift {
                    cost: Box::new(CostExpr::Ink(ValueExpr::Fixed(keyword_value::<i32>(
                        instance, label, name,
                    )))),
                    target_requirement: ShiftTargetRequirement::SameName,
                }
            }
            "Singer" => Keyword::Singer(keyword_value::<u32>(instance, label, name)),
            "Support" => Keyword::Support,
            "Ward" => Keyword::Ward,
            other => panic!("{label}: unknown keyword {other:?}"),
        };
        keywords.push(keyword);
    }
    keywords
}

fn map_rarity(source: &str, label: &str) -> Rarity {
    match source {
        "Common" => Rarity::Common,
        "Uncommon" => Rarity::Uncommon,
        "Rare" => Rarity::Rare,
        "Super_rare" => Rarity::SuperRare,
        "Legendary" => Rarity::Legendary,
        "Enchanted" => Rarity::Enchanted,
        "Epic" => Rarity::Epic,
        "Iconic" => Rarity::Iconic,
        other => panic!("{label}: unknown rarity {other:?}"),
    }
}
