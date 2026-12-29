# Proposal

## Why

Encoding set 3 batch 04 hit a vocabulary gap: Magica – Thieving Sorceress ("{E} — Return chosen item with cost equal to or less than this character's {S} to its player's hand", CR-consistent reading: characteristics are read at resolution) needs a card-query cost filter compared against a referenced object's current characteristic. The existing `PrintedCostFilter` compares against a fixed `u8` threshold only, so the wording cannot be encoded without baking one card's printed strength into a static number — a silent misread under strength modification and a data smell. No committed card shares this wording, so there is no precedent shape to reuse.

## What Changes

- Add a dynamic cost filter to the card-query vocabulary: a candidate's printed cost compared against a referenced object's characteristic (e.g. the ability source's current {S}), evaluated at selection time (CR 4.6.2 resolution-time reads).
- Keep the existing fixed-threshold `PrintedCostFilter` untouched (it is committed card data and CLI grammar surface); the dynamic form is additive.
- Evaluation follows the existing characteristic-read rules: an unresolvable reference (dissolved source, missing binding) fails loudly rather than matching everything or nothing silently.
- Wire the filter through query evaluation, semantic validation, and the CLI grammar renderer so `validate`/`fmt`/`draft` round-trip it.

## Capabilities

- expression-language: one ADDED requirement (dynamic cost filter on card queries).

## Impact

- crates/lorcana-core (expression types, query evaluation, semantic validation) and lorcana-cli grammar render — shared primitives only; no card-ID branches.
- Unblocks `cards/magica-de-spell-thieving-sorceress.ron` in the batch-04 encoding (the only corpus card with this wording).
- Design docs: `docs/expression-semantics.md` gains the filter's reading.
