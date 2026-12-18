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
not noise.

## D5 — ISMCTS with decklist-fair determinization

Per simulation, the hidden opponent hand is sampled from the opponent's
known decklist minus cards observed out of it (open-list determinization
— standard for engine-backed evaluation, and honest: the agent sees
exactly what a human with the decklist sees). Single-tree ISMCTS with
UCT selection over the arena's enumeration, random rollout capped by
depth, reward = terminal ±1 from the root seat's perspective. Budget
(simulations and wall-clock) is enforced loudly. The MCTS agent never
reads hidden card identities — determinization samples definitions, and
the redacted-view boundary (Phase-1 spec) is untouched. `MctsAgent`
implements the arena `Agent` trait, so eval/benchmark consume it
unchanged.

## D6 — MAP-Elites: quality-diversity over decks

Archive = grid over behavior descriptors; initial descriptors: mean ink
cost (banded) × character fraction (banded). Each cell holds its best
genome (deck) by fitness = win rate over a fixed-budget game set vs the
configured opponent pool (tunable profiles + heuristic + policy
snapshots when present). Mutations (drawn from the taxonomy, all
legality-repaired through `FormatRules` — propose, validate, retry with
a bounded retry): add random legal card, remove a card, swap a card for
a same-cost-band card, shift the curve (cheaper/pricier swap), swap an
ink (re-aim the deck's ink pair), copy-weight adjust. Init population:
seeded from the anchors corpus when present (fixtures/eval-anchors),
else legality-valid random decks. Everything is seeded and
deterministic; the archive exports as JSON plus arena-playable
decklists.

**2026-12-18 descriptor revision (research-informed):** the real
archetype taxonomy — verified against the lorcana.gg Into-the-Inklands
Week-1 meta report (11 named archetypes with shares and win rates) — is
**ink-pair first** (21 pairs), **strategy second** (control / tempo /
aggro / discard / ramp / combo / tribal), **signature cards third**
(Jafar+AWN Wheel, Beast+Sheriff+Bayou OTK, Bucky discard package…).
The descriptor grid is therefore keyed by **ink pair** (coarse: the
deck's one/two inks), with mean-cost band as the second axis; character
fraction alone cannot represent three distinct Emerald/Steel
archetypes coexisting. The synergy miner's acceptance test inherits
ground truth: the mined pairs must rediscover the report's signature
combos (Beast+Sheriff+Bayou, Jafar+AWN).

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
