# Tasks

## 1. Rating + SPRT

- [x] 1.1 Implement `lorcana-arena/src/rating.rs`: binomial SPRT (H0/H1 Elo bounds, alpha/beta, exact LLR accumulation, `Decision` = H0/H1/undecided), series-level MLE Elo difference with confidence interval, incremental K-factor update, win-rate↔Elo conversions.
- [x] 1.2 Implement the sequential `compare` harness: two agents, a seed stream, games applied until the SPRT decides or the budget caps; the report carries the decision, games played, and final rates.
- [x] 1.3 Tests: LLR matches hand-computed values on known sequences; the decision is deterministic per sequence; a truly stronger agent (heuristic vs random) reaches the H1 decision within the budget; identical-strength agents (mirrored seeds) do not false-accept at the configured error rates; Elo conversion round-trips known pairs.
- [x] 1.4 Wire SPRT into the runner as `compare` subcommand; document usage rules (SPRT for pass/fail, Elo for ordering, no cross-corpus comparison) in `docs/ai-arena.md`.

## 2. Tunable opponents

- [x] 2.1 Implement `StrategyWeights` + `TunableAgent`: weighted feature scoring over the enumeration (quest/challenge/ink/aggression/risk terms), deterministic tie-breaking; the existing `HeuristicAgent` behavior remains available as one named weight vector.
- [x] 2.2 Implement `weight_search`: coordinate + random search over weight vectors on a fixed corpus, each candidate scored by measured win rate; promotion requires SPRT significance over the baseline vector.
- [x] 2.3 Tests: identical weights reproduce `HeuristicAgent` decisions on a corpus; extreme profiles produce distinct, legal play (all-quest profile quests maximally; ink-rush inks early); weight search improves measured win rate over the baseline vector on the smoke corpus.
- [x] 2.4 Export the searched weight vectors as named eval profiles into `fixtures/strategies/`; document the family in `docs/ai-arena.md`.

## 3. IS-MCTS

- [x] 3.1 Implement `lorcana-arena/src/mcts.rs`: single-tree ISMCTS — decklist-fair determinization (opponent hand sampled from their decklist minus observed cards), UCT selection, budget-limited rollouts, terminal ±1 from the root seat; loud budget-exhaustion error.
- [x] 3.2 Implement the MCTS search agent (machine-clone access + seed + simulation budget per decision) and the runner hook to use it as an eval opponent; the view-only `Agent` trait is unchanged for ordinary agents.
- [x] 3.3 Tests: only enumerated legal actions are expanded; determinism per seed; the agent never observes hidden card identities (recording-agent style assertion over determinization samples); budget exhaustion is loud; on the smoke corpus, an MCTS-piloted deck defeats the heuristic-piloted same deck in a head-to-head series at a documented simulation budget.
- [ ] 3.4 Measure and record in `docs/ai-arena.md`: MCTS-vs-heuristic win rate at simulation budgets {100, 500, 2000} per decision; the record names the recommended eval budget.

## 4. Synergy priors

- [ ] 4.1 Implement `lorcana-cli mine-synergy --cache-dir <path> --top <k> [--min-count <n>]`: cache-tree scan (reuses the anchors change's `cache-scan` helper in lorcana-cli), pairwise co-occurrence counts + lift over decks, output `fixtures/synergy/pairs.json` (top-K by count and by lift, definition-ID keyed, corpus stats, content hash).
- [ ] 4.2 Tests: mining is deterministic for a corpus; unknown cards are skipped and counted; pairs reference valid definition IDs; re-mining an unchanged corpus is byte-identical.
- [ ] 4.3 Run the miner over the sibling cache; commit `fixtures/synergy/pairs.json`; record the top pairs in `docs/ai-arena.md` alongside the interaction-graph overlap summary (informational).

## 5. MAP-Elites deck search

- [ ] 5.1 Create `crates/lorcana-decksearch`: behavioral descriptors (pace/aggression proxy, control density, curve position — per design D6), archive grid with per-cell elites, fitness = fixed-budget win rate vs the configured fitness-opponent suite (tunable profiles + heuristic), seeded deterministic evaluation.
- [ ] 5.2 Implement the mutation taxonomy (add, remove, same-band swap, curve shift, ink swap) with `FormatRules` repair and bounded retry; init population from the anchors corpus when present, else legal-random.
- [ ] 5.3 Implement the CLI runner: `--generations --population --budget --archive <dims> --out <dir>`; exports the archive JSON and every elite as an arena-playable decklist; optional synergy shaping when `fixtures/synergy/pairs.json` is present.
- [ ] 5.4 Tests: mutations always emit legality-valid decks (property test over a corpus of mutations); archive cells keep their best genome and distinct cells coexist; determinism per seed; exported elite decklists pass `TurnMachine::setup`.
- [ ] 5.5 Run a first search (small generations × population under `taskpolicy -b`); record the archive spread and elite win rates in `docs/ai-arena.md`.
- [ ] 5.6 Implement the strategy classifier in `lorcana-encoding` (ordered rule cascade over behavioral features → structural label; deterministic per decklist); add per-strategy breakdowns to the decksearch archive report and the eval report (requires the anchors change — anchor decks are the per-strategy corpus, and threshold calibration uses them); tests: deterministic labels per decklist, each cascade rule fires on a constructed profile, threshold defaults documented.

## 6. Documentation + final gates

- [ ] 6.1 Update `docs/ai-arena.md`: methodology section (SPRT usage rules, Elo interpretation limits, MCTS budget table, tunable profile family, deck-search record); `docs/index.md` reading order.
- [ ] 6.2 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
