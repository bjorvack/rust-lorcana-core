//! The daytime training runner: courteous by default. Two workers, wall-
//! clock cap, frequent checkpoints with gate evaluations — designed to run
//! under `taskpolicy -b` alongside active development and to resume from
//! its checkpoint after any interruption.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use burn::prelude::*;

use lorcana_cards::registry::Strictness;
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
use lorcana_nn::catalog::{load_catalog, LoadedCatalog};
use lorcana_nn::eval::{evaluate, resolve_anchors, BestTracker, EvalConfig, EvalReport};
use lorcana_nn::trainer::{IncumbentBaseline, PpoTrainer, PromotionVerdict};
use lorcana_nn::{CardTable, PlayPolicyConfig, PolicyDriver, PpoConfig};

/// The per-seat training inputs one run needs.
type Setup =
    (PpoTrainer, Vec<Player>, Vec<CardDefinition>, BTreeMap<PlayerId, Vec<CardDefinitionId>>);

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(2);
    }
}

struct Args {
    iterations: usize,
    checkpoint_every: usize,
    workers: usize,
    seed: u64,
    max_minutes: Option<u64>,
    eval_games: usize,
    out: PathBuf,
    /// The snapshot opponent pool directory; `None` resolves to
    /// `<out>/best`.
    opponents_dir: Option<PathBuf>,
    snapshot_prob: f32,
    /// `--no-anchors`: checkpoint evaluations skip the committed anchor
    /// corpus (fast cadence, design D3 of the `harden-training-loop`
    /// change). The default stays anchors-on.
    no_anchors: bool,
    /// The retuned PPO knobs' CLI overrides (the
    /// `tune-ppo-for-current-vocabulary` change): the default state keeps
    /// the `PpoConfig` value.
    entropy_bonus: Option<f32>,
    target_kl: KnobOverride,
    epochs: Option<usize>,
    learning_rate: Option<f64>,
    episodes: Option<usize>,
    entropy_ceiling: KnobOverride,
}

/// One optional guardrail knob's CLI state: the config default,
/// explicitly disabled, or an explicit value. The guardrails
/// (`--target-kl`, `--entropy-ceiling`) are tri-state because `None` is
/// a meaningful configuration — a disabled guardrail — not a missing
/// argument.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum KnobOverride {
    /// The flag was absent: keep the `PpoConfig` default.
    #[default]
    Default,
    /// `--<knob> none`: disable the guardrail or warning.
    Disabled,
    /// `--<knob> <number>`: an explicit value.
    Value(f32),
}

impl KnobOverride {
    /// Writes the override into a config `Option` slot.
    fn apply(self, slot: &mut Option<f32>) {
        *slot = match self {
            Self::Default => return,
            Self::Disabled => None,
            Self::Value(value) => Some(value),
        };
    }
}

/// Parses a guardrail knob argument: `none` disables it, a number sets
/// it.
fn parse_knob(raw: &str, flag: &str) -> Result<KnobOverride, String> {
    if raw == "none" {
        return Ok(KnobOverride::Disabled);
    }
    raw.parse().map(KnobOverride::Value).map_err(|_| format!("{flag} expects a number or `none`"))
}

fn parse_args() -> Result<Args, String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    parse_from(&arguments)
}

#[expect(
    clippy::too_many_lines,
    reason = "one arm per flag: the argument grammar reads as a flat table, and splitting it would hide the advance arithmetic the boolean-flag fix pins"
)]
fn parse_from(arguments: &[String]) -> Result<Args, String> {
    let mut args = Args {
        iterations: 3_000,
        checkpoint_every: 100,
        workers: 2,
        seed: 0x00D1,
        max_minutes: None,
        eval_games: 50,
        out: PathBuf::from("runs/day1"),
        opponents_dir: None,
        snapshot_prob: 0.25,
        no_anchors: false,
        entropy_bonus: None,
        target_kl: KnobOverride::Default,
        epochs: None,
        learning_rate: None,
        episodes: None,
        entropy_ceiling: KnobOverride::Default,
    };
    let mut index = 0;
    while index < arguments.len() {
        let flag = arguments[index].as_str();
        let value = |flag: &str| {
            arguments.get(index + 1).cloned().ok_or_else(|| format!("{flag} requires a value"))
        };
        // Each arm returns how many tokens BEYOND the flag itself it
        // consumed: 1 for a value-taking flag, 0 for a value-less flag.
        // The loop tail then always advances past the flag, so a
        // value-less flag can never swallow the token that follows it
        // (the 2026-12-29 runs had to order `--no-anchors` last because
        // it consumed the next token and broke the invocation).
        let consumed = match flag {
            "--iterations" => {
                args.iterations =
                    value(flag)?.parse().map_err(|_| "--iterations expects a number")?;
                1
            }
            "--checkpoint-every" => {
                args.checkpoint_every =
                    value(flag)?.parse().map_err(|_| "--checkpoint-every expects a number")?;
                1
            }
            "--workers" => {
                args.workers = value(flag)?.parse().map_err(|_| "--workers expects a number")?;
                1
            }
            "--seed" => {
                args.seed = value(flag)?.parse().map_err(|_| "--seed expects a number")?;
                1
            }
            "--max-minutes" => {
                args.max_minutes =
                    Some(value(flag)?.parse().map_err(|_| "--max-minutes expects a number")?);
                1
            }
            "--eval-games" => {
                args.eval_games =
                    value(flag)?.parse().map_err(|_| "--eval-games expects a number")?;
                1
            }
            "--out" => {
                args.out = PathBuf::from(value(flag)?);
                1
            }
            "--opponents-dir" => {
                args.opponents_dir = Some(PathBuf::from(value(flag)?));
                1
            }
            "--snapshot-prob" => {
                args.snapshot_prob =
                    value(flag)?.parse().map_err(|_| "--snapshot-prob expects a number")?;
                1
            }
            "--no-anchors" => {
                args.no_anchors = true;
                0
            }
            "--entropy-bonus" => {
                args.entropy_bonus =
                    Some(value(flag)?.parse().map_err(|_| "--entropy-bonus expects a number")?);
                1
            }
            "--target-kl" => {
                args.target_kl = parse_knob(&value(flag)?, flag)?;
                1
            }
            "--epochs" => {
                args.epochs = Some(value(flag)?.parse().map_err(|_| "--epochs expects a number")?);
                1
            }
            "--learning-rate" => {
                args.learning_rate =
                    Some(value(flag)?.parse().map_err(|_| "--learning-rate expects a number")?);
                1
            }
            "--episodes" => {
                args.episodes =
                    Some(value(flag)?.parse().map_err(|_| "--episodes expects a number")?);
                1
            }
            "--entropy-ceiling" => {
                args.entropy_ceiling = parse_knob(&value(flag)?, flag)?;
                1
            }
            other => return Err(format!("unknown argument {other:?}")),
        };
        index += 1 + consumed;
    }
    Ok(args)
}

fn cards_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards")
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("fixtures")
}

/// The committed anchor corpus the eval gate faces, when imported.
fn anchors_dir() -> PathBuf {
    fixtures_dir().join("eval-anchors")
}

/// The committed catalog: every imported set, built lenient so in-progress
/// sets' unencoded placeholders do not block training.
fn registry() -> Result<LoadedCatalog, String> {
    load_catalog(&cards_dir(), Strictness::Lenient)
}

fn setup(args: &Args) -> Result<Setup, String> {
    let vocabulary: CardVocabulary = ron::from_str(
        &std::fs::read_to_string(fixtures_dir().join("vocab").join("card-vocab.ron"))
            .map_err(|error| format!("cannot read vocabulary: {error}"))?,
    )
    .map_err(|error| format!("cannot parse vocabulary: {error}"))?;
    vocabulary.verify().map_err(|error| format!("vocabulary: {error}"))?;

    let catalog = registry()?;
    let encoded_definitions = catalog.encoded_definitions();
    let definitions_map: BTreeMap<CardDefinitionId, CardDefinition> = encoded_definitions
        .iter()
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
    let policy = PlayPolicyConfig::from_table(&table).init(&Device::autodiff(Device::flex()));
    let opponents_dir = args.opponents_dir.clone().unwrap_or_else(|| args.out.join("best"));
    let mut config = PpoConfig {
        workers: args.workers,
        snapshot_probability: args.snapshot_prob,
        opponent_pool: Some(opponents_dir),
        ..PpoConfig::smoke(args.seed)
    };
    // The retuned knobs' CLI overrides (the tune-ppo-for-current-
    // vocabulary change): an absent flag keeps the PpoConfig default, so
    // a run varies one knob without recompiling and the design note's
    // tuning bounds stay reviewable in the invocation itself.
    if let Some(entropy_bonus) = args.entropy_bonus {
        config.entropy_bonus = entropy_bonus;
    }
    args.target_kl.apply(&mut config.target_kl);
    if let Some(epochs) = args.epochs {
        config.epochs = epochs;
    }
    if let Some(learning_rate) = args.learning_rate {
        config.learning_rate = learning_rate;
    }
    if let Some(episodes) = args.episodes {
        config.episodes_per_iteration = episodes;
    }
    args.entropy_ceiling.apply(&mut config.entropy_ceiling);
    let mut trainer =
        PpoTrainer::new(config, policy, table, encoder, &Device::autodiff(Device::flex()))
            .map_err(|error| format!("trainer: {error}"))?;

    if args.out.join("cursor.ron").exists() {
        trainer.resume(&args.out).map_err(|error| format!("resume: {error}"))?;
        println!("resumed from {}", args.out.display());
    }

    let deck = catalog.training_deck()?;
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    Ok((trainer, players, encoded_definitions, decks))
}

fn evaluate_checkpoint(
    trainer: &PpoTrainer,
    args: &Args,
    players: &[Player],
    definitions: &[CardDefinition],
    decks: &BTreeMap<PlayerId, Vec<CardDefinitionId>>,
) -> Result<EvalReport, String> {
    let driver: &PolicyDriver = trainer.driver();
    // Anchors load from the committed fixtures directory when present
    // and not skipped with `--no-anchors` (design D3); a skipped or
    // absent corpus preserves the historic reference-agent-only report.
    let anchors = resolve_anchors(&anchors_dir(), !args.no_anchors, definitions)
        .map_err(|error| format!("anchors: {error}"))?;
    let config = EvalConfig { games_per_opponent: args.eval_games, seed: args.seed, anchors };
    let report = evaluate(driver, trainer.encoder(), &config, None, players, definitions, decks)
        .map_err(|error| format!("eval: {error}"))?;
    if report.gates.vs_anchors.is_some() {
        #[expect(
            clippy::cast_precision_loss,
            reason = "the anchor count is small; the value only formats a percent"
        )]
        let anchor_average = report.anchor_win_rates.values().sum::<f64>()
            / report.anchor_win_rates.len().max(1) as f64
            * 100.0;
        println!(
            "eval: random {:.0}% | heuristic {:.0}% | anchors {:.0}%{} | gates {:?}",
            report.win_rates["random"] * 100.0,
            report.win_rates["heuristic"] * 100.0,
            anchor_average,
            if report.gates.vs_anchors_provisional { " (provisional)" } else { "" },
            report.gates
        );
    } else {
        println!(
            "eval: random {:.0}% | heuristic {:.0}% | gates {:?}",
            report.win_rates["random"] * 100.0,
            report.win_rates["heuristic"] * 100.0,
            report.gates
        );
    }
    let path = args.out.join("eval-latest.json");
    let json =
        serde_json::to_string_pretty(&report).map_err(|error| format!("eval report: {error}"))?;
    std::fs::write(&path, json)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(report)
}

/// Retains the promoted checkpoint under `<out>/best/`: the trainer's
/// SPRT gate decides (design D1 of the `harden-training-loop` change) —
/// a run's first evaluation promotes, later ones must drive the gate to
/// H1 against the incumbent's recorded rate, and a decided H0 resets the
/// promotion window with the incumbent standing. On a promotion the
/// model checkpoint and its report join the snapshot pool for rollouts,
/// and the run checkpoint rewrites so the cleared window persists for a
/// resume.
fn promote_best(
    trainer: &mut PpoTrainer,
    best: &mut BestTracker,
    out: &Path,
    iteration: usize,
    report: &EvalReport,
) -> Result<(), String> {
    let (wins, games) = report.heuristic_game_counts();
    let baseline = best.best().map(|best| IncumbentBaseline {
        rate: best.report.win_rates["heuristic"],
        games: best.report.games["heuristic"],
    });
    match trainer.promotion_verdict(baseline, wins, games - wins) {
        PromotionVerdict::Hold => {
            println!(
                "promotion gate: undecided after {} window games; the incumbent stands",
                trainer.promotion_window().len()
            );
            return Ok(());
        }
        PromotionVerdict::Reject => {
            println!("promotion gate: H0 — the incumbent stands, the window resets");
            return Ok(());
        }
        PromotionVerdict::Promote => {}
    }
    let dir = out.join("best");
    trainer.checkpoint(&dir).map_err(|error| format!("best checkpoint: {error}"))?;
    best.commit(&dir, iteration, report.clone())?;
    // The run checkpoint rewrites with the cleared window: a resume must
    // never continue a window measured against a replaced incumbent.
    trainer.checkpoint(out).map_err(|error| format!("run checkpoint: {error}"))?;
    println!(
        "best checkpoint: iteration {} (heuristic {:.0}%, random {:.0}%)",
        iteration,
        report.win_rates["heuristic"] * 100.0,
        report.win_rates["random"] * 100.0
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let started = Instant::now();
    let cap = args.max_minutes.map(|minutes| Duration::from_secs(minutes * 60));
    println!(
        "training: {} iterations target, checkpoint every {}, workers {}, out {}",
        args.iterations,
        args.checkpoint_every,
        args.workers,
        args.out.display()
    );

    let (mut trainer, players, definitions, decks) = setup(&args)?;
    // The loop counter seeds from the trainer's cursor (design D3 of the
    // `harden-training-loop` change): a resumed run continues at its
    // true position, so progress logs and the final count name the run's
    // real iterations, not this process's local count.
    let mut iteration = trainer.iteration;
    let mut capped = false;
    // A resumed run keeps promoting against the recorded best instead of
    // re-promoting its first evaluation.
    let mut best = BestTracker::load(&args.out.join("best"))?.unwrap_or_default();
    while iteration < args.iterations {
        let metrics = trainer
            .train_iteration(&players, &definitions, &decks)
            .map_err(|error| format!("iteration {iteration}: {error}"))?;
        iteration += 1;
        if iteration % 10 == 0 {
            println!(
                "iter {iteration}: policy_loss {:.4} value_loss {:.4} entropy {:.3} kl {:.4}",
                metrics.policy_loss, metrics.value_loss, metrics.entropy, metrics.approximate_kl
            );
        }
        if iteration % args.checkpoint_every == 0 {
            trainer.checkpoint(&args.out).map_err(|error| format!("checkpoint: {error}"))?;
            let report = evaluate_checkpoint(&trainer, &args, &players, &definitions, &decks)?;
            let iteration = trainer.iteration;
            promote_best(&mut trainer, &mut best, &args.out, iteration, &report)?;
        }
        if cap.is_some_and(|cap| started.elapsed() >= cap) {
            capped = true;
            break;
        }
    }

    trainer.checkpoint(&args.out).map_err(|error| format!("final checkpoint: {error}"))?;
    let report = evaluate_checkpoint(&trainer, &args, &players, &definitions, &decks)?;
    let iteration = trainer.iteration;
    promote_best(&mut trainer, &mut best, &args.out, iteration, &report)?;
    if capped {
        println!(
            "time cap reached after {iteration} iterations; checkpoint saved — rerun to resume"
        );
    } else {
        println!("complete after {iteration} iterations");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_anchors_defaults_off_and_the_flag_turns_it_on() {
        let args = parse_from(&["--iterations".to_owned(), "1".to_owned()]).expect("parses");
        assert!(!args.no_anchors, "the default stays anchors-on");
        let args = parse_from(&["--no-anchors".to_owned()]).expect("parses");
        assert!(args.no_anchors, "--no-anchors skips the anchor corpus");
    }

    #[test]
    fn an_unknown_argument_is_an_error() {
        assert!(parse_from(&["--bogus".to_owned()]).is_err());
    }

    #[test]
    fn a_valueless_flag_never_swallows_the_following_token() {
        // Regression (the 2026-12-29 runs): `--no-anchors` consumed the
        // token after it, so a well-formed invocation failed with an
        // error about the wrong token unless the flag came last.
        let args = parse_from(&[
            "--no-anchors".to_owned(),
            "--eval-games".to_owned(),
            "12".to_owned(),
            "--max-minutes".to_owned(),
            "4".to_owned(),
        ])
        .expect("the invocation parses");
        assert!(args.no_anchors, "--no-anchors is honored mid-list");
        assert_eq!(args.eval_games, 12, "the flag after --no-anchors keeps its value");
        assert_eq!(args.max_minutes, Some(4));
    }

    #[test]
    fn a_valueless_flag_mid_list_keeps_every_later_flag() {
        let args = parse_from(&[
            "--eval-games".to_owned(),
            "12".to_owned(),
            "--no-anchors".to_owned(),
            "--workers".to_owned(),
            "4".to_owned(),
        ])
        .expect("parses");
        assert_eq!(args.eval_games, 12);
        assert!(args.no_anchors);
        assert_eq!(args.workers, 4);
    }

    #[test]
    fn a_value_flag_missing_its_value_is_an_error() {
        assert!(parse_from(&["--eval-games".to_owned()]).is_err());
    }

    #[test]
    fn the_retuned_knobs_take_values_and_keep_defaults_when_absent() {
        let defaults = parse_from(&[]).expect("parses");
        assert!(defaults.entropy_bonus.is_none());
        assert_eq!(defaults.target_kl, KnobOverride::Default);
        assert!(defaults.epochs.is_none());
        assert!(defaults.learning_rate.is_none());
        assert!(defaults.episodes.is_none());
        assert_eq!(defaults.entropy_ceiling, KnobOverride::Default);

        let args = parse_from(&[
            "--entropy-bonus".to_owned(),
            "0.002".to_owned(),
            "--target-kl".to_owned(),
            "0.04".to_owned(),
            "--epochs".to_owned(),
            "2".to_owned(),
            "--learning-rate".to_owned(),
            "0.0003".to_owned(),
            "--episodes".to_owned(),
            "12".to_owned(),
            "--entropy-ceiling".to_owned(),
            "1.2".to_owned(),
        ])
        .expect("parses");
        assert_eq!(args.entropy_bonus, Some(0.002));
        assert_eq!(args.target_kl, KnobOverride::Value(0.04));
        assert_eq!(args.epochs, Some(2));
        assert_eq!(args.learning_rate, Some(3.0e-4));
        assert_eq!(args.episodes, Some(12));
        assert_eq!(args.entropy_ceiling, KnobOverride::Value(1.2));
    }

    #[test]
    fn none_disables_the_optional_guards() {
        let args = parse_from(&[
            "--target-kl".to_owned(),
            "none".to_owned(),
            "--entropy-ceiling".to_owned(),
            "none".to_owned(),
        ])
        .expect("parses");
        assert_eq!(
            args.target_kl,
            KnobOverride::Disabled,
            "--target-kl none disables the guardrail"
        );
        assert_eq!(
            args.entropy_ceiling,
            KnobOverride::Disabled,
            "--entropy-ceiling none disables the warning"
        );
    }

    #[test]
    fn an_optional_knob_rejects_non_numeric_non_none_values() {
        assert!(parse_from(&["--target-kl".to_owned(), "bogus".to_owned()]).is_err());
    }
}
