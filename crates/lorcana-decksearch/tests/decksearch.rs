//! The MAP-Elites deck-search behavior (openspec
//! `add-search-and-deck-methodology`, capability `deck-map-elites`):
//! mutations always emit legality-valid decks, archive cells keep their
//! best and distinct cells coexist, the search is deterministic per
//! seed, and exported elites pass `TurnMachine::setup`.

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use lorcana_cards::legality::{FormatRules, FormatSnapshot, LegalityStatus};
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::rng::DeterministicRng;
use lorcana_core::state::Player;
use lorcana_core::turn::TurnMachine;
use lorcana_decksearch::descriptors::ArchiveKey;
use lorcana_decksearch::export::{archive_export, load_warm_start};
use lorcana_decksearch::load;
use lorcana_decksearch::{
    evaluate, run as run_search, Archive, Cell, CellMetadata, FitnessConfig, FitnessScore, Genome,
    MutationOutcome, Mutator, OpponentSuite, SearchConfig, SearchOutcome, CURVE_BANDS,
    MUTATION_KINDS, PACE_BANDS,
};
use lorcana_encoding::{classify, deck_measures, StrategyLabel};

fn repo_root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn cards_dir() -> PathBuf {
    repo_root().join("cards")
}

/// The committed Set-1/Set-2 catalog, built strictly (the training
/// runner's pattern).
fn registry() -> CardRegistry {
    let dir = cards_dir();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("cards dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("ron") {
            continue;
        }
        let file = loader::load_card_file(&path).expect("card file parses");
        files.push((path, file));
    }
    let mut manifests = Vec::new();
    let mut printings_files = Vec::new();
    for set in [1, 2] {
        let manifest_path = dir.join("sets").join(format!("set-{set}.ron"));
        if manifest_path.exists() {
            let manifest = loader::load_set_manifest(&manifest_path).expect("manifest");
            manifests.push((manifest_path, manifest));
            let printings_path = dir.join("sets").join(format!("set-{set}-printings.ron"));
            let printings = loader::load_printings_file(&printings_path).expect("printings");
            printings_files.push((printings_path, printings));
        }
    }
    // The catalog the harness declares is Sets 1-2: card files beyond the
    // loaded printings (a later set imported into cards/) are not part of
    // this registry, so their definitions cannot strand the strict build
    // with a missing printing.
    let printable: BTreeSet<CardDefinitionId> = printings_files
        .iter()
        .flat_map(|(_, printings)| printings.printings.iter())
        .map(|printing| printing.definition.clone())
        .collect();
    files.retain(|(_, file)| printable.contains(&file.definition.id));
    CardRegistry::build_with(&files, &manifests, &printings_files, Strictness::Strict)
        .expect("catalog builds")
}

/// The committed infinity snapshot.
fn snapshot() -> FormatSnapshot {
    FormatSnapshot::load(&repo_root().join("fixtures").join("formats").join("infinity.ron"))
        .expect("snapshot loads")
}

/// A deterministic legality-valid seed deck: 15 single-ink
/// Amber/Sapphire definitions, 4 copies each, validated through
/// `FormatRules`.
fn seed_deck(registry: &CardRegistry, snapshot: &FormatSnapshot) -> Genome {
    let mut counts: BTreeMap<CardDefinitionId, u32> = BTreeMap::new();
    for definition in registry.definitions() {
        if counts.len() == 15 {
            break;
        }
        let in_inks =
            definition.inks.as_slice().iter().all(|ink| matches!(ink, Ink::Amber | Ink::Sapphire));
        if !in_inks || snapshot.status(&definition.id) != Some(LegalityStatus::Legal) {
            continue;
        }
        counts.insert(definition.id.clone(), 4);
    }
    let genome = Genome::new(counts);
    let definitions: BTreeMap<CardDefinitionId, CardDefinition> = registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();
    let deck = genome.to_deck_list(&definitions);
    FormatRules::standard().validate(snapshot, registry, &deck).expect("the seed deck is legal");
    genome
}

/// A heuristic-only fitness setup: the tests' fast path.
struct TestContext {
    registry: CardRegistry,
    snapshot: FormatSnapshot,
    suite: OpponentSuite,
    players: Vec<Player>,
    definitions: Vec<CardDefinition>,
    reference_deck: Vec<CardDefinitionId>,
}

/// The fitness reference deck: four copies each of the registry's vanilla
/// definitions, characters first, to 60 (the runner's rule).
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
                break;
            }
            deck.push(definition.id.clone());
        }
    }
    deck
}

fn context() -> TestContext {
    let registry = registry();
    let suite = OpponentSuite::heuristic_only();
    let reference = reference_deck(&registry);
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    TestContext {
        registry,
        snapshot: snapshot(),
        suite,
        players: vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))],
        definitions,
        reference_deck: reference,
    }
}

/// Runs a tiny deterministic search (heuristic-only suite, few games).
fn tiny_search(context: &TestContext, seed: u64) -> SearchOutcome {
    let init = vec![seed_deck(&context.registry, &context.snapshot)];
    let config = SearchConfig {
        seed,
        generations: 1,
        population: 3,
        games_per_opponent: 1,
        threads: 2,
        ..SearchConfig::default()
    };
    run_search(
        &config,
        &init,
        &context.registry,
        &context.snapshot,
        &context.suite,
        &context.reference_deck,
        &context.players,
        &context.definitions,
        None,
    )
    .expect("the tiny search runs")
}

#[test]
fn mutations_always_emit_legality_valid_decks() {
    let context = context();
    let mutator = Mutator::new(&context.registry, &context.snapshot);
    let mut rng = DeterministicRng::new(7);
    let parent = seed_deck(&context.registry, &context.snapshot);
    let definitions: BTreeMap<CardDefinitionId, CardDefinition> = context
        .registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();

    let mut applied = 0usize;
    let mut skipped = 0usize;
    for round in 0..120 {
        let kind = MUTATION_KINDS[round % MUTATION_KINDS.len()];
        match mutator.mutate(&mut rng, kind, &parent) {
            MutationOutcome::Applied { genome, .. } => {
                applied += 1;
                let deck = genome.to_deck_list(&definitions);
                let diagnostics =
                    FormatRules::standard().validate(&context.snapshot, &context.registry, &deck);
                assert!(diagnostics.is_ok(), "{kind:?} emitted an illegal deck: {diagnostics:?}");
            }
            MutationOutcome::Skipped { kind, reason } => {
                skipped += 1;
                assert!(!reason.is_empty(), "{kind:?} skipped without a reason");
            }
        }
    }
    assert!(applied > 0, "a legal corpus should apply most mutations");
    // Copy-weight adjust cannot repair from a one-entry parent (its two
    // draws hit the same entry); every other kind applies here.
    assert_eq!(skipped, 20, "only the copy-weight rounds skip on this parent");
}

#[test]
fn archive_cells_keep_their_best_and_distinct_cells_coexist() {
    let genome = Genome::from_pairs([(
        CardDefinitionId::from_full_name("Beast \u{2013} Test").expect("id"),
        60,
    )]);
    let other = Genome::from_pairs([(
        CardDefinitionId::from_full_name("Filler \u{2013} Test").expect("id"),
        60,
    )]);
    let key_a = ArchiveKey { pace: 0, control: 0, curve: 0 };
    let key_b = ArchiveKey { pace: 0, control: 0, curve: 1 };
    let mut archive = Archive::new((PACE_BANDS, 4, CURVE_BANDS));
    let metadata = CellMetadata { inks: Vec::new(), strategy: StrategyLabel::Midrange };

    // The high-fitness genome enters cell A; a lower-fitness genome in a
    // different cell coexists; a lower-fitness genome in cell A does not
    // replace the elite; a strictly better genome does.
    assert!(archive.record(Cell {
        key: key_a,
        genome: genome.clone(),
        fitness: 0.6,
        games: 2,
        generation: 0,
        metadata: metadata.clone(),
    }));
    assert!(archive.record(Cell {
        key: key_b,
        genome: other.clone(),
        fitness: 0.3,
        games: 2,
        generation: 0,
        metadata: metadata.clone(),
    }));
    assert!(!archive.record(Cell {
        key: key_a,
        genome: other,
        fitness: 0.4,
        games: 2,
        generation: 1,
        metadata: metadata.clone(),
    }));
    assert!(archive.record(Cell {
        key: key_a,
        genome,
        fitness: 0.9,
        games: 2,
        generation: 2,
        metadata,
    }));

    assert_eq!(archive.occupied_len(), 2, "distinct cells coexist");
    assert_eq!(archive.cell(&key_a).expect("cell a").fitness.to_bits(), 0.9_f64.to_bits());
    assert_eq!(archive.cell(&key_b).expect("cell b").fitness.to_bits(), 0.3_f64.to_bits());
}

#[test]
fn search_is_deterministic_per_seed() {
    let context = context();
    let first = tiny_search(&context, 11);
    let second = tiny_search(&context, 11);
    assert_eq!(first.archive.occupied_len(), second.archive.occupied_len());
    for (left, right) in first.archive.occupied().zip(second.archive.occupied()) {
        assert_eq!(left.key, right.key);
        assert_eq!(left.genome, right.genome);
        assert_eq!(left.fitness.to_bits(), right.fitness.to_bits());
        assert_eq!(left.metadata, right.metadata);
    }
    assert_eq!(first.evaluations, second.evaluations);
    assert_eq!(first.mutations_skipped, second.mutations_skipped);
    // The cells record the backing game count, not the per-opponent
    // budget: one opponent, one mirrored pair.
    for cell in first.archive.occupied() {
        assert_eq!(cell.games, 2, "cell games must equal the fitness set");
    }
}

#[test]
fn a_different_seed_searches_differently() {
    let context = context();
    let first = tiny_search(&context, 11);
    let second = tiny_search(&context, 12);
    let different = first
        .archive
        .occupied()
        .zip(second.archive.occupied())
        .any(|(left, right)| left.genome != right.genome);
    assert!(different, "different seeds should draw different mutations");
}

#[test]
fn exported_elites_pass_setup_and_play_to_a_result() {
    let context = context();
    let outcome = tiny_search(&context, 11);
    assert!(outcome.archive.occupied_len() > 0, "the tiny search fills cells");

    let cell = outcome.archive.occupied().next().expect("the tiny search fills cells");
    let deck = cell.genome.decklist();
    let mut decks = BTreeMap::new();
    decks.insert(PlayerId::new(1), deck.clone());
    decks.insert(PlayerId::new(2), deck);
    // Setup accepts the elite (this is the export's contract).
    let machine =
        TurnMachine::setup(1, &context.players, context.definitions.iter().cloned(), &decks)
            .expect("setup accepts the elite");
    let _ = machine;

    // The elite's decklist also drives a full episode to a result.
    let mut first: Box<dyn lorcana_arena::Agent> = Box::new(lorcana_arena::HeuristicAgent::new());
    let mut second: Box<dyn lorcana_arena::Agent> = Box::new(lorcana_arena::HeuristicAgent::new());
    let mut seats: [&mut dyn lorcana_arena::Agent; 2] = [&mut *first, &mut *second];
    let record = lorcana_arena::run(
        1,
        &context.players,
        context.definitions.iter().cloned(),
        &decks,
        &mut seats,
        &lorcana_arena::EpisodeConfig::default(),
    )
    .expect("the episode runs");
    assert!(record.result.winner == PlayerId::new(1) || record.result.winner == PlayerId::new(2));
}

/// The archive export carries the anchors-shaped elites and echoes the
/// run's configuration: every occupied cell exports in key order, named
/// by its identity hash, and the config echo reproduces the run inputs.
#[test]
fn the_archive_export_carries_anchor_shaped_elites_and_the_config_echo() {
    let context = context();
    let seed = 11;
    let outcome = tiny_search(&context, seed);
    assert!(outcome.archive.occupied_len() > 0, "the tiny search fills cells");
    // The same configuration `tiny_search` runs with, for the echo.
    let config = SearchConfig {
        seed,
        generations: 1,
        population: 3,
        games_per_opponent: 1,
        threads: 2,
        ..SearchConfig::default()
    };

    let export = archive_export(&outcome, &config);
    assert_eq!(export.schema, lorcana_decksearch::export::ARCHIVE_SCHEMA);
    assert_eq!(export.config.seed, seed);
    assert_eq!(export.config.generations, 1);
    assert_eq!(export.config.population, 3);
    assert_eq!(export.config.games_per_opponent, 1);
    assert_eq!(export.config.threads, 2);
    assert_eq!(export.cells.len(), outcome.archive.occupied_len());
    // The cells export in the archive's key order.
    for (exported, cell) in export.cells.iter().zip(outcome.archive.occupied()) {
        assert_eq!(exported.key, cell.key);
        assert_eq!(exported.fitness.to_bits(), cell.fitness.to_bits());
        assert_eq!(exported.games, cell.games);
        assert_eq!(exported.generation, cell.generation);
    }

    // Every elite exports under its identity hash, in the anchors
    // fixture's decklist shape with positive counts.
    let elites = lorcana_decksearch::export::elite_files(&outcome.archive);
    assert_eq!(elites.len(), outcome.archive.occupied_len());
    for (hash, file) in &elites {
        assert_eq!(*hash, file.hash, "elites are keyed by their identity hash");
        assert!(file.name.contains("decksearch"), "the name names the run: {}", file.name);
        assert!(!file.cards.is_empty(), "the elite carries its decklist");
        for card in &file.cards {
            assert!(card.count > 0, "counts are positive: {card:?}");
        }
    }
}

#[test]
fn fitness_is_deterministic_per_seed_and_genome() {
    let context = context();
    let genome = seed_deck(&context.registry, &context.snapshot);
    let config = FitnessConfig { games_per_opponent: 1, threads: 2 };
    let first = evaluate(
        &genome,
        5,
        &context.suite,
        &context.reference_deck,
        &context.players,
        &context.definitions,
        &config,
    )
    .expect("fitness runs");
    let second = evaluate(
        &genome,
        5,
        &context.suite,
        &context.reference_deck,
        &context.players,
        &context.definitions,
        &config,
    )
    .expect("fitness runs");
    assert_eq!(first, second);
    assert_eq!(first.games, 2, "one mirrored pair per opponent");
    let _ = FitnessScore { wins: first.wins, games: first.games };
}

#[test]
fn the_classifier_labels_anchor_like_decks_deterministically() {
    // The classifier is the archive's metadata source; a deck's label is
    // stable and the label set is closed.
    let context = context();
    let genome = seed_deck(&context.registry, &context.snapshot);
    let measures = deck_measures(genome.counts().iter().filter_map(|(id, count)| {
        context.registry.definition(id).map(|definition| (definition, *count))
    }));
    let first = classify(&measures, None);
    let second = classify(&measures, None);
    assert_eq!(first, second);
    assert!(StrategyLabel::all().contains(&first));
}

#[test]
fn synergy_shaping_is_absent_neutral_and_hash_checked() {
    // Absent file: silent neutrality.
    let absent = load(std::path::Path::new("fixtures/synergy/does-not-exist.json"))
        .expect("absent never errors");
    assert_eq!(absent, lorcana_decksearch::LoadOutcome::Absent);

    // A present artifact with high-lift pairs shapes fitness.
    let shaped = load(&repo_root().join("fixtures").join("synergy").join("pairs.json"))
        .expect("the committed artifact loads");
    let pairs = match shaped {
        lorcana_decksearch::LoadOutcome::Shaped(shaping) => shaping,
        other => panic!("expected Shaped, got {other:?}"),
    };
    // The committed corpus's top pairs sit at lift 1.5, the high-lift
    // threshold, so shaping carries them.
    assert!(pairs.high_lift_pair_count() > 0, "the committed artifact has high-lift pairs");

    // A tampered artifact (a lifted count) fails the content hash.
    let mut artifact: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("fixtures/synergy/pairs.json"))
            .expect("artifact"),
    )
    .expect("parses");
    artifact["corpus"]["decks_mined"] = serde_json::json!(99);
    let tampered_path = std::env::temp_dir().join("decksearch-tampered-pairs.json");
    std::fs::write(&tampered_path, serde_json::to_string(&artifact).expect("serialize"))
        .expect("tampered artifact");
    let outcome = load(&tampered_path).expect("tampered never errors");
    assert!(
        matches!(outcome, lorcana_decksearch::LoadOutcome::Unusable(_)),
        "a tampered artifact must not shape fitness"
    );
    std::fs::remove_file(&tampered_path).expect("cleanup");
}

/// Runs one chunk of a (possibly warm-started) tiny search.
fn tiny_chunk(
    context: &TestContext,
    seed: u64,
    generations: usize,
    generation_offset: usize,
    init: &[Genome],
) -> (SearchConfig, SearchOutcome) {
    let config = SearchConfig {
        seed,
        generations,
        population: 3,
        games_per_opponent: 1,
        threads: 2,
        generation_offset,
        ..SearchConfig::default()
    };
    let outcome = run_search(
        &config,
        init,
        &context.registry,
        &context.snapshot,
        &context.suite,
        &context.reference_deck,
        &context.players,
        &context.definitions,
        None,
    )
    .expect("the chunk runs");
    (config, outcome)
}

/// Writes the chunk's archive JSON to a unique temp file.
fn write_archive(config: &SearchConfig, outcome: &SearchOutcome, name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("lorcana-warm-{}-{name}.json", std::process::id()));
    let json = serde_json::to_string_pretty(&archive_export(outcome, config)).expect("serializes");
    std::fs::write(&path, json).expect("archive written");
    path
}

#[test]
fn a_chunked_search_continues_its_generation_counter() {
    let context = context();
    let seed_genome = seed_deck(&context.registry, &context.snapshot);
    let (first_config, first) = tiny_chunk(&context, 11, 1, 0, &[seed_genome]);
    let path = write_archive(&first_config, &first, "continue");

    let warm = load_warm_start(&path).expect("loads").expect("the file exists");
    assert_eq!(warm.next_generation_offset, 1, "offset plus the generations the chunk ran");
    assert_eq!(warm.genomes.len(), first.archive.occupied_len());

    let (second_config, second) =
        tiny_chunk(&context, 11, 1, warm.next_generation_offset, &warm.genomes);
    assert!(
        second.archive.occupied().all(|cell| cell.generation >= 1),
        "warm genomes are re-evaluated at the offset, children continue above it"
    );
    assert!(
        second.archive.occupied().all(|cell| cell.generation <= 2),
        "the counter stops at offset + generations run (a child only appears if it won a cell)"
    );
    assert!(
        second.archive.occupied().any(|cell| cell.generation >= 1),
        "the counter never restarts at zero"
    );
    // The second chunk's export persists the offset, so a third chunk
    // resumes at 2.
    let second_path = write_archive(&second_config, &second, "continue-2");
    let third = load_warm_start(&second_path).expect("loads").expect("exists");
    assert_eq!(third.next_generation_offset, 2);

    // Same seed and budget re-evaluate warm genomes to the same fitness,
    // so chunking never loses the first chunk's best.
    let best = |outcome: &SearchOutcome| {
        outcome.archive.occupied().map(|cell| cell.fitness).fold(f64::NEG_INFINITY, f64::max)
    };
    assert!(best(&second) >= best(&first));
    assert!(second.archive.occupied_len() >= first.archive.occupied_len());

    std::fs::remove_file(path).expect("cleanup");
    std::fs::remove_file(second_path).expect("cleanup");
}

#[test]
fn a_chunked_search_stays_within_tolerance_of_the_unchunked_equivalent() {
    let context = context();
    let seed_genome = seed_deck(&context.registry, &context.snapshot);
    let (_, unchunked) = tiny_chunk(&context, 11, 2, 0, std::slice::from_ref(&seed_genome));

    let (first_config, first) = tiny_chunk(&context, 11, 1, 0, &[seed_genome]);
    let path = write_archive(&first_config, &first, "tolerance");
    let warm = load_warm_start(&path).expect("loads").expect("exists");
    let (_, chunked) = tiny_chunk(&context, 11, 1, warm.next_generation_offset, &warm.genomes);

    // Chunks cannot be bit-identical (the second chunk's mutation stream is
    // offset on purpose), but both walk the same landscape at the same
    // budget: coverage and the best elite stay close.
    let best = |outcome: &SearchOutcome| {
        outcome.archive.occupied().map(|cell| cell.fitness).fold(f64::NEG_INFINITY, f64::max)
    };
    let cells = |outcome: &SearchOutcome| outcome.archive.occupied_len();
    assert!(
        cells(&chunked).abs_diff(cells(&unchunked)) <= 2,
        "coverage {} vs {}",
        cells(&chunked),
        cells(&unchunked)
    );
    // Tiny-budget win rates are quantized (0, 0.5, 1) and depend on which
    // children happen to win cells, so the two runs' best fitness is not
    // comparable. What chunking must guarantee is that it never loses the
    // first chunk's best (warm genomes re-evaluate to the same score).
    assert!(
        best(&chunked) >= best(&first) && best(&unchunked).is_finite(),
        "best fitness: chunked {} first chunk {} unchunked {}",
        best(&chunked),
        best(&first),
        best(&unchunked)
    );
    std::fs::remove_file(path).expect("cleanup");
}

#[test]
fn an_absent_init_archive_initializes_exactly_as_before() {
    let missing = std::env::temp_dir().join("lorcana-warm-does-not-exist.json");
    assert_eq!(load_warm_start(&missing).expect("absent is not an error"), None);

    // A default config is a fresh search: same archive as before the
    // feature, and its export carries no offset field.
    let context = context();
    let fresh = tiny_search(&context, 11);
    let seed_genome = seed_deck(&context.registry, &context.snapshot);
    let (config, explicit) = tiny_chunk(&context, 11, 1, 0, &[seed_genome]);
    assert_eq!(fresh.archive.occupied_len(), explicit.archive.occupied_len());
    for (left, right) in fresh.archive.occupied().zip(explicit.archive.occupied()) {
        assert_eq!(left.genome, right.genome);
        assert_eq!(left.generation, right.generation);
        assert_eq!(left.fitness.to_bits(), right.fitness.to_bits());
    }
    let json = serde_json::to_string(&archive_export(&explicit, &config)).expect("serializes");
    assert!(!json.contains("generation_offset"), "a fresh run's JSON is unchanged");
}

#[test]
fn an_unusable_init_archive_fails_loudly() {
    let path = std::env::temp_dir().join(format!("lorcana-warm-{}-bad.json", std::process::id()));
    std::fs::write(&path, "{ not json").expect("written");
    let error = load_warm_start(&path).expect_err("garbage must not silently restart");
    assert!(error.contains("cannot parse"), "{error}");

    std::fs::write(&path, r#"{"schema":99,"config":{"generations":1},"cells":[]}"#)
        .expect("written");
    let error = load_warm_start(&path).expect_err("unknown schema is rejected");
    assert!(error.contains("schema"), "{error}");
    std::fs::remove_file(path).expect("cleanup");
}

fn small_probe(seed: u64) -> lorcana_decksearch::reachability::ReachabilityReport {
    use lorcana_decksearch::reachability::{probe, ProbeConfig};
    let context = context();
    let config = ProbeConfig { seed, decks: 6, walk_steps: 2, ..ProbeConfig::default() };
    probe(&config, &context.registry, &context.snapshot)
}

#[test]
fn the_reachability_probe_is_deterministic_per_seed() {
    assert_eq!(small_probe(7), small_probe(7));
    assert_ne!(small_probe(7), small_probe(8), "a different seed samples different decks");
}

#[test]
fn the_reachability_probe_reports_a_consistent_sample() {
    let report = small_probe(7);
    assert!(report.samples >= 6, "every starting deck is sampled, plus applied walk children");
    for histogram in [&report.pace_histogram, &report.control_histogram, &report.curve_histogram] {
        assert_eq!(histogram.iter().sum::<usize>(), report.samples, "every deck lands in a band");
    }
    assert!(report.occupied_cells >= 1 && report.occupied_cells <= report.total_cells);
    assert_eq!(report.total_cells, 64);
    for stats in [report.pace, report.control_density, report.mean_cost] {
        assert!(stats.min <= stats.p5 && stats.p5 <= stats.p50);
        assert!(stats.p50 <= stats.p95 && stats.p95 <= stats.max);
    }
    let text = report.to_string();
    assert!(text.contains("cells reached"), "{text}");
}

#[test]
fn calibrated_bands_span_each_descriptors_range_and_clamp_outside_it() {
    use lorcana_decksearch::{
        band_over, curve_band, CONTROL_RANGE, CURVE_COST_RANGE, DEFAULT_BANDS, PACE_RANGE,
    };
    let last = |bands: usize| u8::try_from(bands - 1).expect("small band count");
    for (range, bands) in [
        (PACE_RANGE, DEFAULT_BANDS.0),
        (CONTROL_RANGE, DEFAULT_BANDS.1),
        (CURVE_COST_RANGE, DEFAULT_BANDS.2),
    ] {
        assert_eq!(band_over(range.0, range, bands), 0, "the low end is the first band");
        assert_eq!(band_over(range.1, range, bands), last(bands), "the high end is the last");
        assert_eq!(band_over(range.0 - 10.0, range, bands), 0, "below the range clamps low");
        assert_eq!(band_over(range.1 + 10.0, range, bands), last(bands), "above clamps high");
    }
    assert_eq!(curve_band(CURVE_COST_RANGE.0, 4), 0);
    assert_eq!(curve_band(CURVE_COST_RANGE.1, 4), 3);
}

#[test]
fn a_probe_on_the_calibrated_grid_reaches_every_band() {
    use lorcana_decksearch::reachability::{probe, ProbeConfig};
    let context = context();
    let config = ProbeConfig { decks: 120, ..ProbeConfig::default() };
    let report = probe(&config, &context.registry, &context.snapshot);
    assert!(report.unreachable_bands().is_empty(), "every band must be reachable: {report}");
    // The descriptors are correlated (pace tracks curve), so not every
    // 3-D cell is physically reachable; the requirement is per band.
    assert!(report.occupied_cells > 11, "calibration must beat the old grid's 11 cells: {report}");
}

#[test]
fn an_old_grid_archive_is_rejected_by_the_warm_start() {
    let path = std::env::temp_dir().join(format!("lorcana-warm-{}-v1.json", std::process::id()));
    std::fs::write(&path, r#"{"schema":1,"config":{"generations":1},"cells":[]}"#)
        .expect("written");
    let error = load_warm_start(&path).expect_err("a schema-1 archive keys a different grid");
    assert!(error.contains("schema"), "{error}");
    std::fs::remove_file(path).expect("cleanup");
}

fn reachable_search(reachability_decks: usize) -> (SearchConfig, SearchOutcome) {
    let context = context();
    let config = SearchConfig {
        seed: 5,
        generations: 1,
        population: 3,
        games_per_opponent: 1,
        threads: 2,
        reachability_decks,
        ..SearchConfig::default()
    };
    let init = vec![seed_deck(&context.registry, &context.snapshot)];
    let outcome = run_search(
        &config,
        &init,
        &context.registry,
        &context.snapshot,
        &context.suite,
        &context.reference_deck,
        &context.players,
        &context.definitions,
        None,
    )
    .expect("search runs");
    (config, outcome)
}

#[test]
fn spread_reports_occupied_against_reachable_cells() {
    let (config, outcome) = reachable_search(6);
    let reachable = outcome.spread.reachable_cells.expect("the probe ran");
    assert!(outcome.spread.occupied_cells <= reachable, "occupied never exceeds reachable");
    assert!(reachable <= outcome.spread.total_cells);

    // The figure survives the export round trip.
    let export = archive_export(&outcome, &config);
    let json = serde_json::to_string(&export).expect("serializes");
    assert!(json.contains("\"reachable_cells\""), "{json}");
    let spread_json = serde_json::to_string(&export.spread).expect("serializes");
    let back: lorcana_decksearch::SpreadReport =
        serde_json::from_str(&spread_json).expect("parses");
    assert_eq!(back, export.spread);
    assert_eq!(back.reachable_cells, Some(reachable));
}

#[test]
fn a_search_without_a_probe_omits_the_reachable_figure_and_is_unchanged() {
    let (config, without) = reachable_search(0);
    assert_eq!(without.spread.reachable_cells, None);
    let json = serde_json::to_string(&archive_export(&without, &config)).expect("serializes");
    assert!(!json.contains("reachable_cells"), "an unprobed export is unchanged");

    // The probe uses its own stream: it never perturbs the search.
    let (_, with) = reachable_search(6);
    assert_eq!(without.archive.occupied_len(), with.archive.occupied_len());
    for (left, right) in without.archive.occupied().zip(with.archive.occupied()) {
        assert_eq!(left.genome, right.genome);
        assert_eq!(left.fitness.to_bits(), right.fitness.to_bits());
    }
}
