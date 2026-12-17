# Tasks

## 1. FormatRules + legality snapshots

- [x] 1.1 Verify current deck-construction wording (found in CR 1.10.1.1, not 2.1: at least 60 cards, at most two ink types, at most 4 cards per full name, no banned cards, no maximum) and encode the verified defaults in `FormatRules::standard()` with the rule anchor cited in code; record the wording in `docs/ai-arena.md`.
- [x] 1.2 Implement `FormatRules` in `crates/lorcana-cards/src/legality.rs` (`format.rs` is the canonical-RON formatter): parameters, per-definition legality statuses, typed diagnostics (`deck-size`, `copy-limit`, `ink-color`, `not-legal-in-format`, `banned-in-format`), full-name copy counting.
- [x] 1.3 Generate `fixtures/formats/infinity.ron` and `fixtures/formats/core.ron` from the already-pinned `research/sets/set-1/cards.json` via `scripts/gen-format-snapshots.py` (collector-number join, SHA-256 of canonical content), with the hashing implementation moved to `lorcana_core::sha256` and the loader-side integrity gate.
- [x] 1.4 Implement the `DeckModification` pipeline: name-targeted `CopyLimitOverride`, classification-filtered `InkExemption`, bounded fixed-point with `rule-modifier-cycle` failure; validation rejects malformed filters.
- [x] 1.5 Tests: valid 60-card deck passes; every diagnostic fires; same-name-different-versions share the copy limit; Set-1 deck legal under `infinity` and rejected under `core`; synthetic modifier cards exercise overrides, exemptions, chaining, and the cycle failure; hash-mismatch fails loudly.
- [x] 1.6 Docs: `card-schema.md` gains the deck-legality section; `future-compatibility.md` gains the deck-building rule-modifier section citing Microbots, Donald Duck – Flustered Sorcerer, and Christopher Robin – Hunny Sage.

## 2. `lorcana-cli crosscheck`

- [x] 2.1 Implement `crosscheck --snapshot <file> [--strict] [--refresh]`: registry-vs-snapshot diff over identity, inks, cost, inkwell, classifications, set membership, collector numbers, rarity; report classes and exit codes (0 clean, non-zero drift, `--strict` escalates the reminder-text class).
- [x] 2.2 Confirm lorcast's dual-ink payload field (the `inks` array; `ink` is null) and encode the real comparison; the dual-ink comparison is exercised by the synthetic dual-ink fixture (a real Set-7 fixture waits on pinned set-7 data).
- [x] 2.3 Reminder-text comparison: generated `rules_text()` vs lorcast printed text, whitespace-normalized, reported as its own class.
- [x] 2.4 Tests: clean Set-1 snapshot passes; each drift class is detected by a mutated fixture; exit codes asserted.
- [x] 2.5 Docs: `docs/set-workflow.md` gains the crosscheck step for new-set imports.

## 3. Arena episodes + legal-action enumeration

- [x] 3.1 Create `crates/lorcana-arena`: seeded episode runner over `TurnMachine` + `Resolver` driving two `Agent`s to a `GameResult`, with a hard step budget that fails loudly instead of hanging.
- [x] 3.2 Implement `enumerate` spanning turn commands, resolution choices, and mulligan decisions, built on the existing planner play-option machinery.
- [x] 3.3 Implement the parallel batch runner (std threads) with per-game seeds.
- [x] 3.4 Property tests: same seed + same decision log replays to an identical transcript and result; batch and sequential runs produce identical transcripts for the same seeds; random games driven solely by enumerated actions complete across a large seeded corpus.
- [x] 3.5 Redaction tests: a recording agent's views never contain hidden definitions (opponent hand, face-down deck) across the corpus.

## 4. Telemetry shards

- [x] 4.1 Define the versioned shard schema (header, decision records with mask, footer with event log + result) and implement bincode+zstd write/read.
- [x] 4.2 Implement the schema-version gate: unknown versions fail loudly, naming the version.
- [x] 4.3 Tests: shard round-trip; exactly one record per decision point; mask length and order equal the enumeration at that point; header integrity fields present; replaying a shard's decision log reproduces the original `GameResult`.

## 5. Agents + benchmark harness

- [x] 5.1 Implement the `Agent` trait per D5 with the out-of-range rejection; implement `RandomAgent` (seeded) and `HeuristicAgent` (deterministic priority order documented in `docs/ai-arena.md`).
- [x] 5.2 Implement the benchmark harness emitting `benchmark-report.json` (games/sec, enumerations/sec, decision latency percentiles, host profile) for agent pairs over the fixed seed corpus.
- [x] 5.3 Tests: both reference agents are deterministic across runs; heuristic beats random with win rate ≥ the configured threshold over the seeded batch; report schema is stable.
- [x] 5.4 Record measured throughput for the available hosts in `docs/ai-arena.md` as the Phase-1 device-split input.

## 6. `lorcana-wasm`

- [x] 6.1 Add the crate with a wasm-bindgen session facade: `new_game(seed, deck_a, deck_b)`, `validate_deck(deck, format)`, `enumerate()`, `submit(action)`; `lorcana-core` + `lorcana-cards` compile to `wasm32-unknown-unknown`.
- [x] 6.2 Node smoke test via `wasm-pack test --node`: a fixed-seed transcript reaches an identical result natively and in wasm; an illegal `submit` is rejected in wasm exactly as natively.
- [x] 6.3 Docs: `docs/testing.md` documents the wasm test command and CI invocation.

## 7. Documentation + final gates

- [x] 7.1 Write `docs/ai-arena.md`: architecture overview, data contracts (D3, D7), determinism rules, format pinning (v1 target = infinity/Set-1), benchmark record, and the phase roadmap (models/training, deck GA, league, set generalization).
- [x] 7.2 Update `docs/index.md` reading order with `ai-arena.md`; verify all cross-links resolve.
- [x] 7.3 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
