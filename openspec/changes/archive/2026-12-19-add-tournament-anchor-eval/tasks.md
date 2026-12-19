# Tasks

## 1. Importer

- [x] 1.1 Implement `lorcana-cli import-anchors --cache-dir <path> [--snapshot <path>] [--out <dir>]`: scan the cache tree for deck-shaped JSON (`name` + `cards: [{name, count}]`) — implementing the shared `cache-scan` helper in lorcana-cli that the methodology change's mine-synergy reuses — normalize and match names against the registry, build identity-level decks.
- [x] 1.2 Enforce legality per candidate deck through `FormatRules::standard()` + the committed infinity snapshot; every rejected deck lands in `rejections.json` with its reason class (unmatched card, legality diagnostic) and source metadata.
- [x] 1.3 Deduplicate by content hash; write `fixtures/eval-anchors/<hash>.json` (definition-ID counts, inks, sources) and the `anchors.json` index (identity hash, sources, import date, corpus stats).
- [x] 1.4 Run the import over the sibling cache; commit the converted anchors, index, and rejection log.
- [x] 1.5 Tests: name normalization matches known Set-1 spellings; an unmatched card rejects with its class; legality rejections carry the deck-legality diagnostic; dedup collapses identical decks from different sources; re-import with an unchanged cache is byte-identical.

## 2. Anchor opponents in the eval harness

- [x] 2.1 Add per-seat decks to the eval harness: policy seat plays its deck, the opponent seat plays the anchor deck (the heuristic agent pilots it); both seat orderings play, mirroring the existing corpus mechanics.
- [x] 2.2 Load anchors from the fixtures directory into `EvalConfig` (anchor list + path); absent anchors preserve today's behavior exactly.
- [x] 2.3 Extend `EvalReport` with per-anchor win rates and the `vs_anchors` gate (≥ 55%, provisional below 3 anchors); JSON serializes the new fields.
- [x] 2.4 Tests: an anchor opponent plays its own decklist (its seat's played definitions equal the anchor's); per-anchor rates land in the report; absent-anchor runs are byte-identical to today's reports.

## 3. First anchor evaluation

- [x] 3.1 Evaluate the current best checkpoint against the anchor corpus; record the per-anchor table and the `vs_anchors` gate result in `docs/ai-arena.md`.
- [x] 3.2 Update `docs/ai-arena.md` with the anchor provenance section (source repo, import date, deck count, rejection summary) and the new gate; `docs/index.md` if a new page is warranted.

## 4. Final gates

- [x] 4.1 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
