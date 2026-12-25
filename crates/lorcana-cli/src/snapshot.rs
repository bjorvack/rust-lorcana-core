//! Pinned research snapshots: provenance, JSON models, and hash-verified
//! loading for `import-set`.
//!
//! A snapshot directory `research/sets/set-N/` holds the two research
//! sources plus a `SOURCE.ron` written by `scripts/fetch-set-snapshot.sh`
//! recording each file's URL, retrieval date, and SHA-256. Loading verifies
//! every recorded hash before any content is parsed, so a modified snapshot
//! can never reach the import.

use std::path::Path;

use serde::Deserialize;

use lorcana_core::sha256::sha256_hex;

/// The provenance recorded in a snapshot's `SOURCE.ron`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotSource {
    /// The set the snapshot was fetched for.
    pub(crate) set: u16,
    /// Retrieval date, `YYYY-MM-DD`.
    pub(crate) fetched: String,
    /// The snapshot's files with their URLs and digests.
    pub(crate) files: Vec<SnapshotFile>,
}

/// One file of a pinned snapshot with its provenance.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotFile {
    /// File name inside the snapshot directory.
    pub(crate) name: String,
    /// The URL the file was fetched from.
    pub(crate) url: String,
    /// SHA-256 of the file as fetched.
    pub(crate) sha256: String,
}

/// One Lorcast printing entry (`cards.json`): the physical-card view of a
/// set with the statistics and display text the import maps to typed data.
#[derive(Debug, Deserialize)]
pub(crate) struct LorcastPrinting {
    /// Main printed name.
    pub(crate) name: String,
    /// Character version, when the printing is a character.
    pub(crate) version: Option<String>,
    /// Type-line components, such as `["Action", "Song"]`.
    #[serde(rename = "type", default)]
    pub(crate) card_type: Vec<String>,
    /// Ink cost.
    pub(crate) cost: u8,
    /// Whether the card can go into an inkwell.
    pub(crate) inkwell: bool,
    /// The card's ink, when the source spells it singularly.
    pub(crate) ink: Option<String>,
    /// The card's inks, when the source spells them as a collection.
    pub(crate) inks: Option<Vec<String>>,
    /// Printed strength (characters).
    pub(crate) strength: Option<i32>,
    /// Printed willpower (characters and locations).
    pub(crate) willpower: Option<i32>,
    /// Printed lore (characters and locations).
    pub(crate) lore: Option<i32>,
    /// Printed move cost (locations).
    pub(crate) move_cost: Option<i32>,
    /// Story classifications; the source spells none as null.
    pub(crate) classifications: Option<Vec<String>>,
    /// Display rules text, including the generated sing reminder the
    /// import strips.
    pub(crate) text: Option<String>,
    /// Keyword names the printing lists; cross-checked against the
    /// structured keyword instances.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub(crate) keywords: Vec<String>,
    /// Collector number within the set.
    pub(crate) collector_number: String,
    /// Printing rarity as the source spells it.
    pub(crate) rarity: String,
}

/// The `LorcanaJSON` set payload (`abilities.json`).
#[derive(Debug, Deserialize)]
pub(crate) struct LorcanaSet {
    /// The set's cards, including special printings the import skips.
    pub(crate) cards: Vec<LorcanaCard>,
}

/// One `LorcanaJSON` card: the structured view of one gameplay card.
#[derive(Debug, Deserialize)]
pub(crate) struct LorcanaCard {
    /// The full printed name.
    #[serde(rename = "fullName")]
    pub(crate) full_name: String,
    /// Printing rarity as the source spells it.
    pub(crate) rarity: String,
    /// Structured abilities: keyword instances with values, then named
    /// triggered, activated, and static abilities.
    #[serde(default)]
    pub(crate) abilities: Vec<LorcanaAbility>,
    /// The action's effect texts, when the card is an action.
    #[serde(default)]
    pub(crate) effects: Option<Vec<String>>,
    /// Official errata entries. The `Card Text / Updated text` entry is
    /// the authoritative display text when the research display text
    /// still carries the pre-errata wording (Befuddle).
    #[serde(default)]
    pub(crate) errata: Vec<String>,
}

/// One structured `LorcanaJSON` ability.
#[derive(Debug, Deserialize)]
pub(crate) struct LorcanaAbility {
    /// The ability category: `keyword`, `triggered`, `activated`, or
    /// `static`.
    #[serde(rename = "type")]
    pub(crate) ability_type: String,
    /// The keyword name, for keyword instances.
    pub(crate) keyword: Option<String>,
    /// The printed keyword value, for valued keywords.
    #[serde(rename = "keywordValueNumber")]
    pub(crate) keyword_value_number: Option<i64>,
    /// The printed ability name, when the ability is named.
    pub(crate) name: Option<String>,
    /// The ability's rules text without its name.
    pub(crate) effect: Option<String>,
    /// The full printed line including the name.
    #[serde(rename = "fullText")]
    pub(crate) full_text: Option<String>,
}

/// A verified snapshot: provenance plus the parsed research sources.
#[derive(Debug)]
pub(crate) struct Snapshot {
    /// The provenance record.
    pub(crate) source: SnapshotSource,
    /// The Lorcast printings, in file order.
    pub(crate) printings: Vec<LorcastPrinting>,
    /// The `LorcanaJSON` set data.
    pub(crate) lorcana: LorcanaSet,
}

/// Loads and hash-verifies the snapshot for `set` under `research_root`.
///
/// Every file recorded in `SOURCE.ron` is hashed and compared before any
/// content is parsed, so a tampered snapshot fails before the import can
/// write anything.
///
/// # Errors
///
/// Returns an error message when the snapshot directory or `SOURCE.ron`
/// cannot be read or parsed, the recorded set differs from the requested
/// one, a recorded file is missing or fails its hash check, a research
/// file does not parse as JSON, or the input is too long to hash.
pub(crate) fn load_snapshot(research_root: &Path, set: u16) -> Result<Snapshot, String> {
    let dir = research_root.join(format!("set-{set}"));
    let source_path = dir.join("SOURCE.ron");
    let source_text = std::fs::read_to_string(&source_path)
        .map_err(|error| format!("cannot read {}: {error}", source_path.display()))?;
    let source: SnapshotSource = ron::from_str(&source_text)
        .map_err(|error| format!("{}: invalid SOURCE.ron: {error}", source_path.display()))?;
    if source.set != set {
        return Err(format!(
            "{} records set {}, but set {set} was requested",
            source_path.display(),
            source.set
        ));
    }

    let mut printings = None;
    let mut lorcana = None;
    for file in &source.files {
        let path = dir.join(&file.name);
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let actual = sha256_hex(&bytes)?;
        let expected = file.sha256.to_ascii_lowercase();
        if actual != expected {
            return Err(format!(
                "{}: SHA-256 mismatch (recorded {expected}, found {actual}); refusing to import a modified snapshot",
                path.display()
            ));
        }
        match file.name.as_str() {
            "cards.json" => {
                printings = Some(parse_json(&path, &bytes)?);
            }
            "abilities.json" => {
                lorcana = Some(parse_json(&path, &bytes)?);
            }
            other => {
                return Err(format!("{}: unexpected snapshot file {other:?}", path.display()));
            }
        }
    }
    Ok(Snapshot {
        source,
        printings: printings
            .ok_or_else(|| format!("{}: does not record cards.json", source_path.display()))?,
        lorcana: lorcana
            .ok_or_else(|| format!("{}: does not record abilities.json", source_path.display()))?,
    })
}

/// Parses one research file as JSON, naming the file on failure.
fn parse_json<T: serde::de::DeserializeOwned>(path: &Path, bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes)
        .map_err(|error| format!("{}: invalid research data: {error}", path.display()))
}

#[cfg(test)]
pub(crate) mod fixture {
    //! Builds throwaway snapshot directories for the import tests.

    use std::path::Path;

    use lorcana_core::sha256::sha256_hex;

    /// Writes `cards.json` and `abilities.json` plus a matching
    /// `SOURCE.ron` into `dir`.
    ///
    /// # Errors
    ///
    /// Returns the I/O or hashing error message when the fixture cannot
    /// be written.
    pub(crate) fn write_snapshot(
        dir: &Path,
        set: u16,
        cards_json: &str,
        abilities_json: &str,
    ) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        std::fs::write(dir.join("cards.json"), cards_json).map_err(|error| error.to_string())?;
        std::fs::write(dir.join("abilities.json"), abilities_json)
            .map_err(|error| error.to_string())?;
        let source = format!(
            "SnapshotSource(\n            set: {set},\n            fetched: \"2026-12-15\",\n            files: [\n                SnapshotFile(\n                    name: \"cards.json\",\n                    url: \"https://research.test/cards\",\n                    sha256: \"{}\",\n                ),\n                SnapshotFile(\n                    name: \"abilities.json\",\n                    url: \"https://research.test/abilities\",\n                    sha256: \"{}\",\n                ),\n            ],\n        )\n",
            sha256_hex(cards_json.as_bytes())?,
            sha256_hex(abilities_json.as_bytes())?,
        );
        std::fs::write(dir.join("SOURCE.ron"), source).map_err(|error| error.to_string())
    }

    /// A fresh unique temporary directory for one test.
    pub(crate) fn temp_dir(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("lorcana-cli-import-{}-{label}", std::process::id()))
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture, load_snapshot};

    const CARDS_JSON: &str = r#"[{"name":"Smash","version":null,"type":["Action"],"cost":3,
        "inkwell":true,"ink":"Steel","classifications":[],"text":"Deal 3 damage to chosen character.",
        "keywords":[],"collector_number":"200","rarity":"Uncommon"}]"#;
    const ABILITIES_JSON: &str = r#"{"cards":[{"fullName":"Smash","rarity":"Uncommon","abilities":[],
        "effects":["Deal 3 damage to chosen character."]}]}"#;

    #[test]
    fn verified_snapshot_loads_both_sources() {
        let research_dir = fixture::temp_dir("verified");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS_JSON, ABILITIES_JSON)
            .expect("fixture");
        let snapshot = load_snapshot(&research_dir, 1).expect("loads");
        assert_eq!(snapshot.source.set, 1);
        assert_eq!(snapshot.printings.len(), 1);
        assert_eq!(snapshot.printings[0].name, "Smash");
        assert_eq!(snapshot.lorcana.cards.len(), 1);
        std::fs::remove_dir_all(&research_dir).expect("cleanup");
    }

    #[test]
    fn modified_snapshot_is_rejected_naming_the_file() {
        let research_dir = fixture::temp_dir("tampered");
        fixture::write_snapshot(&research_dir.join("set-1"), 1, CARDS_JSON, ABILITIES_JSON)
            .expect("fixture");
        std::fs::write(research_dir.join("set-1/cards.json"), "[{\"name\":\"Tampered\"}]")
            .expect("tamper");
        let error = load_snapshot(&research_dir, 1).expect_err("refused");
        assert!(error.contains("cards.json"), "{error}");
        assert!(error.contains("SHA-256 mismatch"), "{error}");
        std::fs::remove_dir_all(&research_dir).expect("cleanup");
    }

    #[test]
    fn requested_set_must_match_the_recorded_set() {
        let research_dir = fixture::temp_dir("set-mismatch");
        // The snapshot directory is set 2, but its SOURCE.ron records set 1.
        fixture::write_snapshot(&research_dir.join("set-2"), 1, CARDS_JSON, ABILITIES_JSON)
            .expect("fixture");
        let error = load_snapshot(&research_dir, 2).expect_err("refused");
        assert!(error.contains("records set 1"), "{error}");
        std::fs::remove_dir_all(&research_dir).expect("cleanup");
    }
}

/// Deserializes a null collection as empty: later sets spell "no keywords"
/// as `null` where earlier sets omit the field.
fn null_as_empty<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<Vec<String>>::deserialize(deserializer)?.unwrap_or_default())
}
