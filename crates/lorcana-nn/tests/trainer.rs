//! PPO-loop behavior: checkpoint/resume trajectory reproduction, weight
//! sync determinism, and shape-correct minibatching under variable action
//! counts (openspec `add-rl-training-loop`, capability `rl-training`).

#![expect(clippy::expect_used, reason = "test fixtures unwrap setup values")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use burn::prelude::*;

use burn::rl::Environment as _;
use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::{CardTable, PlayPolicyConfig, PolicyDriver, PpoConfig, PpoTrainer};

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

    assert_eq!(continued.policy_loss, replayed.policy_loss, "policy loss must reproduce");
    assert_eq!(continued.value_loss, replayed.value_loss, "value loss must reproduce");
    assert_eq!(continued.entropy, replayed.entropy, "entropy must reproduce");
}

#[test]
fn weight_sync_changes_behavior_and_stays_deterministic_per_seed() {
    let (players, definitions, decks) = episode_inputs();
    let config = test_config(202);
    let mut trainer = new_trainer(config.clone());

    let (_, policy_before, table, encoder) = trainer_parts();
    let driver_before = PolicyDriver::new(policy_before, table, &Device::flex());

    trainer.train_iteration(&players, &definitions, &decks).expect("training iteration");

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
    let mut diverged = 0usize;
    let mut total = 0usize;
    for step in 0..12 {
        let before = driver_before.decide(&encoder, &observation, step, 9, false);
        let after = trainer.driver.decide(&encoder, &observation, step, 9, false);
        let again = trainer.driver.decide(&encoder, &observation, step, 9, false);
        assert_eq!(after.index, again.index, "sampling must be deterministic per seed");
        diverged += usize::from(before.index != after.index);
        total += 1;
        if observation.legal.len() <= 1 {
            break;
        }
    }
    assert_eq!(total, 12);
    // With a freshly initialized policy vs one PPO iteration, some
    // sampled actions must differ.
    assert!(diverged > 0, "weight sync changed no decision in {total}");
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
