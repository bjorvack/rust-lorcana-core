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

*Alternative:* let the core load files lazily. Rejected because it would leak I/O into the rules engine and complicate replayability.

### Two validation phases

Structural validation checks syntax, fields, identity, kinds, inks, classifications, and bounds. Semantic validation then checks cross-definition and cross-expression references. Diagnostics are collected so authors can fix many issues in one pass.

*Alternative:* fail on first error. Rejected because it makes encoding and auditing 204 cards unnecessarily slow.

### Stable machine-readable error codes

Each diagnostic has a stable code plus human-readable context. Stable codes allow tests and future tooling to assert failure classes without depending on prose.

*Alternative:* string matching on messages. Rejected as brittle and unsuitable for regression tests.

### Gameplay definitions and printings are separate concepts

The catalog stores mechanics on the definition and physical details on printing metadata. Enchanted alternate arts reuse definitions. A mechanically meaningful errata may point to a new definition.

*Alternative:* one file per physical printing. Rejected because it would duplicate gameplay mechanics and make errata handling ambiguous.

### Schema versions are explicit

Every file carries `schema_version`. Additive evolution is preferred; semantic changes require a migration and version bump. Unknown variants fail rather than being downgraded to no-ops.

*Alternative:* infer compatibility from field shape. Rejected because it hides rules drift and violates the loud-failure invariant.

## Risks / Trade-offs

- [Semantic validation duplicates runtime interpretation] → Validation resolves references and support status only; execution semantics remain in the runtime and expression capabilities.
- [Open classifications could admit nonsense values] → Use validated strings or a newtype with an allowed-value registry; do not force a closed Rust enum for every future official classification.
- [Errata modeling becomes complex] → Start with definition plus printing metadata and add source text revision only when an actual Set 1 errata requires it.
- [Loading all files at startup is slower] → The Set 1 catalog is small; deterministic whole-registry validation is more valuable than lazy loading at this stage.
