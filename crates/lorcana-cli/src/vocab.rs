//! The `vocab` command: walk the card registry and write the generated
//! card vocabulary (`fixtures/vocab/card-vocab.ron` plus a JSON twin for
//! the wasm client).
//!
//! Dry-run by default; `--write` writes both files, `--check` regenerates
//! in memory and exits nonzero when the committed files drift. The RON and
//! JSON twins carry identical content and the same canonical hash.

use std::collections::BTreeSet;
use std::path::Path;

use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::CardDefinitionId;
use lorcana_encoding::definition_families;
use lorcana_encoding::CardVocabulary;

/// The committed vocabulary fixture directory.
pub(crate) fn default_vocab_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("fixtures").join("vocab")
}

/// Runs the vocab command.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, a flag is
/// unknown, the vocabulary hash cannot be computed, or a file cannot be
/// written.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut write = false;
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "--write" => write = true,
            "--check" => check = true,
            other => return Err(format!("unknown vocab flag {other:?}")),
        }
    }
    if write && check {
        return Err("--write and --check are mutually exclusive".to_owned());
    }

    let (registry, _) = super::load_catalog(cards_dir)?;
    let vocabulary = build(&registry)?;

    let ron_path = default_vocab_dir().join("card-vocab.ron");
    let json_path = default_vocab_dir().join("card-vocab.json");
    let ron_text = ron::ser::to_string_pretty(&vocabulary, ron_pretty_config())
        .map_err(|error| format!("cannot render vocabulary RON: {error}"))?;
    let json_text = serde_json::to_string_pretty(&vocabulary)
        .map_err(|error| format!("cannot render vocabulary JSON: {error}"))?;

    if check {
        let committed_ron = std::fs::read_to_string(&ron_path)
            .map_err(|error| format!("{}: cannot read: {error}", ron_path.display()))?;
        let committed_json = std::fs::read_to_string(&json_path)
            .map_err(|error| format!("{}: cannot read: {error}", json_path.display()))?;
        if committed_ron != ron_text || committed_json != json_text {
            eprintln!(
                "vocabulary drift: {} or {} is stale",
                ron_path.display(),
                json_path.display()
            );
            return Ok(1);
        }
        println!(
            "vocabulary up to date: {} definitions, {} effect ops, sha256 {}",
            vocabulary.definitions.len(),
            vocabulary.effect_ops.len(),
            vocabulary.content_sha256()
        );
        return Ok(0);
    }

    if write {
        std::fs::create_dir_all(default_vocab_dir())
            .map_err(|error| format!("cannot create {}: {error}", default_vocab_dir().display()))?;
        std::fs::write(&ron_path, &ron_text)
            .map_err(|error| format!("cannot write {}: {error}", ron_path.display()))?;
        std::fs::write(&json_path, &json_text)
            .map_err(|error| format!("cannot write {}: {error}", json_path.display()))?;
    }
    println!(
        "{} definitions, {} effect ops, {} trigger kinds, {} keywords, {} classifications, {} play options; sha256 {}{}",
        vocabulary.definitions.len(),
        vocabulary.effect_ops.len(),
        vocabulary.trigger_kinds.len(),
        vocabulary.keywords.len(),
        vocabulary.classifications.len(),
        vocabulary.play_options.len(),
        vocabulary.content_sha256(),
        if write { " (written)" } else { " (dry run)" },
    );
    Ok(0)
}

/// The fixed RON pretty config; a stable config keeps regeneration
/// byte-identical.
fn ron_pretty_config() -> ron::ser::PrettyConfig {
    let mut config = ron::ser::PrettyConfig::default();
    config.struct_names = true;
    config
}

/// Walks every definition and builds the verified vocabulary.
///
/// # Errors
///
/// Returns an error message when the canonical hash cannot be computed.
pub(crate) fn build(registry: &CardRegistry) -> Result<CardVocabulary, String> {
    let mut definitions = Vec::new();
    let mut effect_ops = BTreeSet::new();
    let mut trigger_kinds = BTreeSet::new();
    let mut keywords = BTreeSet::new();
    let mut classifications = BTreeSet::new();
    let mut play_options = BTreeSet::new();

    for definition in registry.definitions() {
        collect(
            definition,
            &mut definitions,
            &mut effect_ops,
            &mut trigger_kinds,
            &mut keywords,
            &mut classifications,
            &mut play_options,
        );
    }

    CardVocabulary::new(
        definitions,
        effect_ops,
        trigger_kinds,
        keywords,
        classifications,
        play_options,
    )
    .map_err(|error| error.to_string())
}

/// The per-definition walk, accumulated into the family sets.
fn collect(
    definition: &lorcana_core::schema::CardDefinition,
    definitions: &mut Vec<String>,
    effect_ops: &mut BTreeSet<String>,
    trigger_kinds: &mut BTreeSet<String>,
    keywords: &mut BTreeSet<String>,
    classifications: &mut BTreeSet<String>,
    play_options: &mut BTreeSet<String>,
) {
    let _: CardDefinitionId = definition.id.clone();
    let families = definition_families(definition);
    definitions.push(definition.id.as_str().to_owned());
    effect_ops.extend(families.effect_ops);
    trigger_kinds.extend(families.trigger_kinds);
    keywords.extend(families.keywords);
    classifications.extend(families.classifications);
    play_options.extend(families.play_options);
}
