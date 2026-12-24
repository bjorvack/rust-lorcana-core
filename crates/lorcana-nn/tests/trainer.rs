//! PPO-loop behavior: checkpoint/resume trajectory reproduction, weight
//! sync determinism, the SPRT promotion gate, the entropy-band halt, and
//! shape-correct minibatching under variable action counts (openspec
//! `add-rl-training-loop` and `harden-training-loop`, capability
//! `rl-training`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use burn::prelude::*;

use burn::rl::Environment as _;
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::trainer::{IncumbentBaseline, PromotionVerdict, TrainingError};
use lorcana_nn::{CardTable, PlayPolicyConfig, PolicyDriver, PpoConfig, PpoTrainer, RunCursor};

fn cards_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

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

/// The committed vocabulary plus the model, table, and encoder built for
/// it.
fn trainer_parts() -> (CardVocabulary, lorcana_nn::PlayPolicy, CardTable, Encoder) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("vocab")
        .join("card-vocab.ron");
    let text = std::fs::read_to_string(&path).expect("vocab fixture exists");
    let vocabulary: CardVocabulary = ron::from_str(&text).expect("vocab parses");
    vocabulary.verify().expect("committed vocabulary verifies");

    let registry = registry();
    let definitions: BTreeMap<CardDefinitionId, CardDefinition> = registry
        .definitions()
        .map(|definition| (definition.id.clone(), definition.clone()))
        .collect();
    let encoder = Encoder::new(vocabulary.clone(), &definitions).expect("encoder builds");
    let table = CardTable::new(&vocabulary, &encoder_card_map(&encoder, &definitions));
    let policy = PlayPolicyConfig::from_table(&table).init(&Device::autodiff(Device::flex()));
    (vocabulary, policy, table, encoder)
}

fn encoder_card_map(
    encoder: &Encoder,
    definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
) -> BTreeMap<CardDefinitionId, lorcana_encoding::CardFeatures> {
    definitions
        .keys()
        .map(|id| (id.clone(), encoder.card_features(id).expect("registered").clone()))
        .collect()
}

/// The decks: sixty cards of the first fifteen definitions.
fn episode_inputs() -> (Vec<Player>, Vec<CardDefinition>, BTreeMap<PlayerId, Vec<CardDefinitionId>>)
{
    let registry = registry();
    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    (players, definitions, decks)
}

fn new_trainer(config: PpoConfig) -> PpoTrainer {
    let (_, policy, table, encoder) = trainer_parts();
    PpoTrainer::new(config, policy, table, encoder, &Device::autodiff(Device::flex()))
        .expect("trainer builds")
}

/// A tiny-but-complete profile: enough episodes to fill several
/// minibatches, small enough to run in seconds.
fn test_config(seed: u64) -> PpoConfig {
    PpoConfig {
        epochs: 1,
        minibatch_size: 8,
        episodes_per_iteration: 2,
        workers: 1,
        ..PpoConfig::smoke(seed)
    }
}

#[test]
fn a_resumed_run_continues_its_trajectory() {
    let (players, definitions, decks) = episode_inputs();
    let config = test_config(101);

    let mut trainer = new_trainer(config.clone());
    trainer.train_iteration(&players, &definitions, &decks).expect("warm-up iteration");
    trainer.checkpoint(std::path::Path::new("/tmp/lorcana-ppo-resume")).expect("checkpoint");
    let continued =
        trainer.train_iteration(&players, &definitions, &decks).expect("continued iteration");

    // A fresh trainer restores the checkpoint and runs the same next
    // iteration; the trajectory (losses) must match exactly. The cursor
    // sits at the checkpoint's iteration, one behind the run that
    // continued past it.
    let mut resumed = new_trainer(config.clone());
    resumed.resume(std::path::Path::new("/tmp/lorcana-ppo-resume")).expect("resume");
    assert_eq!(resumed.iteration, 1);
    let replayed =
        resumed.train_iteration(&players, &definitions, &decks).expect("replayed iteration");

    assert_eq!(
        continued.policy_loss.to_bits(),
        replayed.policy_loss.to_bits(),
        "policy loss must reproduce"
    );
    assert_eq!(
        continued.value_loss.to_bits(),
        replayed.value_loss.to_bits(),
        "value loss must reproduce"
    );
    assert_eq!(continued.entropy.to_bits(), replayed.entropy.to_bits(), "entropy must reproduce");
}

/// One PPO iteration must move the policy's decision distribution, and
/// sampling must stay deterministic per seed.
///
/// Root cause of the flake this test replaces (design D4 of the
/// `harden-training-loop` change; design note 15 of
/// `add-rl-training-loop`): the "before" side was a *second* fresh
/// `init()` call, so the assertion "one PPO iteration changes a sampled
/// decision" depended on Flex's per-process init draw — a lucky draw
/// sampled identical indices and the test failed roughly once in a
/// while. The engine was never implicated. The test now compares the
/// trainer's *own* pre-iteration weights against its post-iteration
/// weights and asserts the distribution moved: either the sampled choice
/// differs or the same choice's log-probability does. One Adam step at
/// the profile's learning rate moves weights by ~lr, far above the f32
/// noise floor, so the init draw no longer reaches the property under
/// test (resume reproducibility, which the determinism half still pins).
#[test]
fn weight_sync_changes_behavior_and_stays_deterministic_per_seed() {
    let (players, definitions, decks) = episode_inputs();
    let config = test_config(202);
    let mut trainer = new_trainer(config.clone());

    // The trainer's own starting weights: the exact init draw training
    // began from, not a second random one.
    let driver_before = PolicyDriver::new(
        trainer.driver.policy().clone(),
        trainer.driver.table().clone(),
        &Device::flex(),
    );

    trainer.train_iteration(&players, &definitions, &decks).expect("training iteration");

    // The encoder both drivers encode observations with.
    let (_, _, _, encoder) = trainer_parts();

    // The same seed drives the same sampled sequence on the same weights
    // (determinism), and the updated weights changed the distribution
    // (the sync had an effect).
    let environment = lorcana_nn::EpisodeEnvironment::new(
        7,
        &players,
        definitions,
        &decks,
        &lorcana_arena::EpisodeConfig::default(),
    )
    .expect("setup");
    let observation = environment.state();
    let mut moved = 0usize;
    let mut total = 0usize;
    for step in 0..12 {
        let before = driver_before.decide(&encoder, &observation, step, 9, false);
        let after = trainer.driver.decide(&encoder, &observation, step, 9, false);
        let again = trainer.driver.decide(&encoder, &observation, step, 9, false);
        assert_eq!(after.index, again.index, "sampling must be deterministic per seed");
        // The update moved the distribution: either the sampled choice
        // differs, or the same choice's log-probability does.
        moved += usize::from(
            before.index != after.index || (before.log_prob - after.log_prob).abs() > 1.0e-6,
        );
        total += 1;
        if observation.legal.len() <= 1 {
            break;
        }
    }
    assert_eq!(total, 12);
    assert!(moved > 0, "one PPO iteration moved no decision distribution in {total}");
}

#[test]
fn minibatching_survives_variable_action_counts() {
    let (players, definitions, decks) = episode_inputs();
    let config = test_config(303);
    let mut trainer = new_trainer(config);
    let metrics =
        trainer.train_iteration(&players, &definitions, &decks).expect("training iteration");
    assert!(metrics.policy_loss.is_finite(), "{metrics:?}");
    assert!(metrics.value_loss.is_finite(), "{metrics:?}");
    assert!(metrics.entropy.is_finite(), "{metrics:?}");
    assert!(metrics.approximate_kl.abs() < 10.0, "KL exploded: {metrics:?}");
}

#[test]
fn kl_early_stop_aborts_the_remaining_minibatches() {
    let (players, definitions, decks) = episode_inputs();
    // Any real KL exceeds −1, so the first minibatch must abort the
    // update deterministically (0.0 would depend on the first shuffled
    // transition's advantage sign, which varies with the init draw).
    let config = PpoConfig { epochs: 2, target_kl: Some(-1.0), ..test_config(404) };
    let mut trainer = new_trainer(config);
    let metrics =
        trainer.train_iteration(&players, &definitions, &decks).expect("training iteration");
    assert_eq!(metrics.minibatches, 1, "the guardrail must stop after one minibatch");
    assert!(metrics.policy_loss.is_finite(), "{metrics:?}");
}

#[test]
fn kl_target_none_applies_every_planned_minibatch() {
    let (players, definitions, decks) = episode_inputs();
    // One trainer, two epochs: the planned count is exactly twice the
    // per-epoch chunk count over the collected buffer. (Two fresh
    // trainers would NOT share a buffer — the init draw differs per
    // init() call.)
    let config = PpoConfig { epochs: 2, target_kl: None, ..test_config(505) };
    let mut trainer = new_trainer(config);
    let metrics = trainer.train_iteration(&players, &definitions, &decks).expect("two epochs");
    let per_epoch = trainer.last_transitions().len().div_ceil(trainer.config.minibatch_size);
    assert!(per_epoch > 1, "the profile must plan several minibatches");
    assert_eq!(metrics.minibatches, 2 * per_epoch, "no early-stop may drop work");
}

/// Writes one real checkpoint into `dir` to serve as a pool snapshot.
fn seed_pool(dir: &std::path::Path) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("pool dir");
    let (_, policy, table, encoder) = trainer_parts();
    let seeder = PpoTrainer::new(
        PpoConfig::smoke(909),
        policy,
        table,
        encoder,
        &Device::autodiff(Device::flex()),
    )
    .expect("seeder builds");
    seeder.checkpoint(dir).expect("pool snapshot written");
}

#[test]
fn pool_opponent_episodes_buffer_only_learner_seat_transitions() {
    let (players, definitions, decks) = episode_inputs();
    let pool = std::env::temp_dir().join("lorcana-opponent-pool");
    seed_pool(&pool);

    // Probability 1.0: every episode seats the snapshot policy, so no
    // non-learner transition may reach the buffer.
    let config =
        PpoConfig { opponent_pool: Some(pool), snapshot_probability: 1.0, ..test_config(910) };
    let mut trainer = new_trainer(config);
    let metrics = trainer.train_iteration(&players, &definitions, &decks).expect("pool iteration");
    assert!(metrics.policy_loss.is_finite(), "{metrics:?}");
    let transitions = trainer.last_transitions();
    assert!(!transitions.is_empty(), "the learner still acts");
    assert!(
        transitions
            .iter()
            .all(|t| t.actor == PlayerId::new(1) && t.decision.player == PlayerId::new(1)),
        "the opponent seat's transitions must never train the policy"
    );
}

#[test]
fn an_empty_pool_degrades_to_mirror() {
    let (players, definitions, decks) = episode_inputs();
    let pool = std::env::temp_dir().join("lorcana-opponent-pool-empty");
    let _ = std::fs::remove_dir_all(&pool);
    std::fs::create_dir_all(&pool).expect("empty pool dir");

    let config =
        PpoConfig { opponent_pool: Some(pool), snapshot_probability: 1.0, ..test_config(911) };
    let mut trainer = new_trainer(config);
    trainer.train_iteration(&players, &definitions, &decks).expect("mirror iteration");
    assert!(
        trainer.last_transitions().iter().any(|t| t.actor == PlayerId::new(2)),
        "an empty pool must behave exactly like mirror self-play"
    );
}

#[test]
fn a_malformed_snapshot_degrades_to_mirror() {
    let (players, definitions, decks) = episode_inputs();
    let pool = std::env::temp_dir().join("lorcana-opponent-pool-broken");
    let _ = std::fs::remove_dir_all(&pool);
    std::fs::create_dir_all(&pool).expect("pool dir");
    std::fs::write(pool.join("model.bpk"), "not a burnpack artifact").expect("garbage snapshot");

    let config =
        PpoConfig { opponent_pool: Some(pool), snapshot_probability: 1.0, ..test_config(912) };
    let mut trainer = new_trainer(config);
    let metrics =
        trainer.train_iteration(&players, &definitions, &decks).expect("fallback iteration");
    assert!(metrics.policy_loss.is_finite(), "{metrics:?}");
    assert!(
        trainer.last_transitions().iter().any(|t| t.actor == PlayerId::new(2)),
        "a malformed snapshot must fall back to mirror, never crash the worker"
    );
}

/// The incumbent baseline the gate tests share: 50% over 200 games, so
/// the H0/H1 pair is exactly the SPRT's default constants (elo0 = 0,
/// elo1 = +25) with the hand-computed per-game LLRs.
const GATE_BASELINE: IncumbentBaseline = IncumbentBaseline { rate: 0.5, games: 200 };

#[test]
fn a_decisively_better_challenger_promotes_through_accumulation() {
    let mut trainer = new_trainer(test_config(601));

    // A challenger at 60/40 over the incumbent's 50%: each evaluation
    // contributes 60·0.0693692 − 40·0.0745424 ≈ +1.180 to the LLR, so
    // the window holds twice and crosses the H1 bound (+2.944) on the
    // third.
    assert_eq!(
        trainer.promotion_verdict(Some(GATE_BASELINE), 60, 40),
        PromotionVerdict::Hold,
        "one evaluation cannot prove +25 Elo"
    );
    assert_eq!(trainer.promotion_window().len(), 100);
    assert_eq!(trainer.promotion_verdict(Some(GATE_BASELINE), 60, 40), PromotionVerdict::Hold);
    assert_eq!(
        trainer.promotion_verdict(Some(GATE_BASELINE), 60, 40),
        PromotionVerdict::Promote,
        "the accumulated window decides H1"
    );
    // The promotion starts the next window empty: the promoted
    // evaluation's games established the new incumbent's floor.
    assert_eq!(trainer.promotion_window(), []);
}

#[test]
fn a_flat_challenger_never_promotes_and_h0_resets_the_window() {
    let mut trainer = new_trainer(test_config(602));

    // A challenger at exactly the incumbent's rate: 50/50 evaluations
    // drift the LLR down (each loses −0.26 against the +25 Elo H1) until
    // the H0 bound, and no evaluation may ever promote.
    let mut rejects = 0usize;
    for eval in 0..20 {
        let verdict = trainer.promotion_verdict(Some(GATE_BASELINE), 50, 50);
        assert_ne!(verdict, PromotionVerdict::Promote, "a flat challenger promoted at {eval}");
        if verdict == PromotionVerdict::Reject {
            rejects += 1;
            assert!(trainer.promotion_window().is_empty(), "a decided H0 resets the window");
        }
    }
    assert!(rejects > 0, "the flat sequence must reach the H0 bound within 20 evaluations");
}

#[test]
fn the_first_evaluation_always_promotes() {
    let mut trainer = new_trainer(test_config(603));

    // No incumbent: even a winless evaluation promotes — the run's first
    // measurement is the floor every later challenger must beat.
    assert_eq!(trainer.promotion_verdict(None, 0, 200), PromotionVerdict::Promote);
    assert_eq!(trainer.promotion_window(), []);
}

#[test]
fn the_promotion_window_survives_a_resume() {
    let mut trainer = new_trainer(test_config(604));
    assert_eq!(trainer.promotion_verdict(Some(GATE_BASELINE), 60, 40), PromotionVerdict::Hold);
    let dir = std::env::temp_dir().join("lorcana-promotion-window-resume");
    let _ = std::fs::remove_dir_all(&dir);
    trainer.checkpoint(&dir).expect("checkpoint");

    let mut resumed = new_trainer(test_config(604));
    resumed.resume(&dir).expect("resume");
    assert_eq!(resumed.promotion_window().len(), 100, "the window persisted");
    assert_eq!(resumed.iteration, 0);

    // The continued window decides exactly when an unbroken run would:
    // the second evaluation holds, the third crosses the H1 bound.
    assert_eq!(resumed.promotion_verdict(Some(GATE_BASELINE), 60, 40), PromotionVerdict::Hold);
    assert_eq!(resumed.promotion_verdict(Some(GATE_BASELINE), 60, 40), PromotionVerdict::Promote);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pre_gate_cursor_without_a_window_still_loads() {
    // Checkpoints written before the promotion gate existed carry no
    // `promotion_window` field; serde's default keeps them loadable.
    let text =
        r#"RunCursor(iteration: 7, seed: 9, feature_schema_version: 1, vocab_sha256: "abc")"#;
    let cursor: RunCursor = ron::from_str(text).expect("a pre-gate checkpoint parses");
    assert_eq!(cursor.iteration, 7);
    assert!(cursor.promotion_window.is_empty(), "the window defaults to empty");
}

#[test]
fn a_sub_floor_entropy_halts_loudly_and_the_cursor_stays_pre_halt() {
    let (players, definitions, decks) = episode_inputs();
    // A floor no real entropy can reach: the halt path under test is
    // deterministically sub-floor on any init draw.
    let halt_config = PpoConfig { entropy_floor: Some(100.0), ..test_config(701) };
    // The warm-up runs without a floor so iteration 0 completes and the
    // checkpoint on disk is a completed-iteration state — exactly the
    // pre-halt state a real run holds when the halt fires (the runner
    // only checkpoints completed iterations).
    let mut trainer = new_trainer(PpoConfig { entropy_floor: None, ..test_config(701) });
    trainer.train_iteration(&players, &definitions, &decks).expect("warm-up iteration");
    let dir = std::env::temp_dir().join("lorcana-entropy-halt");
    let _ = std::fs::remove_dir_all(&dir);
    trainer.checkpoint(&dir).expect("pre-halt checkpoint");

    // The next iteration halts loudly, naming the iteration and values.
    trainer.config.entropy_floor = Some(100.0);
    let error = trainer
        .train_iteration(&players, &definitions, &decks)
        .expect_err("a sub-floor entropy halts the run");
    let message = error.to_string();
    let TrainingError::EntropyFloor { iteration, entropy, floor } = &error else {
        panic!("the halt is an entropy-floor error: {error:?}");
    };
    assert_eq!(*iteration, 2, "the diagnostic names the offending iteration");
    assert_eq!(floor.to_bits(), 100.0_f32.to_bits());
    assert!(*entropy < *floor);
    assert!(message.contains("iteration 2"), "{message}");
    assert!(message.contains("resume"), "{message}");
    // The halt fired before the cursor advanced: the on-disk checkpoint
    // stays the resume point.
    assert_eq!(trainer.iteration, 1);

    // Resuming the pre-halt checkpoint replays the offending iteration
    // and halts at the same entropy — the halt is a deterministic
    // function of the run's trajectory.
    let mut resumed = new_trainer(halt_config);
    resumed.resume(&dir).expect("resume");
    assert_eq!(resumed.iteration, 1);
    let replayed =
        resumed.train_iteration(&players, &definitions, &decks).expect_err("the halt replays");
    let TrainingError::EntropyFloor { entropy: replayed_entropy, .. } = replayed else {
        panic!("the replayed halt is an entropy-floor error: {replayed:?}");
    };
    assert_eq!(
        entropy.to_bits(),
        replayed_entropy.to_bits(),
        "the halt reproduces from the pre-halt checkpoint"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_healthy_iteration_never_trips_the_default_floor() {
    let (players, definitions, decks) = episode_inputs();
    // The default profile's floor rides in through `smoke`: a healthy
    // iteration on the pinned seed must clear it.
    let mut trainer = new_trainer(test_config(702));
    let metrics = trainer.train_iteration(&players, &definitions, &decks).expect("no floor trip");
    assert!(
        metrics.entropy >= 0.25,
        "the profile's entropy {:.3} must sit in the healthy band",
        metrics.entropy
    );
}

#[test]
fn a_resumed_run_reports_its_true_position() {
    let (players, definitions, decks) = episode_inputs();
    let config = test_config(703);
    let mut trainer = new_trainer(config.clone());
    trainer.train_iteration(&players, &definitions, &decks).expect("warm-up iteration");
    trainer.checkpoint(std::path::Path::new("/tmp/lorcana-resumed-position")).expect("checkpoint");

    // The runner seeds its loop counter from the trainer's cursor
    // (design D3), so the first progress report after a resume names a
    // position past the restored iteration.
    let cursor_iteration = trainer.iteration;
    let mut resumed = new_trainer(config);
    resumed.resume(std::path::Path::new("/tmp/lorcana-resumed-position")).expect("resume");
    assert_eq!(resumed.iteration, cursor_iteration);
    resumed.train_iteration(&players, &definitions, &decks).expect("continued iteration");
    assert!(
        resumed.iteration > cursor_iteration,
        "the first report after the resume names {} > the cursor's {}",
        resumed.iteration,
        cursor_iteration
    );
}
