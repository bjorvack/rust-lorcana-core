//! The shared cache-tree scan: finds deck-shaped JSON payloads in an
//! external deck-source cache directory.
//!
//! A payload is *deck-shaped* when it is a JSON object carrying a string
//! `name` and a non-empty `cards` array whose entries are objects with a
//! string `name` and a positive numeric `count` — the inkdecks deck-file
//! shape. The scan probes the cache's well-known directories (`decks/`,
//! `tournaments/`, `listing/`) in sorted file order and extracts every
//! deck-shaped object, embedded at any bounded depth, so a cache that
//! grows decklists into tournament or listing files is picked up without
//! a format change here. Anything else in the cache (browser profiles,
//! index files) is ignored.
//!
//! Consumers: the anchor importer (`import-anchors`) and, later, the
//! methodology change's synergy mining.

use std::path::{Path, PathBuf};

/// One deck-shaped payload found in a cache tree.
#[derive(Clone, Debug)]
pub(crate) struct DeckPayload {
    /// The JSON file the payload came from, relative to the cache root.
    pub(crate) cache_path: String,
    /// The payload's deck name.
    pub(crate) name: String,
    /// The payload's `id` field, when present (inkdecks deck files carry
    /// their numeric deck id; it links a deck file to its tournament's
    /// decklist entry).
    pub(crate) id: Option<String>,
    /// The payload's card entries, in document order.
    pub(crate) cards: Vec<RawCard>,
}

/// One `{name, count}` entry of a deck-shaped payload.
#[derive(Clone, Debug)]
pub(crate) struct RawCard {
    /// The card's printed full name as the source spells it.
    pub(crate) name: String,
    /// How many copies the deck includes.
    pub(crate) count: u32,
}

/// How deep the scan follows nested JSON objects and arrays before
/// stopping. Cache payloads embed decks a level or two deep at most; the
/// bound keeps the walk finite on pathological input.
const MAX_EMBED_DEPTH: usize = 8;

/// The cache directories the scan probes, in deterministic order.
const CACHE_SUBDIRS: [&str; 3] = ["decks", "tournaments", "listing"];

/// Scans the cache tree for deck-shaped JSON payloads, in sorted source
/// order. The same deck found twice (a deck file and an embedded copy)
/// appears once per source; content-level deduplication is the caller's
/// policy.
///
/// # Errors
///
/// Returns an error message when the cache root or a probed directory
/// cannot be read, or a probed JSON file cannot be parsed.
pub(crate) fn scan(cache_dir: &Path) -> Result<Vec<DeckPayload>, String> {
    if !cache_dir.is_dir() {
        return Err(format!(
            "cache directory {} does not exist or is not a directory",
            cache_dir.display()
        ));
    }
    let mut payloads = Vec::new();
    for subdir in CACHE_SUBDIRS {
        for (relative, path) in json_files(&cache_dir.join(subdir), subdir)? {
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let value: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
            extract(&value, &relative, 0, &mut payloads);
        }
    }
    Ok(payloads)
}

/// Lists one cache directory's JSON files as (cache-relative, absolute)
/// pairs in sorted order.
///
/// # Errors
///
/// Returns an error message when the directory exists but cannot be read.
pub(crate) fn json_files(dir: &Path, subdir: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        // A missing probe directory holds no payloads; that is data, not
        // an error (the importer reports what it saw).
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(error) => return Err(format!("cannot read {}: {error}", dir.display())),
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("json") {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("{}: non-UTF-8 file name", path.display()))?;
            files.push((format!("{subdir}/{name}"), path));
        }
    }
    files.sort();
    Ok(files)
}

/// Recursively extracts deck-shaped objects from one JSON value.
fn extract(value: &serde_json::Value, path: &str, depth: usize, out: &mut Vec<DeckPayload>) {
    if depth > MAX_EMBED_DEPTH {
        return;
    }
    match value {
        serde_json::Value::Object(object) => {
            if let Some(payload) = deck_shape(object, path) {
                // A deck payload's members are its own data, not a place
                // where further decks embed.
                out.push(payload);
                return;
            }
            for member in object.values() {
                extract(member, path, depth + 1, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                extract(item, path, depth + 1, out);
            }
        }
        _ => {}
    }
}

/// Parses one JSON object as a deck-shaped payload, or `None` when it
/// does not carry the shape.
fn deck_shape(
    object: &serde_json::Map<String, serde_json::Value>,
    path: &str,
) -> Option<DeckPayload> {
    let name = object.get("name")?.as_str()?;
    let cards_value = object.get("cards")?.as_array()?;
    if cards_value.is_empty() {
        return None;
    }
    let mut cards = Vec::with_capacity(cards_value.len());
    for card in cards_value {
        let entry = card.as_object()?;
        let card_name = entry.get("name")?.as_str()?;
        let count = entry.get("count")?.as_u64()?;
        let count = u32::try_from(count).ok()?;
        if count == 0 {
            return None;
        }
        cards.push(RawCard { name: card_name.to_owned(), count });
    }
    let id = object.get("id").and_then(serde_json::Value::as_str).map(str::to_owned);
    Some(DeckPayload { cache_path: path.to_owned(), name: name.to_owned(), id, cards })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a test cache tree and returns its root.
    fn cache(label: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("lorcana-cache-scan-{label}"));
        let _ = std::fs::remove_dir_all(&root);
        for (relative, body) in files {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("cache dir");
            std::fs::write(&path, body).expect("cache file");
        }
        root
    }

    #[test]
    fn scan_extracts_embedded_deck_payloads_across_the_probed_directories() {
        let root = cache(
            "embedded",
            &[
                (
                    "decks/9.json",
                    r#"{"id":"9","name":"Deck File","cards":[{"count":3,"name":"A"}]}"#,
                ),
                (
                    "tournaments/123.json",
                    r#"{"id":"123","name":"T","decklists":[
                        {"deckId":"5","player":"P"},
                        {"deckId":"6","name":"Embedded Deck","cards":[{"count":2,"name":"B"}]}
                    ]}"#,
                ),
                ("listing/p1.json", r#"{"rows":[{"id":"7","name":"No Cards Here"}]}"#),
                (
                    "chrome-profile/junk.json",
                    r#"{"name":"Browser Junk","cards":[{"count":1,"name":"X"}]}"#,
                ),
                ("index.json", r#"{"tournaments":[]}"#),
            ],
        );
        let payloads = scan(&root).expect("scan succeeds");
        let paths: Vec<&str> = payloads.iter().map(|payload| payload.cache_path.as_str()).collect();
        assert_eq!(paths, ["decks/9.json", "tournaments/123.json"], "{payloads:?}");
        // The deck file's id links it to its tournament's decklist entry.
        assert_eq!(payloads[0].id.as_deref(), Some("9"));
        assert_eq!(payloads[0].cards.len(), 1);
        let embedded = &payloads[1];
        assert_eq!(embedded.name, "Embedded Deck");
        assert_eq!(embedded.cards[0].count, 2);
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn scan_reports_a_missing_cache_root_as_an_error() {
        let missing = std::env::temp_dir().join("lorcana-cache-scan-absent");
        let _ = std::fs::remove_dir_all(&missing);
        let error = scan(&missing).expect_err("refused");
        assert!(error.contains("does not exist"), "{error}");
    }

    #[test]
    fn scan_fails_loudly_on_an_unparsable_probed_file() {
        let root = cache("broken", &[("decks/broken.json", "{not json")]);
        let error = scan(&root).expect_err("refused");
        assert!(error.contains("broken.json"), "{error}");
        std::fs::remove_dir_all(&root).expect("cleanup");
    }

    #[test]
    fn scan_ignores_shapes_that_do_not_carry_positive_counts() {
        let root = cache(
            "shapes",
            &[
                ("decks/empty.json", r#"{"name":"Empty","cards":[]}"#),
                ("decks/zero.json", r#"{"name":"Zero","cards":[{"count":0,"name":"A"}]}"#),
                ("decks/ok.json", r#"{"name":"Ok","cards":[{"count":1,"name":"A"}]}"#),
            ],
        );
        let payloads = scan(&root).expect("scan succeeds");
        assert_eq!(payloads.len(), 1, "{payloads:?}");
        assert_eq!(payloads[0].name, "Ok");
        std::fs::remove_dir_all(&root).expect("cleanup");
    }
}
