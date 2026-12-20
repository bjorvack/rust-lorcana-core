# Design

## D1 — SPRT-gated promotion uses the existing rating machinery

The trainer's promotion decision (currently "evaluated vs-heuristic rate
strictly better than the incumbent's recorded rate") gains an SPRT gate
built on `lorcana_arena::rating::Sprt` — already on main, hand-validated.
Per promotion window (incumbent → challenger):

- H0: the challenger's true vs-heuristic win rate equals the incumbent's
  recorded rate (elo0 = 0 relative to the incumbent).
- H1: the challenger is meaningfully better (elo1 = +25 relative).
- Defaults: alpha = beta = 0.05 (constructor arguments on the trainer
  config).

Each checkpoint evaluation contributes its vs-heuristic win/loss
sequence to the accumulating `Sprt`; promotion fires only when the SPRT
decides H1. The first evaluation in a run always promotes (no incumbent
exists). A decided H0 resets the accumulator with the new incumbent
unchanged. The incumbent's recorded rate lives in `best/best.json`
(lever 4's artifact) — already persisted.

## D2 — entropy-band halt is loud and recovery-friendly

`PpoConfig.entropy_floor: Option<f32>`, default `Some(0.25)` — the
healthy band observed across both runs was 0.35–0.9, and the collapse
episode crossed 0.35 downward on its way to 1.26-spike territory. When
the per-iteration entropy falls below the floor, the trainer halts with
a loud diagnostic (iteration, entropy value, resume hint) — the same
loud-halt discipline as the episode step budget. Recovery is resume
with a raised floor/entropy bonus after tuning; the checkpoint is the
pre-halt state.

## D3 — runner ergonomics

- `--no-anchors`: eval without the committed anchor corpus (the corpus
  triples eval wall time; fleet runs may want fast cadence). Default
  stays anchors-on.
- Resumed-run progress counter: the local iteration counter seeds from
  the cursor's iteration so logs and reports show the true position.

## D4 — weight-sync flake hardening

The flake (`weight_sync_changes_behavior_and_stays_deterministic_per_seed`
failed once, passed 3/3 on rerun): the assertion "one PPO iteration
changes a decision" depends on Flex's per-process initialization draw —
a fresh init can produce a policy whose first iteration does not flip a
decision. Fix: seed the test policy's initializer explicitly (or assert
the *loss trajectory* differs rather than a single decision), so the
property under test — resume reproducibility — stays pinned while the
init draw stops leaking into it. The engine is not implicated (D8 note
15 of the training-loop change).

## D5 — docs boundary

This change touches no documentation files — the gate record and fleet
table in `docs/ai-arena.md` are maintained by the parent session and the
compute-fleet change. The trainer's `--help` output is the only
user-visible text here.
