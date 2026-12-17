# Proposal

## Why

The AI training loop needs a deterministic, testable foundation before any model code exists. Four gaps block it:

1. **Deck legality is not implemented anywhere.** The GA deck search, the eval anchors, and the deployed client must all defer legality to one engine-owned validator; today there is none (verified: no deck-validation module exists in `crates/lorcana-cards` or `crates/lorcana-core`).
2. **No agent-facing surface.** The engine drives games through `TurnMachine`/`Resolver`, but there is no uniform legal-action enumeration and no redacted observation boundary an agent can consume without access to hidden information.
3. **No recorded-game data contract.** Self-play training, the win-rate surrogate, and interaction mining all consume a telemetry schema that does not exist yet; its shape is the most consequential API decision and must land first.
4. **Legality is format-relative, and core rotation is real.** Verified via lorcast on 2026-12-17: all 204 Set-1 cards are `not_legal` in core and `legal` in infinity. Legality must therefore be a `FormatRules` policy with a versioned, hashed legality snapshot from day one (`future-compatibility.md` lines 28–36 already prescribe the `FormatRules` shape with "card-specific deck-building modifiers").

Official cards confirm the modifier extension point is not hypothetical: **Microbots** (any number of copies), **Donald Duck – Flustered Sorcerer** ("Opponents need 25 lore to win the game"), **Christopher Robin – Hunny Sage** (Hunny characters regardless of ink type). None appear in Set 1 or Set 2, so this change builds the pipeline shape and leaves the modifier list empty.

## What Changes

- **`FormatRules` deck-legality policy** (`crates/lorcana-cards`): parameterized defaults (minimum size, maximum copies per full name, maximum distinct inks) encoded from current CR 2.1 wording; format-parameterized legality snapshots (`legal` / `not_legal` / `banned` per definition, dated, sourced from lorcast, content-hashed); a card-defined rule-modifier pipeline (name-targeted copy-limit overrides, classification-filtered ink exemptions) applied by bounded fixed-point with loud failure on non-termination. The Set-1 modifier list is empty.
- **`lorcana-cli crosscheck`**: diffs the card registry against a committed lorcast snapshot — identity (name/version/full name), inks including the dual-ink API representation, cost, inkwell, classifications, set membership, collector numbers, rarity — and compares generated `rules_text()` reminder text against printed text. Non-zero exit on drift under `--strict`.
- **`lorcana-arena` crate**: seeded episode runner over `TurnMachine` + `Resolver` driving two `Agent`s; uniform legal-action enumeration spanning turn commands, resolution choices, and mulligans; parallel batch runner; an `Agent` trait whose only inputs are the redacted `GameView`, the agent's own decklist, and the enumerated legal actions.
- **Telemetry shards**: versioned bincode+zstd files — header (seeds, both decklists, engine version, legality-snapshot hash), one record per decision point (redacted view, action mask aligned with the enumeration, chosen action), final event log and `GameResult`; a reader with a loud schema-version gate; full-transcript replay reproduces the original outcome.
- **`lorcana-wasm` package**: `lorcana-core` + `lorcana-cards` compiled to `wasm32-unknown-unknown` behind a wasm-bindgen session facade (new game, legality check, enumerate, submit); a node smoke test proving a fixed-seed transcript reaches an identical result natively and in wasm.
- **Docs**: new `docs/ai-arena.md` (architecture, data contracts, determinism rules, benchmark methodology, format pinning: the v1 target format is infinity/Set-1); `future-compatibility.md` gains a deck-building rule-modifier section citing the three official cards; `docs/index.md` reading order updated.

Out of scope, by design: all model code. The burn spike, `lorcana-nn`, `lorcana-encoding`, PPO training, the deck GA, and the league are follow-up changes. This change contains no ML dependency.

## Capabilities

### Added Capabilities

- `deck-legality`: `FormatRules`, legality snapshots, and the rule-modifier pipeline.
- `arena-episodes`: seeded episode execution, redaction boundary, legal-action enumeration.
- `arena-telemetry`: the recorded-game shard format and replay contract.
- `arena-agents`: the agent interface, reference agents, and the benchmark harness.
- `catalog-crosscheck`: registry-vs-lorcast drift detection.
- `engine-wasm`: the wasm build target and native/wasm parity contract.

## Impact

- **New crates**: `crates/lorcana-arena` (native-only), `crates/lorcana-wasm` (wasm32 target, wasm-bindgen).
- **Modified in `crates/lorcana-core`**: the dependency-free SHA-256 module moves here from `lorcana-cli` so the legality loader and the wasm client share one pinned implementation.
- **Modified crates**: `crates/lorcana-cards` (format policy, snapshot loader, diagnostics), `crates/lorcana-cli` (crosscheck subcommand), workspace `Cargo.toml` (new members).
- **New fixtures**: `fixtures/lorcast/` — dated JSON snapshots plus the normalized legality files for `core` and `infinity` formats.
- **Docs**: `docs/ai-arena.md` (new), `docs/future-compatibility.md`, `docs/index.md`, `docs/set-workflow.md` (crosscheck mention), `docs/testing.md` (wasm test command).
- **Untouched**: `cards/**`, engine resolution/turn internals, `crates/lorcana-core` (consumed read-only via its public API).
