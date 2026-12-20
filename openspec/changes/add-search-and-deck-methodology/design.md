# Design

## D1 — dependency direction

`lorcana-decksearch` depends on arena/cards/core/encoding. Arena gains
rating, the tunable agent, and MCTS — all agent-side concerns. Nothing in
core/cards/encoding learns about any of this. The training loop
(`lorcana-nn`) is untouched; SPRT and Elo are consumed by eval harnesses
and runner scripts, not by the trainer.

## D2 — SPRT for win/loss only, exact binomial LLR

Lorcana has no draws, so the likelihood under H0 (true win rate
corresponding to Elo0) vs H1 (Elo1) is binomial; the log-likelihood
ratio accumulates exactly over the game sequence with no normal
approximation. Bounds: `log(beta/(1-alpha))` … `log((1-beta)/alpha)`.
Defaults follow the standard pair (alpha = beta = 0.05, elo0 = 0,
elo1 = 25) but are constructor arguments. The decision is a pure
function of the game-result sequence — deterministic and replayable.

## D3 — Elo is a scale, not a truth claim

Series-level ratings use the MLE win-rate → Elo-difference conversion
(`-400·log10(1/w − 1)`), reported with a Wald confidence interval; the
incremental K-factor update exists for running ladders. Ratings compare
agents *under a fixed corpus and opponent set*; the docs state that
cross-corpus Elo comparisons are meaningless. SPRT is preferred for
pass/fail questions; Elo is for ordering and tracking.

## D4 — the tunable agent scores features, not fixed priorities

`HeuristicAgent` hard-codes a priority order. `TunableAgent` scores each
enumerated legal action as a weighted feature sum — quest candidate:
its lore + `quest_weight`; challenge candidate: expected damage trade
vs defender damage/willpower + `challenge_weight`; ink candidate:
card cost + `ink_weight`; minus `aggression × (risk terms)`; ties break
by enumeration order. Extreme weight vectors produce real personalities
(all-quest tempo, all-in aggression, ink-rush), which the tests pin.
`weight_search` runs coordinate + random search over weight vectors,
scoring each by win rate on a fixed corpus via the SPRT-gated compare —
a promoted weight vector must beat the baseline with SPRT significance,
not noise. Equivalence caveat: a weighted sum cannot express the
heuristic's lexicographic priority cascade in general, so the
legacy-equivalent vector's bar is decision-distribution agreement on a
shared corpus, not exact per-decision equality.

## D5 — ISMCTS with decklist-fair determinization

Per simulation, the hidden opponent hand is sampled from the opponent's
known decklist minus cards observed out of it (open-list determinization
— standard for engine-backed evaluation, and honest: the agent sees
exactly what a human with the decklist sees). Single-tree ISMCTS with
UCT selection over the arena's enumeration, random rollout capped by
depth, reward = terminal ±1 from the root seat's perspective. Budget
(simulations and wall-clock) is enforced loudly. The MCTS agent never
reads hidden card identities — determinization samples definitions, and
the redacted-view boundary (Phase-1 spec) is untouched. The MCTS agent is a
**search agent with machine access** — the runner hands it a machine
clone and the redacted root view (search is impossible from a redacted
view alone, which cannot be re-simulated). The view-only `Agent`
boundary for ordinary agents is unchanged; eval/benchmark gain a
separate search-agent plug point.

## D6 — MAP-Elites: quality-diversity over decks

Archive = grid over behavior descriptors; initial descriptors: mean ink
cost (banded) × character fraction (banded). Each cell holds its best
genome (deck) by fitness = win rate over a fixed-budget game set vs the
configured fitness-opponent suite (tunable profiles + heuristic +
policy snapshots when present; deliberately named a *suite* to avoid
colliding with the training lever's snapshot pool). Mutations (drawn from the taxonomy, all
legality-repaired through `FormatRules` — propose, validate, retry with
a bounded retry): add random legal card, remove a card, swap a card for
a same-cost-band card, shift the curve (cheaper/pricier swap), swap an
ink (re-aim the deck's ink pair), copy-weight adjust. Init population:
seeded from the anchors corpus when present (fixtures/eval-anchors),
else legality-valid random decks. Everything is seeded and
deterministic; the archive exports as JSON plus arena-playable
decklists.

**2026-12-18 descriptor revision (research-informed, then behavioral-first
per human decision):** research into the real archetype taxonomy
(lorcana.gg Into-the-Inklands Week-1 report: 11 named archetypes — ink
pair + strategy label + signature cards) confirmed that *named
archetypes drift every meta* and hold little durable value as archive
keys. The descriptors are therefore **behavioral** — computed from the
typed card features, rotation-proof by construction:

- **pace / aggression proxy**: cheap-character density and lore-per-cost
  efficiency of the character suite (how fast does this deck threaten lore?)
- **control density**: fraction of the deck whose effects disrupt
  (banish/damage/discard/return ops in the typed AST)
- **curve position**: mean ink cost (already planned)

Ink pair and archetype names are recorded as *metadata* on archive
entries — useful for humans reading the archive, never as grid keys. A
future refinement may add gameplay-measured descriptors (observed
lore-per-turn from telemetry) once archive evaluation runs produce
them; composition-based descriptors are the v1. The synergy miner's
signature-combo acceptance test is unaffected: mechanical combos
(Beast+Sheriff+Bayou, Jafar+AWN) are stable ground truth for mining
correctness even though archetype *names* drift. Tunable strategy
profiles are likewise named by their behavioral configuration, not by
archetype labels; any resemblance of a found config to a named
archetype is a post-hoc observation, not an archive key.

**Strategy assignment — behavioral features → structural label
(2026-12-18):** the behavioral axes double as a deterministic
classifier. Every deck receives one structural strategy from an ordered
rule cascade over rotation-proof measures:

1. **Combo** — win-condition concentration high: copy concentration
   among win-con characters, and (when the synergy priors exist) share
   of the deck inside high-lift clusters
2. **Disruption** — discard-operator share of the deck high
3. **Control** — control density high while pace is low
4. **Aggro** — pace high while the curve is low
5. **Ramp** — cost-reduction/extra-ink effect share high while the
   curve is high
6. **Tempo/Midrange** — the residual; labeled by which side of the pace
   median it sits on

Thresholds ship hand-documented and calibrate against the anchor corpus
once it exists — human-labeled tournament decks are the ground truth
the thresholds must reproduce. The classifier lives in
`lorcana-encoding` beside the features it reads (serde-only,
wasm-clean, deterministic per decklist). Consumers:

- **MAP-Elites**: strategy as cell metadata plus stratified
  initialization (seed every basin so the search explores all of them)
- **Eval harness**: per-strategy win-rate breakdown — the report stops
  saying "75% overall" and starts saying "70% vs Control, 40% vs
  Disruption", which is actionable
- **Deck search**: strategy-targeted search mode ("evolve the best
  deck inside the Control basin")
- **Tunable profiles**: each profile targets one strategy basin

Gameplay-measured reclassification (observed lore-per-turn trajectory
from telemetry instead of composition) is the v2 refinement.

## D7 — synergy priors are mined, hashed, and consumed optionally

`mine-synergy` scans the sibling inkdecks cache tree (the same one-way
import discipline as the anchors change; a shared cache-scan helper
lands with whichever importer merges first) and computes per-card-pair
co-occurrence counts and lift over the corpus. Output:
`fixtures/synergy/pairs.json` (top-K by count and by lift, definition-ID
keyed, corpus stats + content hash). Consumers: the deck search adds an
optional synergy term to fitness when the file is present (absent file
= unshaped fitness, no error), and a comparison report lists which
mined pairs the computed interaction graph already predicts. Mining is
deterministic for a given corpus.

## D8 — scope boundaries

No policy distillation runs (IS-MCTS ships as an agent + tool;
distillation is its own change), no league (Phase 4), no surrogate
model in the deck-search fitness (fixed-budget games only; the
surrogate arrives once a corpus of archive evaluations exists), no
changes to the training loop.

## D9 — open questions carried into tasks

- MCTS rollout policy: uniform-legal vs heuristic-guided (T3.1 decides
  with a small measurement).
- MAP-Elites descriptor set: the two initial descriptors may be too
  coarse; T5.2 records the archive's spread and informs whether a third
  descriptor (e.g. removal density) joins.
- Weight-search corpus size vs SPRT false-negative rate (T2.2).

## Implementation notes (2026-12-19, groups 1–3)

Recorded during implementation; none narrow scope, all pin
interpretations the specs left open.

1. **D4 aggression direction (2.1).** `aggression` multiplies the risk
   terms a challenge score subtracts (expected self-damage plus the
   banished challenger's lore-plus-cost value). LOW aggression tolerates
   own losses (all-in), HIGH aggression avoids trades — the literal
   `minus aggression × (risk terms)` reading of D4.
2. **D4 weight dimensions (2.1).** The enumeration contains actions D4's
   list does not name scores for: playing cards, activating abilities,
   ending the turn. `StrategyWeights` therefore carries explicit base
   values (`play`, `ability`, `end_turn`) and linear coefficients
   (`play_cost`, `quest_lore`, `challenge_damage`, `ink_cost`) beside
   D4's named quest/challenge/ink/aggression terms. Ties break by
   enumeration order throughout.
3. **Legacy-equivalence level (2.3).** The `legacy` vector reproduces
   the heuristic's chosen-action-kind distribution exactly on the smoke
   corpus (total variation 0.0 over seeds 400–403, both seats); per-
   decision (kind, index) equality does *not* hold in general — the D4
   caveat is load-bearing, and the test pins the distribution, not
   per-decision equality.
4. **Determinization scope (3.1).** Every hidden card of *both* seats is
   resampled per simulation (hands where hidden, deck order, hidden
   inkwell faces) from that seat's decklist minus what the root view
   shows as observed — own-deck order is hidden information too, and
   resampling it keeps simulated draws honest. Hidden inkwell slots
   sample from the pool's inkable subset (a card in an inkwell is
   inkable by construction); a decklist that understates the actual
   cards falls back to sampling the full decklist.
5. **Rollout policy (D9/T3.1).** Both policies are implemented
   (`RolloutPolicy::Uniform` and `::Heuristic`); the default is
   heuristic-guided optimistic steps (play most expensive affordable,
   then quest, then ink, then end) — probing is skipped in rollouts: a
   guessed action is submitted and a rejection falls back to ending the
   turn, making a rollout step cost one submit instead of a full
   enumeration. The D9 measurement record lands with the budget table.
6. **Root decision rule (3.1).** The chosen root action is the
   root-legal edge with the highest average reward, then most visits,
   then enumeration order — not the classic most-visited robust child:
   at small budgets visit counts are too diffuse to rank actions (every
   root action gets exactly one expansion visit), and the rollout
   averages are the only signal the search has.
7. **Mulligan and pending-choice decisions** are outside both the
   strategy weights and the search tree: mulligans reuse the heuristic's
   keep rule and pending choices decline optionals / take the first
   enumerated answer, identically for every profile and the MCTS agent.
8. **Head-to-head test is release-only (3.3).** One 100-simulation game
   costs ~25 min in a release build and hours in debug, so
   `mcts_defeats_the_heuristic_head_to_head` carries
   `#[cfg_attr(debug_assertions, ignore = ...)]` and the debug gate
   skips it; the recorded CLI row (seeds 911–914, 3-1) and the release
   test run are the evidence. Corpus: the *tactical* mirror deck (five
   encoded removal actions + vanilla characters) — the vanilla mirror
   corpus measures even (4-4 at 100 simulations) because a 4-copy
   vanilla curve gives look-ahead nothing to exploit; strength claims
   must name their deck.
9. **Measurement registry parity.** The `compare` CLI loads the catalog
   leniently over every per-set printings file (the CLI's existing
   behavior), and the head-to-head test builds the same lenient catalog
   so the test and the recorded rows play identical games; the other
   arena test fixtures keep the strict Set-1-only registry.

## Implementation notes (2026-12-19, groups 4–5)

Recorded during implementation; none narrow scope, all pin
interpretations the specs left open.

10. **Interaction graph (D7/4.1).** "The computed interaction graph" is
    a coarse typed-feature reactivity graph computed from
    `lorcana_encoding::definition_families`: play/discard triggers reach
    any card, character-event triggers reach characters, `Singer`
    reaches songs, `Support` reaches characters. Deliberately
    conservative (it predicts archetype-level reactivity, not
    named-card references); the overlap summary exists to make its
    coverage against real human decks measurable.
11. **Remove-mutation repair (D6/5.2).** A bare removal below the
    deck-size minimum can never validate, so `remove` repairs by topping
    the deck back up with a random legal card after removing one copy —
    the same propose-validate-retry contract, and the deck size stays
    legal by construction.
12. **Fitness pilots (D6/5.1).** The genome seat is piloted by the
    reference heuristic; each fitness-opponent suite member pilots the
    deterministic vanilla reference deck (4 copies each of the
    registry's vanilla definitions, characters first, to 60). D6 left
    the pilots unspecified; a fixed genome-side pilot keeps fitness a
    pure function of (run seed, genome, suite, budget).
13. **Archive grid (D6/5.1).** The v1 grid is 4 × 4 × 4 equal-width
    bands: pace and control density over `[0, 1]`, curve position over
    mean ink cost `[0, 8]` (`--archive` accepts band counts; the
    defaults are the constants in `descriptors.rs`). D9's
    coarseness question is answered by the first search's recorded
    spread.
14. **Eval-report breakdown (5.6).** The eval report
    (`lorcana-nn::eval::EvalReport`) gains `anchor_strategies` and
    games-weighted `strategy_win_rates` per label, both
    skip-serialized when absent so historic report shapes are
    unchanged. Threshold calibration against human-labeled anchors is
    queued until the corpus grows past 3 decks (the anchors' recorded
    trust floor).
15. **Pre-existing trainer-test flake (observation, not this change's
    code).** `lorcana-nn`'s `weight_sync_changes_behavior_and_stays_
    deterministic_per_seed` failed once during the 5.x gates — and was
    reproduced failing on clean `main` (stashed worktree), then passed
    3/3 on re-runs. The assertion that one PPO iteration changes some
    sampled decision depends on the Flex backend's per-process init
    draw, which `docs/ai-arena.md` already records as not reproducible
    across processes. Left untouched (D8: no training-loop changes);
    flagged for the training-loop change to harden.
