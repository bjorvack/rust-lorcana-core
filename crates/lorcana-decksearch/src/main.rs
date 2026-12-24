//! The deck-search runner: a seeded MAP-Elites search over behavioral
//! descriptors, exporting the archive JSON and every elite as an
//! arena-playable decklist (openspec `add-search-and-deck-methodology`,
//! capability `deck-map-elites`).
//!
//! ```sh
//! cargo run -p lorcana-decksearch --release -- \
//!   --generations 8 --population 16 --budget 2 --out runs/decksearch-1 \
//!   [--seed N] [--threads N] [--archive 4,4,4] [--synergy PATH] \
//!   [--init-archive PATH]
//! ```
//!
//! `--init-archive PATH` warm-starts from a previous run's `archive.json`:
//! its elite genomes seed the population (fitness re-evaluated at this
//! run's budget) and the generation counter continues from the previous
//! run's total. An absent file initializes fresh, exactly as without the
//! flag; an unusable one is an error.
//!
//! `--probe DECKS` skips the search and prints the descriptor reachability
//! report (openspec `widen-decksearch-cells`): where sampled legal decks
//! land under the configured bands. Deterministic per `--seed`.
//!
//! The synergy file defaults to the repo's committed
//! `fixtures/synergy/pairs.json`; an absent file shapes nothing, silently.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_cards::legality::FormatSnapshot;
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_decksearch::export::{archive_export, elite_files, load_warm_start};
use lorcana_decksearch::reachability::{probe, ProbeConfig};
use lorcana_decksearch::{
    load as load_synergy, run as run_search, Genome, LoadOutcome, OpponentSuite, SearchConfig,
};

/// Decks the run's reachability probe samples to report spread against
/// reachable cells.
const REACHABILITY_DECKS: usize = 200;

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(2);
    }
}

struct Args {
    generations: usize,
    population: usize,
    budget: usize,
    seed: u64,
    threads: usize,
    bands: (usize, usize, usize),
    out: PathBuf,
    synergy: PathBuf,
    init_archive: Option<PathBuf>,
    probe: Option<usize>,
    cards_dir: PathBuf,
    anchors_dir: PathBuf,
    profile_dir: PathBuf,
    snapshot: PathBuf,
}

impl Default for Args {
    fn default() -> Self {
        let root = repo_root();
        Self {
            generations: 6,
            population: 12,
            budget: 2,
            seed: 2026,
            threads: std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get),
            bands: (4, 4, 4),
            out: root.join("runs").join("decksearch"),
            synergy: root.join("fixtures").join("synergy").join("pairs.json"),
            init_archive: None,
            probe: None,
            cards_dir: root.join("cards"),
            anchors_dir: root.join("fixtures").join("eval-anchors"),
            profile_dir: root.join("fixtures").join("strategies"),
            snapshot: root.join("fixtures").join("formats").join("infinity.ron"),
        }
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;
    while index < raw.len() {
        let flag = raw[index].as_str();
        let value = |message: &str| -> Result<String, String> {
            raw.get(index + 1).cloned().ok_or_else(|| format!("{flag} requires a value: {message}"))
        };
        match flag {
            "--generations" => {
                args.generations =
                    value("a count")?.parse().map_err(|_| "--generations expects a number")?;
            }
            "--population" => {
                args.population =
                    value("a count")?.parse().map_err(|_| "--population expects a number")?;
            }
            "--budget" => {
                args.budget = value("a count")?.parse().map_err(|_| "--budget expects a number")?;
            }
            "--seed" => {
                args.seed = value("a number")?.parse().map_err(|_| "--seed expects a number")?;
            }
            "--threads" => {
                args.threads =
                    value("a count")?.parse().map_err(|_| "--threads expects a number")?;
            }
            "--archive" => {
                let value = value("pace,control,curve band counts")?;
                let parts: Vec<&str> = value.split(',').collect();
                if parts.len() != 3 {
                    return Err("--archive expects three comma-separated band counts".to_owned());
                }
                let parse = |part: &str| {
                    part.trim().parse::<usize>().map_err(|_| "--archive expects numbers")
                };
                args.bands = (parse(parts[0])?, parse(parts[1])?, parse(parts[2])?);
            }
            "--out" => args.out = PathBuf::from(value("a path")?),
            "--synergy" => args.synergy = PathBuf::from(value("a path")?),
            "--init-archive" => args.init_archive = Some(PathBuf::from(value("a path")?)),
            "--probe" => {
                args.probe =
                    Some(value("a deck count")?.parse().map_err(|_| "--probe expects a number")?);
            }
            "--cards" => args.cards_dir = PathBuf::from(value("a path")?),
            "--anchors-dir" => args.anchors_dir = PathBuf::from(value("a path")?),
            "--profile-dir" => args.profile_dir = PathBuf::from(value("a path")?),
            "--snapshot" => args.snapshot = PathBuf::from(value("a path")?),
            other => return Err(format!("unknown argument {other:?}")),
        }
        index += 2;
    }
    Ok(args)
}

/// The committed Set-1/Set-2 catalog, built strictly (the training
/// runner's pattern).
fn registry(cards_dir: &Path) -> Result<CardRegistry, String> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(cards_dir)
        .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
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
        let manifest_path = cards_dir.join("sets").join(format!("set-{set}.ron"));
        if manifest_path.exists() {
            let manifest = loader::load_set_manifest(&manifest_path)
                .map_err(|diagnostic| format!("{}: {diagnostic}", manifest_path.display()))?;
            manifests.push((manifest_path, manifest));
            let printings_path = cards_dir.join("sets").join(format!("set-{set}-printings.ron"));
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

/// The fitness reference deck: four copies each of the registry's vanilla
/// definitions (no abilities, effects, keywords, or play options),
/// characters first, to 60 — the deterministic deck every fitness
/// opponent pilots.
fn reference_deck(registry: &CardRegistry) -> Vec<CardDefinitionId> {
    let mut vanilla: Vec<&CardDefinition> = registry
        .definitions()
        .filter(|definition| {
            definition.abilities.is_empty()
                && definition.effects.is_empty()
                && definition.keywords.is_empty()
                && definition.play_options.is_empty()
        })
        .collect();
    vanilla.sort_by(|left, right| left.id.cmp(&right.id));
    let mut deck = Vec::with_capacity(60);
    for definition in vanilla {
        for _ in 0..4 {
            if deck.len() >= 60 {
                return deck;
            }
            deck.push(definition.id.clone());
        }
    }
    deck
}

/// The anchors corpus as init genomes, when the fixture directory is
/// present (an absent directory seeds nothing — the search falls back to
/// its basin-stratified random decks).
fn anchor_genomes(dir: &Path) -> Result<Vec<Genome>, String> {
    let index_path = dir.join("anchors.json");
    if !index_path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&index_path)
        .map_err(|error| format!("cannot read {}: {error}", index_path.display()))?;
    let index: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("cannot parse {}: {error}", index_path.display()))?;
    let mut genomes = Vec::new();
    for entry in index.get("anchors").and_then(|anchors| anchors.as_array()).into_iter().flatten() {
        let hash = entry.get("hash").and_then(|hash| hash.as_str()).unwrap_or_default().to_owned();
        let path = dir.join(format!("{hash}.json"));
        let file_text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let file: serde_json::Value = serde_json::from_str(&file_text)
            .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
        let mut counts = BTreeMap::new();
        for card in file.get("cards").and_then(|cards| cards.as_array()).into_iter().flatten() {
            let definition = card
                .get("definition")
                .and_then(|definition| definition.as_str())
                .unwrap_or_default()
                .to_owned();
            let count = card.get("count").and_then(serde_json::Value::as_u64).unwrap_or(0);
            let id = definition.parse::<CardDefinitionId>().map_err(|error| {
                format!("{}: invalid definition id {definition:?}: {error}", path.display())
            })?;
            counts.insert(id, u32::try_from(count).unwrap_or(0));
        }
        genomes.push(Genome::new(counts));
    }
    Ok(genomes)
}

#[expect(
    clippy::too_many_lines,
    reason = "the runner's load-run-export flow reads as one sequence; splitting it would scatter the output lines"
)]
fn run() -> Result<(), String> {
    let args = parse_args()?;
    let registry = registry(&args.cards_dir)?;
    let snapshot = FormatSnapshot::load(&args.snapshot)?;
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    if let Some(decks) = args.probe {
        let config =
            ProbeConfig { seed: args.seed, decks, bands: args.bands, ..ProbeConfig::default() };
        println!("{}", probe(&config, &registry, &snapshot));
        return Ok(());
    }
    let reference = reference_deck(&registry);
    let profiles = lorcana_arena::StrategyProfile::load_dir(&args.profile_dir)?;
    let suite = OpponentSuite::with_profiles(&profiles);
    let mut init = anchor_genomes(&args.anchors_dir)?;
    let mut generation_offset = 0;
    if let Some(path) = &args.init_archive {
        match load_warm_start(path)? {
            Some(warm) => {
                println!(
                    "warm-start: {} genome(s) from {}, generation counter resumes at {}",
                    warm.genomes.len(),
                    path.display(),
                    warm.next_generation_offset
                );
                init = warm.genomes;
                generation_offset = warm.next_generation_offset;
            }
            None => println!("warm-start: {} absent, fresh init", path.display()),
        }
    }

    let synergy = match load_synergy(&args.synergy) {
        Ok(LoadOutcome::Shaped(shaping)) => {
            println!(
                "synergy shaping: {} high-lift pair(s) from {}",
                shaping.high_lift_pair_count(),
                args.synergy.display()
            );
            Some(shaping)
        }
        Ok(LoadOutcome::Absent) => {
            println!(
                "synergy shaping: none ({} absent) — unshaped fitness",
                args.synergy.display()
            );
            None
        }
        Ok(LoadOutcome::Unusable(reason)) => {
            println!(
                "synergy shaping: none ({} unusable: {reason}) — unshaped fitness",
                args.synergy.display()
            );
            None
        }
        Err(never) => match never {},
    };

    let config = SearchConfig {
        seed: args.seed,
        generations: args.generations,
        population: args.population,
        games_per_opponent: args.budget,
        threads: args.threads,
        bands: args.bands,
        generation_offset,
        reachability_decks: REACHABILITY_DECKS,
    };
    println!(
        "decksearch: seed {} generations {} population {} budget {} (mirrored) opponents {} threads {}",
        config.seed,
        config.generations,
        config.population,
        config.games_per_opponent,
        suite.opponents().len(),
        config.threads,
    );

    let outcome = run_search(
        &config,
        &init,
        &registry,
        &snapshot,
        &suite,
        &reference,
        &players,
        &definitions,
        synergy.as_ref(),
    )?;

    // Export: archive.json + elites/<hash>.json.
    std::fs::create_dir_all(&args.out)
        .map_err(|error| format!("cannot create {}: {error}", args.out.display()))?;
    let elites_dir = args.out.join("elites");
    std::fs::create_dir_all(&elites_dir)
        .map_err(|error| format!("cannot create {}: {error}", elites_dir.display()))?;
    let export = archive_export(&outcome, &config);
    let mut json = serde_json::to_string_pretty(&export)
        .map_err(|error| format!("archive serialization failed: {error}"))?;
    json.push('\n');
    let archive_path = args.out.join("archive.json");
    std::fs::write(&archive_path, json)
        .map_err(|error| format!("cannot write {}: {error}", archive_path.display()))?;
    let mut elites = 0;
    for (hash, file) in elite_files(&outcome.archive) {
        let text = serde_json::to_string_pretty(&file)
            .map_err(|error| format!("elite serialization failed: {error}"))?;
        std::fs::write(elites_dir.join(format!("{hash}.json")), text + "\n")
            .map_err(|error| format!("cannot write elite {hash}: {error}"))?;
        elites += 1;
    }

    println!(
        "archive: {}/{} cells occupied (pace {}/{}, control {}/{}, curve {}/{}); {} evaluations, {} mutations skipped",
        outcome.spread.occupied_cells,
        outcome.spread.total_cells,
        outcome.spread.pace_bands_occupied,
        config.bands.0,
        outcome.spread.control_bands_occupied,
        config.bands.1,
        outcome.spread.curve_bands_occupied,
        config.bands.2,
        outcome.evaluations,
        outcome.mutations_skipped,
    );
    if let Some(reachable) = outcome.spread.reachable_cells {
        println!(
            "archive: {}/{} reachable cells occupied (reachability probe, {} decks; a lower bound)",
            outcome.spread.occupied_cells, reachable, REACHABILITY_DECKS,
        );
    }
    for (label, summary) in &outcome.strategies {
        println!(
            "  {:>10}: {} cell(s), best fitness {:.3}",
            label.as_str(),
            summary.cells,
            summary.best_fitness
        );
    }
    println!("archive: {}", archive_path.display());
    println!("elites: {} decklist(s) in {}", elites, elites_dir.display());
    Ok(())
}
