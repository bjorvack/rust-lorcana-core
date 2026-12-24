//! The anchor-corpus evaluation runner: loads a trained checkpoint,
//! plays the committed anchor corpus (heuristic-piloted tournament decks
//! per design D5), and records the per-anchor table plus the
//! `vs_anchors` gate — the success bar's first live measurement.
//!
//! Runs under `taskpolicy -b`; the report lands next to the checkpoint's
//! run directory as `eval-anchors.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use burn::prelude::*;

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::eval::{evaluate, load_anchors, AnchorDeck, EvalConfig, EvalReport};
use lorcana_nn::{CardTable, PolicyDriver};

type EvalInputs = (PolicyDriver, Encoder, Vec<Player>, Vec<CardDefinition>, CardRegistry);

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(2);
    }
}

struct Args {
    checkpoint: PathBuf,
    anchors_dir: PathBuf,
    games_per_anchor: usize,
    seed: u64,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        checkpoint: repo_root().join("runs/day1/best/model.bpk"),
        anchors_dir: repo_root().join("fixtures/eval-anchors"),
        games_per_anchor: 50,
        seed: 0xE0,
    };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < raw.len() {
        match raw[index].as_str() {
            "--checkpoint" => {
                index += 1;
                let value = raw.get(index).ok_or("--checkpoint requires a path")?;
                args.checkpoint = PathBuf::from(value);
            }
            "--anchors-dir" => {
                index += 1;
                let value = raw.get(index).ok_or("--anchors-dir requires a path")?;
                args.anchors_dir = PathBuf::from(value);
            }
            "--games-per-anchor" => {
                index += 1;
                let value = raw.get(index).ok_or("--games-per-anchor requires a number")?;
                args.games_per_anchor =
                    value.parse().map_err(|error| format!("{value}: {error}"))?;
            }
            "--seed" => {
                index += 1;
                let value = raw.get(index).ok_or("--seed requires a number")?;
                args.seed = value.parse().map_err(|error| format!("{value}: {error}"))?;
            }
            other => return Err(format!("unknown eval-anchors argument {other:?}")),
        }
        index += 1;
    }
    Ok(args)
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn cards_dir() -> PathBuf {
    repo_root().join("cards")
}

/// The committed Set-1/Set-2 catalog, built strictly (the training
/// runner's pattern).
fn registry() -> Result<CardRegistry, String> {
    let dir = cards_dir();
    let mut files = Vec::new();
    let entries = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("ron") {
            continue;
        }
        let file = loader::load_card_file(&path)
            .map_err(|diagnostic| format!("{}: {diagnostic}", path.display()))?;
        files.push((path, file));
    }
    let mut manifests = Vec::new();
    let mut printings_files = Vec::new();
    for set in [1, 2] {
        let manifest_path = dir.join("sets").join(format!("set-{set}.ron"));
        if manifest_path.exists() {
            let manifest = loader::load_set_manifest(&manifest_path)
                .map_err(|diagnostic| format!("{}: {diagnostic}", manifest_path.display()))?;
            manifests.push((manifest_path, manifest));
            let printings_path = dir.join("sets").join(format!("set-{set}-printings.ron"));
            let printings = loader::load_printings_file(&printings_path)
                .map_err(|diagnostic| format!("{}: {diagnostic}", printings_path.display()))?;
            printings_files.push((printings_path, printings));
        }
    }
    // The catalog the harness declares is Sets 1-2: card files beyond the
    // loaded printings (a later set imported into cards/) are not part of
    // this registry, so their definitions cannot strand the strict build
    // with a missing printing.
    let printable: std::collections::BTreeSet<CardDefinitionId> = printings_files
        .iter()
        .flat_map(|(_, printings)| printings.printings.iter())
        .map(|printing| printing.definition.clone())
        .collect();
    files.retain(|(_, file)| printable.contains(&file.definition.id));
    CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Strict).map_err(
        |diagnostics| diagnostics.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"),
    )
}

/// Loads the checkpoint, card table, encoder, and the game scaffolding
/// against the committed vocabulary.
///
/// # Errors
///
/// Returns an error message when the vocabulary, catalog, or checkpoint
/// cannot be loaded (a vocabulary mismatch refuses the artifact loudly).
fn eval_inputs(args: &Args) -> Result<EvalInputs, String> {
    let vocabulary: CardVocabulary = ron::from_str(
        &std::fs::read_to_string(repo_root().join("fixtures/vocab/card-vocab.ron"))
            .map_err(|error| format!("cannot read vocabulary: {error}"))?,
    )
    .map_err(|error| format!("cannot parse vocabulary: {error}"))?;
    vocabulary.verify().map_err(|error| format!("vocabulary: {error}"))?;

    let registry = registry()?;
    let definitions_map: BTreeMap<CardDefinitionId, CardDefinition> = registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();
    let encoder = Encoder::new(vocabulary.clone(), &definitions_map)
        .map_err(|error| format!("encoder: {error}"))?;
    let mut cards = BTreeMap::new();
    for id in definitions_map.keys() {
        let features = encoder
            .card_features(id)
            .ok_or_else(|| format!("definition {id} is not in the vocabulary"))?
            .clone();
        cards.insert(id.clone(), features);
    }
    let table = CardTable::new(&vocabulary, &cards);
    let device = Device::flex();
    let policy = lorcana_nn::artifact::load(&args.checkpoint, &device, &vocabulary)
        .map_err(|error| format!("checkpoint {}: {error}", args.checkpoint.display()))?;
    let driver = PolicyDriver::new(policy, table, &device);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    Ok((driver, encoder, players, definitions, registry))
}

/// The training deck: the first 15 registry definitions, 4 copies each —
/// exactly the deck the run trained on (design D5's v1 note: AI-built
/// decks arrive with the deck-search change).
fn training_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect()
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let (driver, encoder, players, definitions, registry) = eval_inputs(&args)?;
    let anchors = load_anchors(&args.anchors_dir, &definitions)
        .map_err(|error| format!("anchors: {error}"))?;
    if anchors.is_empty() {
        return Err(format!(
            "no anchors in {} — run `lorcana-cli import-anchors` first",
            args.anchors_dir.display()
        ));
    }
    println!(
        "eval-anchors: {} anchor(s), {} games per anchor (mirrored), checkpoint {}",
        anchors.len(),
        args.games_per_anchor * 2,
        args.checkpoint.display()
    );

    // Both seats carry the run's training deck; the anchor replaces only
    // the opponent seat's list inside each game (design D5).
    let deck = training_deck(&registry);
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let config = EvalConfig { games_per_opponent: args.games_per_anchor, seed: args.seed, anchors };
    let report = evaluate(&driver, &encoder, &config, None, &players, &definitions, &decks)
        .map_err(|error| format!("eval: {error}"))?;
    print_report(&report, &config.anchors);

    // The report lands in the run directory, next to eval-latest.json.
    let out = args
        .checkpoint
        .parent()
        .and_then(Path::parent)
        .map_or(PathBuf::from("eval-anchors.json"), |run_dir| run_dir.join("eval-anchors.json"));
    let json = serde_json::to_string_pretty(&report).map_err(|error| format!("report: {error}"))?;
    std::fs::write(&out, json + "\n")
        .map_err(|error| format!("cannot write {}: {error}", out.display()))?;
    println!("report: {}", out.display());
    Ok(())
}

/// Prints the per-anchor table and the gate verdict.
fn print_report(report: &EvalReport, anchors: &[AnchorDeck]) {
    println!("{:<40} {:>14} {:>7}", "anchor", "games", "win %");
    for anchor in anchors {
        let hash = anchor.hash();
        let games = report.anchor_games.get(hash).copied().unwrap_or(0);
        let rate = report.anchor_win_rates.get(hash).copied().unwrap_or(0.0);
        let percent = rate * 100.0;
        println!("{:<40} {:>14} {:>6.1}%", anchor.name(), games, percent);
    }
    #[expect(clippy::cast_precision_loss, reason = "the rate only formats a percent")]
    let corpus_rate =
        report.anchor_win_rates.values().sum::<f64>() / report.anchor_win_rates.len().max(1) as f64;
    println!(
        "corpus: {:.1}% | vs_anchors gate: {}{}",
        corpus_rate * 100.0,
        match report.gates.vs_anchors {
            Some(true) => "PASS",
            Some(false) => "FAIL",
            None => "n/a",
        },
        if report.gates.vs_anchors_provisional {
            " (provisional: fewer than 3 anchors)"
        } else {
            ""
        }
    );
    println!(
        "reference agents: random {:.0}% | heuristic {:.0}%",
        report.win_rates["random"] * 100.0,
        report.win_rates["heuristic"] * 100.0
    );
}
