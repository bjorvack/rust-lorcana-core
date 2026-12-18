# Proposal

## Why

The Phase-2 training loop works (G1/G2 passed at iteration 100; the policy holds 75% vs the heuristic), and the sibling project's arena — built independently on a different engine — contains four proven methods this repo lacks. Each fills a gap that is now blocking progress:

1. **Every comparison is informal.** "Did the pool help?" is answered by a fixed corpus and eyeballing. Sequential analysis (SPRT) decides such questions with fewer games and controlled error bounds; an Elo scale makes strengths comparable across checkpoints and opponents.
2. **The eval opponents are one fixed personality.** The `HeuristicAgent` is a single scripted point in strategy space; the policy has never been stressed against aggressive, control, or tempo profiles. A parameterized strategy family turns one opponent into a spectrum.
3. **There is no search.** The policy's remaining losses against the heuristic likely need look-ahead the feed-forward policy cannot express. Information-Set MCTS over the arena's cheap-clone engine gives a stronger eval opponent, a distillation teacher, and an analysis tool — the primitives (enumeration, cloning, redacted views) all exist.
4. **Deck search is unstarted and the naive plan is weak.** Plain-GA deck optimization converges to one peak; MAP-Elites maintains a portfolio of strong decks across behavior descriptors — answering "what does the meta look like" instead of "what beats this one agent."
5. **Synergy knowledge is unvalidated.** The tournament corpus in the sibling cache (3,145 indexed tournaments) contains real human deck co-occurrence statistics that can seed deck-search fitness and be cross-checked against the computed interaction graph.

The sibling stacks stay separate (per the standing decision): this change ports *methods and ideas*, reads their *cache* only where an existing change already does (anchors, synergy mining), and never their code.

## What Changes

- **`lorcana-arena/src/rating.rs`**: Elo rating updates from match series, win-rate↔Elo conversion, and SPRT sequential comparison (win/loss binomial, H0/H1 Elo bounds, alpha/beta) with a sequential `compare` harness.
- **`lorcana-arena` tunable opponents**: `StrategyWeights`-parameterized agent replacing the fixed priority heuristic with a weighted scorer, plus a coordinate/random `weight_search` that maximizes measured win rate on a fixed corpus.
- **`lorcana-arena/src/mcts.rs` + `MctsAgent`**: Information-Set MCTS — determinized hidden hands sampled from the known decklist minus observed cards, UCT selection over the arena's enumeration, budget-limited loudly, deterministic per seed.
- **`crates/lorcana-decksearch`** (new crate): MAP-Elites archive over the behavioral descriptors (pace/aggression proxy, control density, curve position), a legality-preserving mutation taxonomy validated through `FormatRules`, fitness = fixed-budget arena games vs the configured fitness-opponent suite, deterministic per seed, CLI runner writing the archive + exported decks.
- **`lorcana-cli mine-synergy`**: one-way import (same discipline as the anchors change) over the sibling inkdecks cache → pairwise co-occurrence statistics (lift + count) committed to `fixtures/synergy/pairs.json`; optional fitness shaping input to the deck search; a comparison report against the computed interaction graph.
- **Docs**: `docs/ai-arena.md` gains the methodology section (SPRT usage rules, MCTS budget table, MAP-Elites archive record).

## Capabilities

### Added Capabilities

- `arena-rating`: Elo ratings and SPRT sequential comparison.
- `tunable-opponents`: the parameterized strategy family and its weight search.
- `mcts-search`: information-set MCTS as an arena agent.
- `deck-map-elites`: quality-diversity deck search with legality-preserving mutations.
- `synergy-priors`: tournament co-occurrence mining and its consumers.

## Impact

- **New crates**: `crates/lorcana-decksearch` (depends on arena, cards, core, encoding; nothing depends on it).
- **Modified crates**: `crates/lorcana-arena` (rating, tunable agent, mcts), `crates/lorcana-cli` (mine-synergy), root `Cargo.toml`.
- **New fixtures**: `fixtures/synergy/pairs.json` (committed mining output).
- **Read-only dependency**: the sibling inkdecks cache at mine-synergy time only (same one-way discipline as the anchors change).
- **Untouched**: `cards/**`, engine internals, the training loop, `lorcana-wasm`.
