//! The daytime training runner: courteous by default. Two workers, wall-
//! clock cap, frequent checkpoints with gate evaluations — designed to run
//! under `taskpolicy -b` alongside active development and to resume from
//! its checkpoint after any interruption.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use burn::prelude::*;

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};
use lorcana_core::state::id::PlayerId;
use lorcana_core::state::Player;
use lorcana_encoding::{CardVocabulary, Encoder};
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
}

fn parse_args() -> Result<Args, String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    parse_from(&arguments)
}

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
    };
    let mut index = 0;
    while index < arguments.len() {
        let flag = arguments[index].as_str();
        let value = |flag: &str| {
            arguments.get(index + 1).cloned().ok_or_else(|| format!("{flag} requires a value"))
        };
        match flag {
            "--iterations" => {
                args.iterations =
                    value(flag)?.parse().map_err(|_| "--iterations expects a number")?;
                index += 1;
            }
            "--checkpoint-every" => {
                args.checkpoint_every =
                    value(flag)?.parse().map_err(|_| "--checkpoint-every expects a number")?;
                index += 1;
            }
            "--workers" => {
                args.workers = value(flag)?.parse().map_err(|_| "--workers expects a number")?;
                index += 1;
            }
            "--seed" => {
                args.seed = value(flag)?.parse().map_err(|_| "--seed expects a number")?;
                index += 1;
            }
            "--max-minutes" => {
                args.max_minutes =
                    Some(value(flag)?.parse().map_err(|_| "--max-minutes expects a number")?);
                index += 1;
            }
            "--eval-games" => {
                args.eval_games =
                    value(flag)?.parse().map_err(|_| "--eval-games expects a number")?;
                index += 1;
            }
            "--out" => {
                args.out = PathBuf::from(value(flag)?);
                index += 1;
            }
            "--opponents-dir" => {
                args.opponents_dir = Some(PathBuf::from(value(flag)?));
                index += 1;
            }
            "--snapshot-prob" => {
                args.snapshot_prob =
                    value(flag)?.parse().map_err(|_| "--snapshot-prob expects a number")?;
                index += 1;
            }
            "--no-anchors" => {
                args.no_anchors = true;
                index += 1;
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        index += 1;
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

/// The committed Set-1/Set-2 catalog, built strictly.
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

fn setup(args: &Args) -> Result<Setup, String> {
    let vocabulary: CardVocabulary = ron::from_str(
        &std::fs::read_to_string(fixtures_dir().join("vocab").join("card-vocab.ron"))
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
    let policy = PlayPolicyConfig::from_table(&table).init(&Device::autodiff(Device::flex()));
    let opponents_dir = args.opponents_dir.clone().unwrap_or_else(|| args.out.join("best"));
    let config = PpoConfig {
        workers: args.workers,
        snapshot_probability: args.snapshot_prob,
        opponent_pool: Some(opponents_dir),
        ..PpoConfig::smoke(args.seed)
    };
    let mut trainer =
        PpoTrainer::new(config, policy, table, encoder, &Device::autodiff(Device::flex()))
            .map_err(|error| format!("trainer: {error}"))?;

    if args.out.join("cursor.ron").exists() {
        trainer.resume(&args.out).map_err(|error| format!("resume: {error}"))?;
        println!("resumed from {}", args.out.display());
    }

    let deck: Vec<CardDefinitionId> = registry
        .definitions()
        .take(15)
        .flat_map(|definition| std::iter::repeat(definition.id.clone()).take(4))
        .collect();
    let decks = BTreeMap::from([(PlayerId::new(1), deck.clone()), (PlayerId::new(2), deck)]);
    let players = vec![Player::new(PlayerId::new(1)), Player::new(PlayerId::new(2))];
    let definitions: Vec<CardDefinition> = registry.definitions().cloned().collect();
    Ok((trainer, players, definitions, decks))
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
}
