# AI arena and training foundation

The AI program trains two models against the deterministic engine: a deck
builder (which decks win) and a play model (which moves win). This document
is the design record for the arena foundation — the deterministic, testable
layer both models consume — and the benchmark record for the training
hardware. The ML layers (card encoder, policy/value networks, deck search,
league) are later changes; this page records their contracts.

## Verified rules anchors

- **Deck construction, Constructed (CR 1.10.1.1)**: "each player's deck must
  contain at least 60 cards, can't contain more than two ink types, can't
  contain more than 4 cards with the same full name, and can't contain any
  banned cards." There is no maximum deck size.
- **Deck-construction adjustments (CR 1.10.1.3)**: "Some cards have abilities
  that adjust deck construction rules. These abilities function outside of
  the game but apply only if that card could be included in the deck in the
  first place." The CR's own example is Christopher Robin – Hunny Sage
  (Amethyst/Sapphire, Hunny classification): his ink check applies
  unmodified, his exemption admits other Hunny characters regardless of ink.
  Microbots (any number of copies of itself) and Donald Duck – Flustered
  Sorcerer ("Opponents need 25 lore to win the game") are the other two
  official rule-breaker shapes; none are in Set 1 or Set 2.
- **Format rotation is real**: all 204 Set-1 cards are `not_legal` in the
  `core` format and `legal` in `infinity` (lorcast, fetched 2026-12-17).
  Legality is therefore a property of (card pool, format, date), and every
  recorded game names the legality snapshot it was played under.

## Determinism contract

Games run on seeded, headless engine state. An agent sees only the redacted
`GameView` for its seat, its own decklist, and the enumerated legal actions —
never the underlying `GameState` — so hidden information cannot leak into a
model's inputs by construction. The same seed plus the same decision log
replays to an identical transcript; recorded games are stored as versioned
bincode+zstd shards whose header carries the seed, both decklists, the engine
version, the format name, and the legality-snapshot hash.

## Format pinning

The v1 training target is the `infinity` format over the Set-1 pool; `core`
is kept as a fixture for rotation tests until later sets encode. Snapshots
live in `fixtures/formats/` and are regenerated only from pinned Lorcast data
(`research/sets/set-N/cards.json`) via `scripts/gen-format-snapshots.py`,
which normalizes statuses (`legal` / `not_legal` / `banned` — rotation and
ban are distinct) and pins the SHA-256 of the canonical content. A snapshot
whose content does not match its hash fails loudly.

## Architecture

```text
lorcana-cards::legality   FormatRules, format snapshots, deck modifications
lorcana-arena             seeded episodes, probe-based legal-action
                          enumeration, telemetry shards, Agent trait,
                          reference agents, benchmark harness
lorcana-wasm              engine + legality + arena facade compiled to wasm
                          for the JS client (node parity test gates it)
```

The `Agent` trait decides from the redacted `GameView`, the seat's decklist,
the public `Knowledge` surface (costs, inkability, characters, lore), and
the enumerated `LegalAction` list; it returns an index. Enumeration is
probe-based — every candidate is tried on a cloned machine — so the
enumeration and the engine's acceptance agree by construction; the
benchmark measures whether the clone cost is acceptable (it currently is;
see the record below). Telemetry shards record one entry per decision
point (view, enumeration, chosen index) plus a header carrying the seed,
decklists, engine version, format, and legality-snapshot hash, and a footer
carrying the result and final event log; replaying a shard's decision log
reproduces its result exactly.

Phase roadmap (each an openspec change):

1. **This change** — deterministic foundation: legality, arena, telemetry,
   reference agents, wasm parity. No model code.
2. **Models** — `lorcana-encoding` (serde-only, wasm-clean feature
   extraction), `lorcana-nn` (burn: card encoder, deck encoder,
   policy/value), PPO self-play over the arena. Training stack decision
   (burn backends per host) comes from the benchmark record below.
3. **Deck search** — win-rate surrogate + population search over legal
   decks; legality always enforced by `FormatRules`, never by the generator.
4. **League** — snapshot + exploiter pools, Elo harness against curated
   Set-1-era meta decks (infinity-legal, entirely inside the encoded pool).
5. **Set generalization** — leave-one-set-out evaluation; new primitives
   (keywords, rule modifications) enter through unknown-bucket embeddings
   with confidence flags and over-sampling.

## Benchmark record

Measured with the arena harness (fixed seed corpus, `benchmark-report.json`).
Record one line per host and backend; this is the input to the Phase-2
device-split decision (worker inference on CPU vs GPU).

| Host | Backend | Games/sec | Notes |
| --- | --- | --- | --- |
| macOS aarch64 (Apple Silicon, release) | Rust only (no model in the loop) | **4.6 games/s**, 330 decisions/s; p50 game 0.23 s, p99 0.33 s | heuristic vs random over 6 seeds; probe-based enumeration |

The model-in-the-loop decision rate (policy inference added per decision) is
the Phase-2 measurement; at 330 enumerated-and-applied decisions/s, policy
inference has a ~3 ms decision budget before it becomes the bottleneck.

## Training stack decision (add-rl-training-loop)

Recorded from the task-1 spike; these are the pinned inputs every later
section builds on.

**Burn fit (task 1.1): use burn-rl's `Environment` + `Policy` traits, hand-roll
the PPO loop; `burn-train` is not a dependency.** Sources read: burn-rl
0.22.1, burn-train 0.22.1 (crates.io sources). The decision, against the PPO
requirements (on-policy, GAE, clipped objective, entropy):

- burn-rl's `Environment` (state/step/reset, `MAX_STEPS`) and `Policy`
  (forward/action/state/update, `PolicyState`) fit the arena and the
  masked-softmax policy exactly — both are implemented, not hand-rolled.
- burn-rl's `TransitionBuffer` is a fixed-shape, random-sampling replay
  buffer (`SliceAccess` storage, `sample()` draws random indices with
  replacement). It is DQN-style off-policy machinery: it cannot hold
  variable-length candidate enumerations (D2) and cannot feed an on-policy
  update. The on-policy rollout buffer (variable-shape, GAE-ready) is
  hand-rolled in `lorcana-nn`.
- burn-train's `rl` feature ships exactly one strategy,
  `OffPolicyStrategy`, a replay-buffer loop with warmup and random
  sampling — it contradicts the on-policy requirement and implements no
  GAE, clipped objective, or entropy bonus (verified by source search).
  Its `Custom(RLStrategy)` extension point requires adopting the
  event-processor/checkpoint/metric machinery (`RLComponentsTypes`,
  `AsyncProcessorTraining`) for zero algorithmic benefit.
- Pinned: `burn = 0.22.1`, `burn-rl = 0.22.1`. burn lives only in
  `lorcana-nn`; core, cards, arena, wasm never depend on it. burn-rl is
  edition-2024, so `lorcana-nn` effectively requires a ≥1.85 toolchain
  (the workspace MSRV stays 1.81 for the engine crates; the wasm client
  does not consume lorcana-nn).

**Device decision (task 1.2): CPU-first for both roles; `metal` is not
compiled in.** Measured on this MacBook (Apple Silicon, release build,
burn-spike over burn 0.22.1; toy policy = 128→256→256 state trunk with logit
and value heads):

| Role | Flex CPU (pure Rust) | Metal (wgpu) |
| --- | --- | --- |
| Policy inference, batch 1 | **0.019 ms/call** | 0.069 ms/call |
| PPO-shaped update, batch 256 | 1.28 ms/step | **0.49 ms/step** |

Worker inference at batch 1 is 3.6× faster on CPU — kernel-launch and sync
overhead dominates Metal at small batches — and spends 0.6% of the 3 ms
decision budget. Metal's 2.6× update-step win does not matter: a PPO
iteration's wall time is dominated by self-play collection, and a handful of
CPU minibatch steps cost single-digit milliseconds. Single-device CPU keeps
the loop free of device transfers, keeps worker and trainer weights
identical, and avoids wgpu device management in workers. Note: the
CubeCL-`cpu` backend (burn's JIT CPU path) requires `llvm-sys` and does not
build against this machine's LLVM; Flex is the CPU backend of record.
Model-in-the-loop games/s will be measured again by the training harness
(task 6) with the real model.

## Architecture delta (add-rl-training-loop)

The Phase-2 crates and their seams, on top of the foundation:

```text
lorcana-encoding   serde-only, wasm-clean: generated CardVocabulary
                   (canonical SHA-256, unknown buckets, RON+JSON twins in
                   fixtures/vocab/), card/state/action feature extraction
                   with FEATURE_SCHEMA_VERSION; the Encoder verifies the
                   vocabulary hash and refuses version mismatches.
lorcana-nn         burn only: CardTable (every definition's features as one
                   row-major matrix), card/state/action encoders, a policy
                   head scoring enumerated candidates (masked softmax over
                   per-candidate scores, scaled dot product, finite -1e9
                   padding mask), value + lore + game-end heads (state-only
                   inputs), EpisodeEnvironment (burn-rl Environment trait
                   over the arena), the hand-rolled on-policy PPO trainer,
                   and the eval-gate harness. burnpack artifacts bind the
                   vocabulary hash and feature-schema version.
```

The `GameView` gained a public per-player lore map in this change (the
Phase-1 view omitted the win condition); the shard schema version is 2.

The training loop: scoped-thread workers clone the current policy each
iteration (the weight-sync cadence), sample actions with splitmix64 draws
keyed by (run seed, iteration, episode, step), and feed a drained-every-
iteration rollout buffer; GAE threads seats separately; the update is a
clipped surrogate + value loss + entropy bonus + auxiliary heads under
Adam with gradient-norm clipping. Checkpoints bind model weights,
optimizer record, and the run cursor; resume reproduces the trajectory
exactly (regression-tested). Telemetry shards stay archival: the
environment records decisions, the runner may write shards, the optimizer
never trains from them.

## Smoke-run gate record

`cargo run --release -p lorcana-nn --example smoke-train` — the time-boxed
evidence run for the training loop (the overnight batch of task 6.2 is
not launched yet). Config: 10 iterations × 12 episodes, 2 workers,
γ 0.99 λ 0.95 ε 0.2, Adam 3e-4, grad-norm clip 0.5; corpus: 4 seeds × 2
opponents × 2 mirrored seats = 16 games per eval.

| Checkpoint | vs Random (G1) | vs Heuristic (G2) | Entropy | Value loss | KL |
| --- | --- | --- | --- | --- | --- |
| Baseline (untrained) | 75% | 0% | — | — | — |
| Iteration 3 | 100% | 25% | 1.64 | 0.12 | +0.02 |
| Iteration 10 | **100%** ✓ | 37.5% | **1.24** | **0.07** | ≤0.04 ✓ |

G0 sanity passed from the first update (losses finite, KL bounded, entropy
declining); G1 passed at iteration 3 and held; G2 (≥50%) not yet reached.
Throughput with the model in the loop: ~1.8 episodes/s (~7 s per
12-episode iteration), roughly 2.5× under the arena-only 4.6 games/s —
policy inference + encoding are no longer free but enumeration still
dominates. Total wall time for the run: 89 s.

Two honest caveats: the eval corpus is 8 games per opponent row (a 3/8
vs-heuristic rate carries a ±17-point confidence interval), and fresh-run
weight initialization is not reproducible across processes (the Flex
backend's init draw); checkpoint resume is exact, which is the D7
requirement.

## Run profile

- Device: Flex CPU for workers and training (see the device decision
  above); `metal` stays out of the burn feature list — burn-optim's
  `load_record` restores optimizer state on `Device::default()`, which
  prefers compiled-in GPU backends, so a compiled-in Metal would put
  checkpoint-resume state on a GPU server even though every crate device
  is Flex (and panic on headless machines with no GPU).
- Smoke profile: `PpoConfig::smoke(seed)` — 8–12 episodes/iteration,
  2 workers, minibatch 32, 2 epochs.
- Daytime/courteous profile (task 6.2): `PpoConfig::day(seed)` — 2
  workers, 12 episodes/iteration — launched under background QoS so
  active development keeps the cores:

  ```sh
  taskpolicy -b caffeinate -i \
    cargo run --release -p lorcana-nn --bin train -- \
    --out runs/day1 --checkpoint-every 100 --max-minutes 600
  ```

  Checkpoints land in `runs/day1/` every 100 iterations with a gate
  evaluation (`eval-latest.json`); the runner is time-capped, resumable
  (rerun the same command — `cursor.ron` triggers resume), and safe to
  interrupt. While a run is active, use `taskpolicy -b` (or stop it —
  checkpoint/resume is exact) whenever the machine is needed for heavy
  work.
- The first gate run targets G2 on the 200-game mirrored corpus.
- Fleet routing (add-compute-fleet): production-length runs dispatch
  through the experiments workflow
  (`.github/workflows/experiments.yml`) to a labeled runner instead of
  hand-launching on the interactive MacBook — decksearch chunks and MCTS
  budget rows to the `desktop` role, small sweeps and anchor-eval
  refreshes to the `nas` role. Training runs stay hand-launched for now
  (the runner is resumable; a training job type is not warranted until a
  training workflow exists). See the compute fleet section below.

## Gate record — first full batch (2026-12-18, task 6.2/6.3)

1,500 iterations (~17,000 episodes, ~10 h, 2 workers → 4 after the first
checkpoint), eval every 100 iterations on the 200-game mirrored corpus.
Real iterations count the resumed cursor (200) plus local iterations.

| Real iter | vs Random | vs Heuristic | Notes |
|---|---|---|---|
| 300 | 100% | 75% | G2 passed (first eval) |
| 400 | 100% | 75% | plateau |
| 500 | 100% | 86% | promoted |
| 600 | 100% | 74% | pool-adaptation dip |
| 700 | 100% | 86% | recovered |
| 800 | 100% | 85% | |
| 900 | 100% | 71% | deepest pre-peak dip |
| 1000 | 100% | **89%** | promoted — best checkpoint |
| 1100 | 100% | 86% | |
| 1200 | 100% | 85% | |
| 1300 | 92% | 83% | instability onset (vs-random dips) |
| 1400 | 100% | 85% | |
| 1500 | 93% | **37%** | G2 gate failed — entropy spiked to 1.26 |
| 1600 | 98% | 47% | recovering |
| 1700 (cap) | 100% | 69% | G2 passing again; checkpoint saved |

**Verdict (6.3):** G2 achieved — peak 89%, sustained 71–89% band for most
of the run, both gates passing at 8 of 13 evals — **with one documented
instability episode** (iterations ~1300–1400 of the local counter:
entropy spike to 1.26, vs-heuristic collapse to 37%, G2 gate failure).
The best-checkpoint retention preserved the 89% policy throughout; the
run recovered to 69% by the cap.

**Stabilization follow-ups for longer runs** (queued, not blocking):
per-iteration KL target tuning (the 0.05 guardrail caps single updates
but not accumulated drift), entropy-floor monitoring with early
warning, and SPRT-gated promotion instead of single-eval promotion.
The `best/` artifact (89% vs heuristic) is the carry-forward baseline
for the anchor evaluation and deck-search changes.

## Eval anchors (add-tournament-anchor-eval)

The standing success bar — "AI-built decks, played by the AI, ≥55%
against curated Set-1-era meta decks" — gets its first live measurement
here. Tournament decks from the sibling `lorcana-deck-builder` project's
inkdecks cache are imported into **committed eval anchors**
(`fixtures/eval-anchors/`) and face the policy in the eval harness,
piloted by the deterministic heuristic while the policy keeps its own
deck, in both turn orders. Anchors are evaluation-only: they never enter
the PPO buffer or the opponent snapshot pool.

### Provenance

- **Source**: `lorcana-deck-builder` inkdecks cache
  (`.data-cache/inkdecks/`), read one-way at import time by
  `lorcana-cli import-anchors` (design D1: the arena never depends on
  the sibling path; re-running the import as the cache grows is the
  refresh path).
- **Imported**: 2026-12-19, over the cache as of that date (3 deck
  files, all from the Lorcana HQ Constructed Tournament, 2023-08-09 —
  Set-1 launch era).
- **Result**: 3 anchors imported, 0 rejected. Decks: Mebibyte's
  Emerald/Steel aggro (60 cards), Franz's Amethyst/Emerald midrange
  (60), Steadfast's Amethyst/Ruby control (64). Legality validated
  through `FormatRules::standard()` + the committed infinity snapshot;
  identity = SHA-256 of the sorted definition/count list; re-import over
  an unchanged cache is byte-identical.
- **Corpus size note (design D6)**: three anchors is at the trust floor,
  but each anchor row below carries 100 mirrored games, so per-row rates
  have ±~10-point confidence intervals; the corpus grows as the sibling
  pipeline fills its cache and the import re-runs.

### Gate record — first anchor evaluation (2026-12-19, task 3.1)

`cargo run --release -p lorcana-nn --bin eval_anchors -- --games-per-anchor 50`
(100 mirrored games per anchor, seed 0xE0) against the promoted
iteration-1000 checkpoint (89% vs heuristic on the reference corpus;
this release-mode measurement re-measured 91% on the same harness).
The policy plays its training deck (first 15 definitions × 4 — design
D5's v1 note: AI-built decks arrive with the deck-search change, so this
measures the policy-vs-human-deck matchup, not yet the full success
bar).

| Anchor | Archetype | Games | Win % |
| --- | --- | --- | --- |
| Steadfast (Amethyst/Ruby) | Control | 100 | **98%** |
| Franz (Amethyst/Emerald) | Midrange | 100 | 78% |
| Mebibyte (Emerald/Steel) | Aggro | 100 | 57% |
| **Corpus** | — | 300 | **77.7%** |

**Verdict (3.1):** `vs_anchors` gate **PASSES** at 77.7% (bar: ≥55%),
not provisional (3 anchors). Every anchor clears the bar individually —
the aggro matchup (Mebibyte, 57%) is the closest. The untrained-model
baseline on this corpus has not been measured; the anchor corpus joins
the standing gate set from here (reports gain per-anchor rates and the
gate; training-runner evals load the committed corpus automatically).

## Methodology: rating and sequential comparison (add-search-and-deck-methodology)

Strength numbers come from one harness (`lorcana_arena::compare`): games
run through the same series driver for view-only and search agents, so
every rate below is produced by identical machinery. The seed stream is
fixed and reported; a *mirrored* comparison plays each seed twice with
the pilots swapped, cancelling first-player advantage exactly for
seat-independent agents.

### SPRT usage rules

- **SPRT answers pass/fail questions**: "is A stronger than B, at these
  error rates?" The decision (H1 = the `--elo1` bound holds, H0 = the
  `--elo0` bound holds, undecided) is a pure function of the win/loss
  sequence — exact binomial log-likelihood ratio, no draws (design D2).
- **Elo is for ordering and tracking**: the series report converts the
  measured win rate to an Elo difference with a Wald confidence
  interval. It describes *this corpus and this opponent*.
- **No cross-corpus comparison**: Elo differences measured on different
  seed streams, decks, or opponent sets are incomparable; a "rating"
  without its corpus is meaningless (design D3). For pass/fail gates,
  prefer the SPRT decision over eyeballing a rate.

### The `compare` subcommand

```sh
cargo run -p lorcana-cli -- compare --games 40 --seed 7 \
  --alpha 0.05 --beta 0.05 --elo0 0 --elo1 25 \
  --agent-a heuristic --agent-b random
```

Both seats pilot the same deterministic 60-card vanilla mirror deck, so
a comparison isolates the agents. `--agent-a/--agent-b` name the pilots
(`heuristic`, `random`, `tunable:<profile>` from
`fixtures/strategies/`, and `mcts:<sims>` below). The report is JSON:
decision, games played, wins/losses, the result sequence, final LLR
with its bounds, and the series Elo with its 95% interval. With the
default pair (elo0 = 0, elo1 = 25) a decisive series needs roughly 45
net wins — widen `--elo1` for small test corpora, keep 25 for real gate
questions.

## Tunable opponents (add-search-and-deck-methodology)

`StrategyWeights` parameterizes a weighted feature scorer over the
enumerated legal actions (design D4): per-action-kind base values
(`play`, `quest`, `challenge`, `ink`, `ability`, `end_turn`) plus
linear feature coefficients (`play_cost`, `quest_lore`,
`challenge_damage`, `ink_cost`) and `aggression`, which scales the risk
terms a challenge subtracts — a LOW aggression ignores the challenger's
own losses (all-in), a HIGH aggression avoids trades. Ties break by
enumeration order. A weighted sum cannot express the heuristic's
lexicographic cascade in general, so the legacy-equivalent vector's bar
is decision-distribution agreement on a shared corpus: on the smoke
corpus (seeds 400–403, vanilla mirror deck) the `legacy` vector's
chosen-action-kind distribution matches `HeuristicAgent`'s exactly
(total variation 0.0; a random baseline measures 0.49).

Mulligan and pending-choice decisions are outside the weights: every
profile shares the heuristic's fixed rules there (keep ≥3 inkable;
decline optionals).

### The profile family (`fixtures/strategies/`)

| Profile | Behavior | vs heuristic (12 mirrored games, elo1 100) |
| --- | --- | --- |
| `legacy` | the heuristic equivalent | 6-6, undecided (the behavioral baseline) |
| `all-quest` | quests whenever any character can, avoids inking | 6-6, undecided |
| `ink-rush` | inks every inkable card immediately, delays questing | 6-6, undecided |
| `aggro` | challenges whenever legal, ignores own losses | 6-6, undecided |
| `search-passive-0/1` | SPRT-promoted weight-search vectors | see the search record below |

On the vanilla mirror corpus the profiles play measurably different
games (the distribution test pins quest-gap 7.2 points and ink-gap 3.7
points between `all-quest` and `ink-rush`) but measure even against the
heuristic: the mirrored pairs split 1-1 and every SPRT stays Undecided.
The corpus is weak at separating pilots — behavior, not win rate, is
what the family demonstrably varies here, and richer corpora (the
anchor decks, the deck-search outputs) are where rates should spread.

`lorcana-cli compare --agent-a tunable:all-quest --agent-b heuristic`
plays any family member against any other agent. The weight search
(`lorcana_arena::strategy::weight_search`) hunts coordinate-ladder and
random candidates on a fixed corpus; a promotion requires an SPRT H1
decision against the current baseline vector at the configured error
rates, never a mere win-rate lead (design D4). The search is
deterministic per seed and corpus.

### Weight-search record

The multi-start search (passive, all-quest, ink-rush, aggro starts;
coordinate ladder {0, 2} plus 4 random candidates per start; gating =
12 mirrored games, elo0 0, elo1 100, α = β = 0.05, seed 2026; runner:
`cargo run --release -p lorcana-arena --example weight_search
[--write-fixtures]`) promoted two vectors from the passive start — both
12-0 over the gating corpus with SPRT H1, exported as
`search-passive-0.json` and `search-passive-1.json`. The all-quest,
ink-rush, and aggro starts promoted nothing: no candidate reached H1
over those baselines on this corpus. A promoted vector is significant,
not merely ahead — vectors that only led on measured win rate were
recorded and discarded.

## Synergy priors (add-search-and-deck-methodology)

`lorcana-cli mine-synergy` scans the sibling inkdecks cache (the same
one-way discipline and the same `cache-scan` helper the anchors importer
uses) and mines pairwise card co-occurrence counts and lift over the
registry's definitions, matched through the anchors importer's normalized
full-name index. Decks are deduplicated by their identity hash (the same
deck found twice — a deck file plus an embedded copy — counts once); a
card whose name matches no definition contributes no pairs and its skip
count lands in the artifact's corpus stats. Output:
`fixtures/synergy/pairs.json` — the top pairs by count and by lift,
definition-ID keyed, with corpus stats and a SHA-256 canonical content
hash (the deck search rebuilds the same canonical text and leaves fitness
unshaped on a hash mismatch or an absent file). Mining is deterministic
for a given corpus; a re-run over an unchanged cache is byte-identical.

### Mining record (2026-12-19, tasks 4.1–4.3)

`cargo run -p lorcana-cli -- mine-synergy` (defaults: `--top 40`,
`--min-count 2`) over the sibling cache as of that date:

- **Corpus**: 3 payloads scanned, 3 decks mined, 0 duplicated, 0 without
  matches, 0 skipped card instances — the same three Lorcana HQ
  Constructed Tournament decks the anchors change imported (the corpus is
  the anchors' trust floor; it grows as the sibling pipeline fills its
  cache and the import re-runs).
- **Top pairs**: every listed pair carries count 2 of 3 decks and lift
  1.5 — the maximum observable at this corpus size, reached by every
  pair whose two cards both appear in exactly the same two of the three
  decks (ties break by definition-ID order). The head of the list is the
  Amethyst/Emerald midrange cluster shared by the Franz deck and one
  other (`befuddle` × `elsa-snow-queen`, `befuddle` ×
  `friends-on-the-other-side`, …), then the Emerald/Steel cluster around
  `flynn-rider-charming-rogue`.
- **Signature combos are unobservable in this corpus**: the
  Beast+Sheriff+Bayou combo cannot be mined at all — the Sheriff and
  Bayou cards are not in the encoded Set-1/Set-2 catalog — and Jafar +
  A Whole New World do not co-occur (Jafar – Keeper of Secrets appears
  only in Steadfast's deck, A Whole New World only in Mebibyte's, so the
  pair counts 1-of-3 decks and falls under the `--min-count 2` floor).
  The mining *mechanics* are what this change validates; the combos are
  the acceptance check for when the corpus grows.
- **Interaction-graph overlap** (informational): the computed graph —
  typed-feature reactivity edges only (play/discard triggers reach any
  card, character-event triggers reach characters, Singer reaches songs,
  Support reaches characters; deliberately coarse, never rules text) —
  predicts 12 of the 27 listed pairs and misses 15. The predicted set is
  the `flynn-rider-charming-rogue` cluster (a `CardPlayed` trigger
  reacts to every card); the unpredicted set is same-archetype co-picks
  (`befuddle` × `elsa-snow-queen`) the coarse kind-reactivity model
  does not represent — the known limitation of a structural graph
  against real human deckbuilding.

## MAP-Elites deck search (add-search-and-deck-methodology)

`crates/lorcana-decksearch` evolves legality-valid decks across a grid of
behavioral descriptors (design D6's 2026-12-18 behavioral-first
revision): pace / aggression proxy, control density, and curve position,
each banded into 4 equal-width intervals (64 cells) over its measured
range (pace 0.15–0.65, control density 0.05–0.40, mean cost 2.0–5.5;
values outside clamp into the end bands — see § Descriptor reachability,
archive schema 2). The descriptors are
computed from typed card features through the strategy classifier's
measures in `lorcana-encoding` — composition-based, rotation-proof; ink
pair and strategy label ride on cells as *metadata*, never keys.

- **Fitness**: win rate over a fixed-budget mirrored game set against the
  *fitness-opponent suite* (the reference heuristic plus the tunable
  profiles from `fixtures/strategies/`; named a suite, never a pool, to
  avoid colliding with the training lever's snapshot pool). The genome's
  seat is piloted by the reference heuristic; every opponent pilots the
  deterministic vanilla reference deck (four copies each of the
  registry's vanilla definitions, characters first, to 60). Game seeds
  derive from (run seed, genome hash, opponent, game index), so fitness
  is a pure function of those and independent of thread count.
- **Mutations** (the taxonomy, all repaired through `FormatRules` +
  the infinity snapshot with bounded propose-validate-retry): add random,
  remove (topped back up — a bare removal below 60 can never validate),
  same-cost-band swap, curve shift, ink swap, copy-weight adjust.
  Exhaustion is reported as a skip; no illegal deck is ever emitted
  (property-tested).
- **Init population**: the anchors corpus (`fixtures/eval-anchors/`)
  when present, then basin-stratified random decks (one biased draw per
  strategy basin) to the population target — design D6's "seed every
  basin".
- **Strategy classifier** (design D6's 2026-12-18 note, task 5.6): an
  ordered rule cascade over the behavioral measures — combo (win-con
  concentration, plus a high-lift-share clause when synergy priors
  exist) → disruption (discard share) → control (density high, pace
  low) → aggro (pace high, curve low) → ramp (accel share high, curve
  high) → tempo/midrange (residual, split at the standing pace median).
  Thresholds are hand-documented public constants in
  `lorcana-encoding/src/strategy.rs`, deterministic per decklist,
  wasm-clean, and each rule is test-pinned on a constructed profile.
  Threshold calibration against the human-labeled anchors is queued
  until the corpus grows past its current trust floor of 3 decks.

### Warm-start and chunking (`--init-archive`)

`lorcana-decksearch --init-archive <previous>/archive.json` seeds the
population from a previous archive's elite genomes instead of the anchors.
Fitness is re-evaluated at the current budget (same run seed and budget
reproduce the old scores, so chunking never loses the earlier best), and
the generation counter continues: the previous export's
`generation_offset` plus the generations it ran becomes this run's
offset. Warm genomes are recorded at the offset, children at
`offset + 1 …`, and the new `archive.json` carries `generation_offset` so
a third chunk resumes correctly. The field is omitted when zero, so a
fresh run's JSON is unchanged. The offset is also mixed into the mutation
RNG stream so a chunk does not replay the previous chunk's draws, which
means chunked and unchunked runs agree within tolerance, not bit for bit.

An absent `--init-archive` file initializes fresh, exactly as without the
flag; a file that exists but cannot be used (unparseable, unknown schema,
bad definition ID) is an error rather than a silent restart. This is what
lets a long search be split into chunks and resumed after an interruption.

### Fitness throughput (2026-12-21)

Profiling one fitness game (release, 1 thread) put about 92% of the time in
`enumerate`, which probes every candidate action on a `TurnMachine` clone;
each clone deep-copied the whole card catalog. `GameState.definitions` is now
an `Arc` (copy-on-write in `add_definition`), and `lorcana_arena::run` skips
telemetry through a shared loop with `run_recorded`. The default search
(6 generations, population 12, budget 2, 16 threads) went from about 6.5 min
to about 26 s with a byte-identical `archive.json`. The search is CPU-bound
game simulation (heuristic and tunable agents), so a GPU backend does not
apply to it; it only matters for the PPO update step in `lorcana-nn`.

### First-search record (2026-12-19, task 5.5)

`target/release/lorcana-decksearch --generations 6 --population 12
--budget 2 --threads 4 --seed 2026 --out runs/decksearch-1` (release,
`taskpolicy -b`; wall ~30 min under background QoS). Configuration: 7
fitness opponents (heuristic + the six `fixtures/strategies/` profiles) ×
2 mirrored games per opponent = 28 games per genome; synergy shaping on
(the committed pairs.json, 27 high-lift pairs). Init population: the 3
anchors plus basin-stratified random decks to 12; 6 generations × 12
mutation children → **84 evaluations, 0 skipped mutations** (every
mutation repaired within the retry bound).

**Archive spread: 9 of 64 cells occupied** — pace bands 3 of 4, control
bands 3 of 4, curve bands 2 of 4 (curve bands 0 and 3 empty: every elite's
mean ink cost lands in [2, 5)). D9's coarseness question reads as: three
banded composition descriptors are *not* over-fine — a 12-deck population
explores under a sixth of the grid, and the empty aggro/ramp/combo
basins say the init biases need stronger pulls (or gameplay-measured
descriptors) before the grid fills.

| Cell (pace × control × curve) | Strategy | Fitness | Elite shape (top copies) |
| --- | --- | --- | --- |
| 2 × 0 × 1 | Tempo | **0.576** | Amethyst/Emerald, 23 distinct: Cruella ×4, Megara ×4, Olaf ×4, Tamatoa ×4 |
| 1 × 2 × 1 | Disruption | 0.485 | Emerald/Steel, 17 distinct: A Whole New World ×4, Beast's Mirror ×4, Cheshire Cat ×4, Flynn ×4 |
| 1 × 0 × 1 | Midrange | 0.255 | Amber/Emerald, 38 distinct: John Silver ×3, Simba ×3, Stampede ×3 |
| 0 × 1 × 1 | Control | 0.255 | Sapphire/Steel, 43 distinct: Work Together ×4, Smash ×3 |
| 0 × 1 × 2 | Control | 0.117 | Amethyst/Ruby, 21 distinct: Be Prepared ×4, Befuddle ×4, Dragon Fire ×4 |

(4 more Midrange cells fill the grid's low-fitness floor, 0.107–0.255.)
Fitness carries the synergy-shaping bonus, so the AWN+Flynn disruption
elite's 0.485 includes up to +0.05 of shaping on top of its 28-game win
rate. Every elite holds exactly 60–63 copies across ≤2 inks, exports in
the anchors fixture's decklist shape, and passes `TurnMachine::setup`
(tested); two consecutive runs produced identical archives
(determinism-per-seed).

The honest caveats: fitness games are heuristic-piloted (the genome seat's
pilot is fixed), the opponent suite pilots the vanilla reference deck, and
28 games per genome carry a ±~18-point confidence interval — these elites
are a *spread* measurement, not a strength claim. Production runs (more
generations, population, and budget; strategy-targeted search mode) are
the next change's work, per design D8's scope boundary (no surrogate
fitness until archive evaluations accumulate).

### Descriptor reachability (2026-12-21, `widen-decksearch-cells` tasks 1.1–1.3)

`lorcana-decksearch --probe DECKS [--seed N] [--archive P,C,K]` skips the search and prints where sampled legal decks fall under the grid's bands. The sample is the search's own deck sources: basin-biased random decks (every basin, so the aggro and control extremes are included) plus four mutation steps from each, every deck measured. Deterministic per seed.

Set-1/Set-2 catalog, `--probe 300` (1,498 decks, seed 2026), default 4×4×4 grid:

| descriptor | min | p5 | p50 | p95 | max | bands (4) occupied |
|---|---|---|---|---|---|---|
| pace | 0.135 | 0.164 | 0.286 | 0.595 | 0.672 | `[497, 765, 236, 0]` |
| control density | 0.033 | 0.133 | 0.233 | 0.367 | 0.450 | `[848, 650, 0, 0]` |
| mean cost | 1.850 | 2.117 | 3.600 | 5.450 | 5.967 | `[18, 1105, 375, 0]` |

The sample reached **11 of 64 cells (17%)**; four of the twelve bands (pace 3, control 2 and 3, curve 3) are structurally unreachable. The first production run's 9 occupied cells were therefore close to the ceiling of this grid, not a budget shortfall: more generations cannot fill bands no legal deck can land in. The cause is the fixed normalization — pace and control density are banded over the full `[0, 1]` although decks stay under about 0.67 and 0.45, and the curve is banded over `[0, 8]` although mean cost stays under about 6. By design D1's rule (calibrate when fewer than 75% of cells are reachable) the change proceeded to calibration.

**Calibration (task 2.1).** Each descriptor is now banded over a named range — `PACE_RANGE` 0.15–0.65, `CONTROL_RANGE` 0.05–0.40, `CURVE_COST_RANGE` 2.0–5.5 — chosen from the measured 5th–95th percentile span rounded outward to tidy values (outside values clamp into the end bands). Ranges are constants, not per-run quantiles, so archive keys keep one meaning across runs and warm-start chunks. The archive schema is **2**; a schema-1 archive keys a different grid and `--init-archive` rejects it. Re-probing the same 1,498-deck sample on the calibrated grid: bands pace `[687, 563, 56, 191]`, control `[170, 563, 503, 261]`, curve `[253, 627, 357, 260]` — every band reachable — and **29 of 64 cells** reached (up from 11). The rest of the 3-D grid is out of reach because the descriptors correlate (pace tracks curve: cheap decks are fast), so "reachable cells" is well under 64 even on a perfect grid; the re-run (task 4.1) reports occupied against this reachable count.

**Spread against reachable cells (task 3.1).** The archive's `spread` now carries `reachable_cells` next to `occupied_cells` and `total_cells`. The runner probes 200 decks on the run's grid (its own seeded stream — it never changes the search) and reports the union of the probed cells and the occupied cells, so occupied never exceeds reachable. It is a **lower-bound estimate** that tightens with probe size (a 120-deck probe reached 26 cells, a 300-deck one 29). A search with `reachability_decks` of zero omits the field, and its export is byte-identical to before. The CLI prints `occupied/reachable`.

**Re-run on the calibrated grid (2026-12-21, task 4.1).** Seed 2026, population 16, budget 8, 16 threads, CPU; same settings as the first production run except the generation count.

| run | generations | evaluations | wall time | occupied / total | occupied / reachable | bands (pace/control/curve) | strategies |
|---|---|---|---|---|---|---|---|
| first production run (old grid) | 8 | 143 | 169 s | 9 / 64 | n/a | 3 / 3 / 2 | 4 |
| calibrated | 8 | 144 | 170 s | 15 / 64 | 15 / 27 (56%) | 4 / 4 / 4 | 5 |
| calibrated | 24 | 400 | 447 s | 19 / 64 | 19 / 27 (70%) | 4 / 4 / 4 | 5 |

Calibration took the same budget from 9 to 15 cells and filled every band; tripling the generations adds 4 more (19). Best fitness by strategy at 24 generations: Aggro 0.580 (2 cells), Tempo 0.509 (2), Midrange 0.336 (10), Control 0.241 (4), Disruption 0.431 (1). The probe adds no measurable runtime (170 s vs 169 s).

Reading it: with the grid right, spread is now limited by budget and by the reachable set (27 cells by a 200-deck probe, a lower bound — it grows with probe size), not by the bands. Midrange fills most cells because the mutation operators random-walk around it; Disruption stays at one cell. If more spread matters, the next levers are a longer run or targeted mutation toward unoccupied reachable cells, not further band changes.

## Information-set MCTS (add-search-and-deck-methodology)

`lorcana_arena::mcts::MctsAgent` is a **search agent with machine
access** (design D5): the series runner hands it the machine at the
decision point through the `SearchAgent` plug point, and the view-only
`Agent` trait is unchanged for ordinary agents. Each simulation
re-determinizes the position: every hidden card of *both* seats (hidden
hands, deck order, hidden inkwell faces) is re-sampled from that seat's
known decklist minus what the root view shows as observed — the agent
never reads a hidden identity outside its own determinizations, and the
redaction test records and audits the samples. Hidden inkwell slots
sample from the pool's inkable subset. The tree is single-tree ISMCTS
with UCT selection over the arena's probe-verified enumeration; the
root decision takes the highest-average-reward root-legal edge (visit
counts are too diffuse to rank actions at small budgets); budgets
(simulations, optional wall clock) are enforced loudly.

Rollouts are optimistic heuristic steps by default (`play most
expensive affordable → quest → ink → end`), one submit per step instead
of a full probe enumeration; the uniform-legal policy is kept for
measurement (`--rollout uniform`). The D9 rollout measurement (2 games,
100 simulations, tactical corpus, seed 911): heuristic-guided **2-0**,
uniform 1-1 — the heuristic-guided default ships.

### Budget–strength table

Corpus: the *tactical mirror deck* — 4 copies each of five encoded
removal actions (fire-the-cannons, smash, grab-your-sword,
let-the-storm-rage-on, launch) plus vanilla characters to 60 — removal
timing is where look-ahead separates pilots. Opponent: the reference
heuristic piloting the same deck; seeds 911–… unmirrored (MCTS in seat
0); release builds under `taskpolicy -b`; root decision = average
reward; rollouts heuristic-guided.

| Simulations/decision | Games | MCTS wins | Notes |
| --- | --- | --- | --- |
| 32 | 4 | 0-4 | visit counts too diffuse; below the useful floor |
| 100 | 4 | **3-1** | the recommended eval budget |
| 500 | 2 | 2-0 | ~20 min/game wall clock |
| 2000 | 2 | 2-0 | ~4 h/game wall clock; same command as the rows above |

On the *vanilla* mirror deck (no abilities) the same search measures
even against the heuristic (4-4 at 100 simulations over mirrored
seeds): a 4-copy vanilla curve gives look-ahead nothing to exploit.
Corpora for strength claims must therefore say which deck they used —
a search advantage only exists where the position rewards it.

**Recommended eval budget: 100 simulations per decision** on this
hardware — the smallest budget that beats the heuristic on the tactical
corpus, ~2–3 min per game in release. The head-to-head test
(`mcts_defeats_the_heuristic_head_to_head`, release-only) pins the 100
simulations/decision row.

## The trained model as a seat agent (`add-trained-agent-facade`)

The trained play policy runs inside the wasm facade as a seat agent, so the
web client can offer it next to the heuristic. The pieces:

- **Weights** — the promoted inference checkpoint lives at
  `crates/lorcana-nn/assets/trained/model.bpk` with its manifest
  (`trained.json`: checkpoint identity, iteration, evaluation summary).
  `runs/` stays ignored; promoting a new best is an explicit commit of the
  556 KB inference artifact (the 1.1 MB optimizer state never leaves
  training).
- **Loading** — `artifact::load_from_bytes` / `load_embedded` verify the
  artifact's embedded vocabulary hash and feature/schema versions against
  the runtime before applying weights; a mismatched model refuses to load
  with a diagnostic naming both sides. The wasm path is burn Flex (the
  wasm-verified backend); `lorcana-nn` is covered by
  `scripts/check-wasm.sh`.
- **The agent** — `lorcana_nn::TrainedAgent` (name `trained`) owns its
  driver and encoder and decides by deterministic argmax, mirroring
  `eval::PolicyAgent` without the borrows.
- **The facade** — `Session::set_agent_model(player, weights)` verifies and
  attaches the model; `set_agent(player, "trained")` re-attaches from the
  last delivered weights (and fails loudly when none were delivered).
  Facade-vs-native parity is asserted in
  `crates/lorcana-wasm/tests/parity.rs` (`the_trained_agent_matches_the_native_runner`).

### Promotion flow

1. Training writes a new best under `runs/<run>/best/` (never committed).
2. Promote: copy `model.bpk` to
   `crates/lorcana-nn/assets/trained/model.bpk`, update `trained.json` with
   the checkpoint identity and evaluation summary, commit.
3. The client's next sync exports the model alongside the catalog and its
   pin bump ships it.

### Measured client bundle cost

Measured with the pinned toolchain (wasm-pack release, post-wasm-opt): the
client's `lorcana_wasm_bg.wasm` grew from 2,070,009 bytes to 41,466,685
bytes (~20×) when `lorcana-nn` and its burn Flex backend joined the facade;
gzip takes the same artifact from ~0.6 MB to ~10.6 MB. The bulk is burn's
Flex backend infrastructure, not the 556 KB model, and survives wasm-opt —
feature-scoping (the original contingency) does not apply.

**Accepted trade-off: the trained model ships as a lazy, optional download.**
The main engine wasm stays at its current size; the client fetches the
exported model (`public/models/trained.bpk`) only when a player seats the
trained agent, with a visible download indicator. The model is served
gzipped (~10.6 MB) from the same Pages origin. Revisit if burn's wasm
output shrinks in a future version.

## Compute fleet (add-compute-fleet)

The fleet routes long jobs off the interactive machine through one
parameterized dispatch workflow (design D1/D2). The runners are GitHub
self-hosted, labeled by role; a job requests a role's label and
`.github/workflows/experiments.yml` routes accordingly. Cross-machine
results are trusted without ceremony because fitness and evaluation are
deterministic per seed (the determinism contract above) and any
fleet-produced strength claim promotes through the SPRT comparison
(design D5) — no trust in wall-clock anecdotes. Security posture,
accepted for a personal single-user repo (design D1): a self-hosted
runner executes workflow code on the host, which is the standard
personal-fleet setup on a private repo whose only committer is the
owner.

### The fleet

| Node | Hardware | Label | Role |
| --- | --- | --- | --- |
| Windows desktop | Ryzen 5 5600, 32 GB, RX 6800XT | `desktop` | sustained work: production decksearch, MCTS budget rows, the Vulkan spike; training runs hand-launched here until a training job type exists |
| UGREEN NAS | Intel N100 (4 cores), existing Docker stack | `nas` | patient queue: synergy re-mining, small sweeps, anchor-eval refreshes; CPU-capped container so it never starves the NAS's other duties |
| MacBook | Apple Silicon | — (interactive) | development, evals, the standing gate runs; no runner |
| GitHub Actions ubuntu-latest | hosted | — | the CI gates (`ci.yml`) and the experiments workflow's runner guard |

Measured throughput per node fills in as fleet runs accumulate (the
benchmark record above carries the MacBook numbers; task 4.2).

### Setup runbook — Windows desktop (label `desktop`)

1. **Prerequisites**: Git for Windows (it also provides the bash shell
   the workflow's steps run under), Rust via rustup (`stable`,
   default profile), then a fresh clone of the repository.
2. **Register the runner**: GitHub → repository Settings → Actions →
   Runners → New self-hosted runner → Windows x64. Download and extract
   `actions/runner`, then from the extracted directory:

   ```powershell
   ./config.cmd --url https://github.com/bjorvack/rust-lorcana-core --token <TOKEN> --labels desktop
   ```

   The registration token is minted in that same settings page (or via
   `POST /repos/{owner}/{repo}/actions/runners/registration-token`) and
   expires after about an hour — mint it at registration time. The
   `--labels desktop` flag is what routes the experiments workflow here
   (the runner also carries the built-in `self-hosted` label).
3. **Service vs manual start (design D6, decided at install)**:
   `./run.cmd` runs the runner for the current session only — right for
   the first bring-up and the trivial-dispatch verification;
   `./svc install` (or `./config.cmd --runasservice` at registration)
   registers a Windows service that auto-starts on boot and runs without
   anyone logged in — right once the overnight queue is trusted. The
   D6 decision (manual vs service) is recorded here when task 1.1
   completes the install.
4. **Verify**: the runner shows Idle in Settings → Actions → Runners;
   then dispatch the experiments workflow with `runner_label = desktop`
   and the cheapest job (a small `sprt-compare`, a few games).

### Setup runbook — NAS (label `nas`, Docker, CPU-capped)

The NAS already runs a Docker stack, so the runner ships as one more
container (design D6): the runner image plus a thin layer with Rust (the
repository self-contains everything else — clone and build happen in the
job).

1. **Runner image**: derive from `myoung34/github-runner:latest`
   (Debian + the actions runner) and add rustup:

   ```dockerfile
   FROM myoung34/github-runner:latest
   RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
     | sh -s -- -y --default-toolchain stable --profile minimal
   ENV PATH="/home/runner/.cargo/bin:${PATH}"
   ```

2. **Registration + CPU cap** (docker compose):

   ```yaml
   services:
     runner:
       build: .
       restart: unless-stopped
       environment:
         REPO_URL: https://github.com/bjorvack/rust-lorcana-core
         RUNNER_TOKEN: <TOKEN> # same minting path as the desktop's (expires ~1 h)
         RUNNER_NAME: nas
         RUNNER_LABELS: nas
       # The patient queue shares the NAS with everything else it does:
       # cap the container well under the four cores (design D1).
       cpus: 2.0
       mem_limit: 4g
   ```

   For unattended re-registration after token expiry, the image also
   accepts an `ACCESS_TOKEN` (a fine-grained PAT with repository
   Actions administration) instead of `RUNNER_TOKEN` — the human's call
   which to run, the same open-questions pattern as design D6. The cap
   sizes (`cpus`, `mem_limit`) are the human's final call too; the
   workflow's `threads` input (0 = host default) exists so dispatches
   can match whatever the cap is set to.
3. **Verify**: the same trivial dispatch with `runner_label = nas`, and
   confirm the cap holds (`docker stats`) while the job builds.

### The experiments workflow

Dispatched from the Actions tab (the file must be on the default
branch). One job type per dispatch, routed to the chosen runner label.
Behavior worth knowing:

- **Guard**: a first job checks the repo's runner list and fails cleanly
  with a pointer to these runbooks when no online runner carries the
  label — a dispatch never queues silently forever.
- **Concurrency**: one queue per runner label. Two dispatches aimed at
  the same machine run back-to-back (deliberately *not*
  cancel-in-progress — a six-hour decksearch chunk must survive a stray
  dispatch).
- **Results**: every job uploads a
  `results-<job_type>-run<id>` artifact and commits the result JSONs
  plus an `inputs.json` provenance record to the `runs` results branch
  (bot commit, `[skip ci]`), one directory per run — the archive history
  lives in git (design D2).

Inputs and their per-job-type interpretation:

| Input | anchor-eval | sprt-compare | decksearch | mcts-rows |
| --- | --- | --- | --- | --- |
| `seed` | eval seed | series seed | search seed | row seeds |
| `games` | games per anchor (mirrored → ×2) | max games | — | games per row |
| `budget` | — | — | fitness games per opponent | — |
| `generations` / `population` | — | — | search shape | — |
| `threads` | — | — | worker cap (0 = host default) | — |
| `agent_a` / `agent_b` | — | the two agent specs | — | fixed `mcts:<budget>` vs `heuristic`, unmirrored (the budget-strength methodology above) |
| `elo0` / `elo1` | — | SPRT bounds (error rates fixed at 0.05) | — | — |
| `mcts_budgets` | — | — | — | comma-separated simulations/decision, one compare row each |
| `checkpoint_path` / `checkpoint_run_id` / `checkpoint_artifact` | checkpoint source — a host path, or a previous run's artifact (default name `checkpoint` holding `model.bpk`); gitignored per D6 | — | — | — |
| `init_archive_run_id` | — | — | warm-start chunk from a previous decksearch run's results artifact (design D3; requires the `--init-archive` flag from task 3.1) | — |

SPRT jobs follow the usage rules documented above (pass/fail decisions,
Elo only within one corpus); the fleet's promotion path is the same SPRT
comparison as everything else (design D5).
