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
- Parameterize the generator for multi-set generation and implement the merge-aware writer; Set 1 generates standalone while honoring the write-model rule by construction.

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

### Templates are wording-keyed and the write model is append-only

Templates match normalized mechanics wording, never set-specific data, so one template carries across sets; Set 1 patterns already match Set 2 card texts unchanged, and keyword templates carry forward because later sets reuse the Set 1 keywords additively. Templates live in one module with no set coupling, keep per-template example fixtures so they stay tested even when no current card matches, and the generator reports unmatched skeleton clusters so the next template is coverage-driven.

The generator's write model is append-only: an existing card file may gain missing printing entries, but a definition is never rewritten. Reviewed mechanics and interpretations are immutable; later-set reprints become additional printings, and errata follow the revision-definition rule instead of silently merging text. Cards of kinds the engine does not support (locations) and cards using vocabulary the engine has not implemented (unknown keywords) are excluded from generation and reported, never drafted. Multi-set parameterization of the generator is deferred until a second set is encoded; the write-model rule is honored by construction from the start.

## Risks / Trade-offs

- [Official text interpretation mistakes] → Verify every non-vanilla card against current official text and record divergent interpretations before implementation.
- [A card reveals a missing primitive] → Stop the batch, design and test a general primitive, then resume; do not special-case the card.
- [Coverage matrix becomes stale] → Generate or mechanically validate the matrix from card IDs, behavior families, and test references during the quality gate.
- [Full scenarios become brittle] → Assert stable event traces and outcomes rather than incidental ordering, while still covering known timing edge cases.
