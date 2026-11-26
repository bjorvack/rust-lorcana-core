# Design

## Context

Only the crate skeleton exists today. `crates/lorcana-cards` is intended to own filesystem access and registry construction, while `crates/lorcana-core` consumes an already validated registry. `docs/card-schema.md` provides the target RON shape and validation rules.

## Goals / Non-Goals

**Goals:**

- Establish a durable catalog boundary that can grow from a representative Set 1 corpus to all 204 gameplay cards.
- Make validation failures actionable for card authors.
- Preserve future compatibility for dual names, dual inks, generalized Shift, locations, and printings without implementing those runtimes.

**Non-Goals:**

- Interpret or execute effects; semantic validation only proves references are resolvable and variants are supported.
- Build deck-construction commands or a deck-legality policy engine.
- Add Set 1 card content in this change; `add-set-one-content` owns that corpus.
- Implement locations or later-set runtime mechanics.

## Decisions

### RON remains the authoring format

RON gives typed, human-readable definitions with enums and structs while keeping cards outside Rust.

*Alternative:* JSON or YAML. These are more universally tooled, but the documented target examples are RON and RON’s enum syntax matches the typed AST better.

### Loader owns I/O; core stays filesystem-free

`lorcana-cards` parses, validates, resolves references, and constructs the registry. The engine receives the finished registry, preserving the documented crate layering and making deterministic tests easier.

The schema and AST types live in `lorcana-core` as pure, serde-native data so the engine consumes shared types without duplication. `lorcana-cards` depends on `lorcana-core` and adds only the `ron` and `serde` dependencies.

*Alternative:* let the core load files lazily, or define the types in `lorcana-cards`. Rejected because it would leak I/O into the rules engine or force `core → cards` coupling, inverting the documented layering.

### Two validation phases

Structural validation checks syntax, fields, identity, kinds, inks, classifications, and bounds. Semantic validation then checks cross-definition and cross-expression references. Diagnostics are collected so authors can fix many issues in one pass.

*Alternative:* fail on first error. Rejected because it makes encoding and auditing 204 cards unnecessarily slow.

### Stable machine-readable error codes

Each diagnostic has a stable code plus human-readable context. Stable codes allow tests and future tooling to assert failure classes without depending on prose.

*Alternative:* string matching on messages. Rejected as brittle and unsuitable for regression tests.

### Gameplay definitions and printings are separate concepts in the format

The separation is in the authoring format itself: one card file holds one definition plus its `printings` list. Enchanted alternate arts and reprints add printing entries to the same file. A mechanically meaningful errata creates a revision-suffixed sibling definition file while preserving the old definition's identity.

*Alternative:* one file per physical printing. Rejected because it would duplicate gameplay mechanics and make errata handling ambiguous.

### Sets are declared, membership is derived

Set manifests (`cards/sets/set-N.ron`) declare what sets exist, with number, name, and release information. Per-set membership is derived from printing data and never stored as a second list, so card-to-set assignment has one source of truth. A printing referencing an unknown set fails validation.

*Alternative:* derive sets from printings alone. Rejected because set names, release information, and expected inventory need a declared home for completeness checks.

### Flat name-slug identity

Definition files are flat under `cards/` and named for their full-name slug; the filename stem must equal the definition ID. IDs carry no set or collector data: reprints prove a card is not owned by a set, and full name is the rules-level identity of a card design. The loader validates the name match but never parses filenames for behavior.

*Alternative:* set-coded or collector-number-derived IDs. Rejected because they re-couple identity to printing metadata. A same-name mechanical errata uses a revision-suffixed ID.

### Schema versions are explicit

Every file carries `schema_version`. Additive evolution is preferred; semantic changes require a migration and version bump. Unknown variants fail rather than being downgraded to no-ops.

*Alternative:* infer compatibility from field shape. Rejected because it hides rules drift and violates the loud-failure invariant.

## Risks / Trade-offs

- [Semantic validation duplicates runtime interpretation] → Validation resolves references and support status only; execution semantics remain in the runtime and expression capabilities.
- [Open classifications could admit nonsense values] → Use validated strings or a newtype with an allowed-value registry; do not force a closed Rust enum for every future official classification.
- [Errata modeling becomes complex] → Model the revision file from day one: errata creates a revision-suffixed definition file; add source text revision fields only when an actual Set 1 errata requires them.
- [Two definitions collide on one full name] → The duplicate-ID diagnostic fails loudly; rules-level full-name uniqueness makes this a rules anomaly to resolve, not a silent merge.
- [Loading all files at startup is slower] → The Set 1 catalog is small; deterministic whole-registry validation is more valuable than lazy loading at this stage.
