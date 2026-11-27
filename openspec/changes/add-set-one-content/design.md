# Design

## Context

By this point the engine should support the expression vocabulary, state primitives, payments, resolution, core actions, and all nine Set 1 keywords. This change is primarily card data and regression coverage, with new work allowed only as general primitives.

## Goals / Non-Goals

**Goals:**

- Encode Set 1 in behavior-family batches so each batch is tested immediately.
- Preserve official text fidelity and explicit interpretations.
- Produce maintainable coverage evidence rather than monolithic fixtures.
- Catch determinism, invariant, and validation regressions before calling Set 1 complete.

**Non-Goals:**

- Add gameplay behavior for Enchanted printings.
- Implement later-set mechanics merely because a card text pattern resembles one.
- Build a full game client, AI, networking, or deck-construction tool.
- Treat line coverage as a completion metric.

## Decisions

### Batch by behavior family

Encode and test cards in the documented order: vanilla and simple modifiers; damage, healing, draw, discard, banish, ready, and exert; triggered and activated abilities; static and conditional abilities; deck inspection and zone movement; then free play, floating triggers, dynamic amounts, and replacements.

*Alternative:* encode by collector number. Rejected because related primitives and edge cases would be spread across many batches.

### One file per base gameplay card

Each gameplay card gets one RON file containing its definition and all of its printings; the filename is the definition's full-name slug. Enchanted alternate arts are additional printing entries in the same file, not new gameplay definitions or new files.

*Alternative:* one file per physical card. Rejected because it duplicates mechanics and complicates errata ownership.

### Coverage matrix is part of the catalog

A matrix maps each card to behavior family, official reference, and tests. It is the concrete way to prove no non-vanilla ability is untested and no supported-rules gap is unexplained.

*Alternative:* rely on test names alone. Rejected because gaps are harder to audit across 204 cards.

### Small explicit fixtures

Use small, focused fixtures for scenarios. Synthetic fixtures may prove model constraints, but later-set cards are not invented merely to test future mechanics.

*Alternative:* one shared fixture for all tests. Rejected because unrelated changes would make failures hard to isolate.

### Golden and representative scenarios gate completion

Use the documented Set 1 golden cases and representative integration scenarios—such as Dr. Facilier with Friends on the Other Side, Stitch with Lantern, challenge timing, Shift state preservation, Belle’s additional ink action, and A Whole New World exhaustion—as regression anchors.

*Alternative:* only unit-test each primitive. Rejected because many Set 1 errors arise from interaction timing rather than primitive behavior.

### Encoding tooling: drafted snippets and the development CLI

The triage worklist gains machine-drafted RON snippets: the generator pattern-matches templatable ability and effect text offline and emits ready-to-paste AST blocks, each validated by a test that parses every draft through the real serde types. Drafts never advance matrix status; `Pending` → `Authored` stays a human decision backed by behavior tests. `lorcana-cli` grows `show`, `triage`, `gaps`, and `primitives` subcommands; `primitives` renders example RON from typed sample values so the primitive catalog cannot drift from the schema. Text-pattern matching stays in offline tooling only — the engine never parses text.

## Risks / Trade-offs

- [Official text interpretation mistakes] → Verify every non-vanilla card against current official text and record divergent interpretations before implementation.
- [A card reveals a missing primitive] → Stop the batch, design and test a general primitive, then resume; do not special-case the card.
- [Coverage matrix becomes stale] → Generate or mechanically validate the matrix from card IDs, behavior families, and test references during the quality gate.
- [Full scenarios become brittle] → Assert stable event traces and outcomes rather than incidental ordering, while still covering known timing edge cases.
