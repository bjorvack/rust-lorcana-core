# Proposal

## Why

The standing success bar for the AI program is "AI-built decks, played by the AI, ≥55% against curated Set-1-era meta decks." The current evaluation only measures against our own scripted agents — the policy hit 75% vs the heuristic at iteration 100 and plateaued there across the opponent-pool experiment (iterations 100–300, `promoted: false` twice). A scripted heuristic is a known quantity; the informative next measurement is **real human decks**.

The sibling project `lorcana-deck-builder` already maintains a data cache with exactly this material: an inkdecks index of **3,145 tournaments beginning Aug 2023** (Set-1 launch era), tournament listing pages, and deck files in a simple `{name, count}` format — plus a proven fetch pipeline in that repo (`scripts/sources/`, `fetch.ts`) and a deck-import discipline (`arena/deck-io.ts`) that classifies the same problems our deck-legality module does. Per the human's decision, **the two stacks stay separate**: no shared code, no shared engine — this change only *consumes their cached data* through a one-way import.

## What Changes

- **`lorcana-cli import-anchors`**: reads deck JSON files from the sibling project's inkdecks cache (`--cache-dir`, defaulting to the sibling path), maps card names → definition IDs (normalized full-name matching against the registry), validates each deck through `FormatRules` + the committed infinity snapshot, deduplicates by content hash, and writes the survivors as **committed eval anchors** (`fixtures/eval-anchors/*.json` + `anchors.json` index + a rejection log naming every skip reason). The sibling repo is read at import time only; the arena never depends on it.
- **Anchor opponents in the eval harness**: `lorcana-nn`'s evaluation gains a third opponent class — the *heuristic agent piloting an anchor deck* — with **per-seat decks** (policy keeps its deck; the anchor deck is played by the heuristic). Reports gain per-anchor win rates and a `vs_anchors` gate (≥ 55%, the standing success bar).
- **Eval-only by design**: anchor decks never enter the training buffer or the opponent snapshot pool — the evaluation stays honest.
- **Docs**: `docs/ai-arena.md` gains the anchor provenance section (source, import date, deck count, rejection summary) and the new gate.

## Capabilities

### Added Capabilities

- `eval-anchors`: tournament-deck import, validation, deduplication, and anchor-backed evaluation with the success-bar gate.

## Impact

- **Modified crates**: `crates/lorcana-cli` (import-anchors subcommand), `crates/lorcana-nn` (eval harness: per-seat decks, anchor opponents, report + gate fields), root `Cargo.toml` if needed.
- **New fixtures**: `fixtures/eval-anchors/` — committed, converted deck files + index + rejection log (initial import: the decks currently cached; grows as the sibling pipeline fills its cache and the import re-runs).
- **Read-only dependency**: the sibling project's `.data-cache/inkdecks/` at import time only, via `--cache-dir`.
- **Untouched**: `cards/**`, engine internals, `lorcana-wasm`, the training loop's buffer and snapshot pool.
