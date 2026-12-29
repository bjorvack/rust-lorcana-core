# Design — PPO retune for the current vocabulary

## Evidence this design answers

- **2026-12-29 gate record** (`docs/ai-arena.md`, "promotion refresh attempt"):
  best checkpoint was **iteration 100 of 576 — 96% vs random / 48% vs
  heuristic** (G2 needs ≥50%); past iteration ~300 the policy **diverged
  instead of plateauing** — entropy **0.55 → 1.694**, vs-heuristic 8–17%,
  SPRT decided H0 twice. The committed `PpoConfig` was tuned on the
  pre-Set-3 vocabulary; the catalog now seats **816 definitions** in the
  action space.
- **2026-12-18 gate record** ("first full batch", pre-Set-3 vocabulary):
  peak 89% vs heuristic over 1,500 iterations, one instability episode
  (entropy spike to 1.26, vs-heuristic collapse to 37%), and two queued
  stabilization follow-ups this design implements: **per-iteration KL
  target tuning** ("the 0.05 guardrail caps single updates but not
  accumulated drift") and **entropy monitoring beyond the floor**.
- **Witness run on this host (2026-12-29, this worktree, current
  vocabulary, 116 bounded iterations, `runs/witness-before`)**: entropy
  starts at **1.26** (a fresh policy over 816 definitions is nearly
  uniform — far more inherent spread than the pre-Set-3 space) and
  decays to 0.47–0.55 by iteration ~90; checkpoint evals at iterations
  60 and 116 measured **42%** and **50%** vs heuristic — the same
  just-under-then-exactly-at-the-bar shape the 2026-12-29 run recorded.

Two failure modes, both addressed:

1. **The 48% ceiling**: the best checkpoint stalls just under the G2 bar
   and then degrades — the update signal per collected episode is too
   noisy and too weakly exploited for the larger action space.
2. **The entropy divergence**: with a long candidate tail, the
   entropy-bonus term can overpower a noisy advantage signal; entropy
   climbs, the policy flattens, win rates collapse.

## Knob changes (old → new) and why

All in `PpoConfig` (`crates/lorcana-nn/src/trainer.rs`), base profile
`PpoConfig::smoke` — the profile `train.rs` builds from.

| Knob | Old | New | Failure mode addressed | Why |
|---|---|---|---|---|
| `entropy_bonus` | 0.01 | **0.003** | divergence (primary) | The bonus weight was tuned when the softmax spread over far fewer candidates. On 816 definitions the policy already explores structurally; 0.003 keeps that without letting the bonus gradient dominate a noisy advantage signal — the divergence signature (0.55 → 1.694) is exactly the bonus winning. |
| `target_kl` | Some(0.05) | **Some(0.03)** | divergence; post-peak decline | The 2026-12-18 queued follow-up. The healthy per-minibatch KL observed across both runs is 0.02–0.04; the old 0.05 cap sits above the band, so drift could accumulate across minibatches before anything fired. Capping at 0.03 aborts an update the moment it leaves the healthy band, bounding accumulated drift. |
| `epochs` | 2 | **3** | 48% ceiling | More surrogate passes extract more signal per collected trajectory (collection is the wall-clock bottleneck). The tighter KL target makes the extra epoch safe: the early-stop aborts it the moment drift leaves the band. |
| `episodes_per_iteration` | 8 | **16** | both | Halves the gradient variance per update. Variance is the common root of both modes: noisy advantages make the entropy bonus relatively louder (divergence) and the policy peak noisy/early (ceiling). |
| `learning_rate` | 3.0e-4 | **2.5e-4** | post-peak decline | The 2026-12-29 run peaked at ~100 and degraded — a step-size symptom on top of drift. A modest step-down with doubled episode volume and one more epoch preserves learning speed per wall-clock while steadying the update. |
| `entropy_ceiling` (new) | — | **Some(1.0)** | divergence early warning | The second 2026-12-18 queued follow-up: entropy monitoring beyond the floor. When an iteration's mean entropy exceeds the ceiling the trainer logs a warning naming the value — **logged behavior only, no halt** (the spec's halt contract is the floor; a ceiling halt would be a spec-visible change, which this change deliberately avoids). 1.0 sits just above the healthy 0.35–0.9 band and far below the 1.694 divergence. |

Kept, deliberately: `gamma` 0.99, `lambda` 0.95, `clip_epsilon` 0.2 (the
KL target does the stability work; the clip stays standard),
`value_weight` 0.5, `lore_weight`/`end_reason_weight` 0.05, `grad_clip`
0.5 (already tight), `minibatch_size` 32 (with doubled episode volume
this keeps the same minibatch-step granularity the KL early-stop
operates at), `snapshot_probability` 0.25, `entropy_floor` **Some(0.25)
kept** (the proposal requires keeping the halt), SPRT 0.05/0.05,
`workers` 2.

### Host-memory cost (measured)

Doubling `episodes_per_iteration` doubles the resident transition
volume (each transition carries its view and legal-action clones in the
worker outputs, `last_transitions`, and the rollout buffer): the
training-phase RSS baseline on this host rose from ~1,450 MB (8
episodes) to ~2,850–3,180 MB (16 episodes), and the eval transient
peaked at ~3,800 MB. That fits the 7.5 GiB host alongside the ~0.9 GB
ClamAV cycle (watched throughout; no OOM kill), but it is the price of
the variance reduction — the tuning bounds above exist partly so a
future run can trade episodes back down (`--episodes`) if the host
grows busier.

### Tuning bounds for validation iterations

If the first validation misses, re-iterate only within:

- `entropy_bonus` ∈ [0.002, 0.005] — below 0.002 risks floor-halting
  collapse; above 0.005 re-enters the divergence regime.
- `target_kl` ∈ [0.02, 0.05].
- `learning_rate` ∈ [2.0e-4, 3.0e-4].
- `epochs` ∈ [2, 3]; `episodes_per_iteration` ∈ [8, 16].

## CLI surface

`train.rs` gains value-taking overrides for the retuned knobs so future
runs vary without recompiling: `--entropy-bonus`, `--target-kl`
(a number, or `none` to disable the guardrail), `--epochs`,
`--learning-rate`, `--episodes`, `--entropy-ceiling` (number or `none`).
The boolean-flag parser fix is change
`fix-training-harness-for-constrained-hosts`'s (landed first); these are
value-taking flags only.

## Spec check

The `rl-training` spec binds the loop's **shape**: PPO with a clipped
surrogate, entropy bonus, and gradient clipping; KL-bounded updates
against "the configured target"; checkpoint/resume; best retention
against "the recorded best"; SPRT-gated promotion; the entropy-floor
halt ("the configured entropy floor"); the anchors skip flag. Every
change here is a **configuration value** or a **logged warning** — no
SHALL changes, `skip_specs` stays, no `rl-training` delta is authored.
A ceiling **halt** would have required a delta; it is explicitly not
added.

## What a validation pass looks like

Before any full promotion rerun, a bounded run on this host (resume
cycles of a few `--max-minutes` minutes, `--eval-games 12`,
`--no-anchors`, the harness fixes from
`fix-training-harness-for-constrained-hosts`) must show:

- a checkpoint eval with **vs-heuristic ≥50%** (G2 met),
- that eval's surrounding iterations' **entropy inside the healthy band
  (roughly 0.35–0.9)** — not collapsing toward the floor and not
  climbing toward the ceiling,
- **no SPRT H0 decision** in the promotion gate (promote or accumulate,
  never reject) across the cycles run.

Attempt budget: ≤6 resume cycles, ~45 min training wall-clock. Every
attempt's numbers (iteration, vs-random, vs-heuristic, entropy, SPRT
decision) are recorded below.

## Validation attempts

Recorded as they run; every attempt's numbers below are observed
output, never projections.

| # | Cycles | Iterations | vs-random | vs-heuristic | Entropy | SPRT decision |
|---|---|---|---|---|---|---|
| 1 | 1 × 6 min (`runs/witness-after2`) | 0 → 84 | 100% (iter 40), 96% (80), 100% (84) | 33% (40), **62% (80)**, **62% (84)** | 1.44 → 0.77 (40) → 0.63 (80) | eval 40 promoted (run's first); evals 80/84 undecided after 24/48 window games — no H0 |
| 2 | 1 × 8 min resume (`runs/witness-after2`, cursor 84, window 48 games, incumbent iter 40 @ 33%) | 84 → 214 | 100% at all four evals | **67% (100), 62% (150, promoted), 71% (200), 67% (214)** | 0.45–0.81 throughout | **H1 at 150 — the incumbent was replaced** (62% beats 33% + 25 Elo); evals 100 and 200/214 undecided; no H0 |

Attempt 1 meets the design's validation definition on its own: the
iteration-80 and iteration-84 checkpoint evals reached vs-heuristic
62% (G2 bar 50%), the surrounding iterations' entropy sat inside the
0.35–0.9 healthy band after decaying from the fresh-policy 1.44 (the
new entropy-ceiling warning fired during the decay, iterations 11–30,
and went quiet once the band was reached — the early warning working
as designed), and the promotion gate accumulated its window without a
single H0. The entropy-ceiling warnings are also the divergence
canary: the pre-retune shape (0.55 → 1.694) would light them up
continuously instead of only during the initial decay.

Attempt 2 (the resume) strengthens it to the full promotion shape:
every eval in the cycle passed G2 (62–71%), entropy stayed in-band
with no ceiling warnings, the SPRT decided **H1 at iteration 150**
(replacing the 33% incumbent with the 62% checkpoint — the first
SPRT-decided promotion against the current vocabulary), and the run
ended with the window carried intact (17W/7L, cursor iteration 214,
vocab `136653df…`) for the operator's full promotion rerun. Across
both attempts: 7 checkpoint evals, 6 G2 passes, zero H0 decisions,
zero floor/ceiling warnings outside the initial decay.
