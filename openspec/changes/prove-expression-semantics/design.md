# Design

## Context

The repository currently has the crate skeleton and quality gates, but no runtime model. `docs/expression-semantics.md` and `docs/engine-model.md` define the intended semantics, and `docs/index.md` makes the golden expression matrix the next design deliverable. This change therefore produces the proof and behavior contract before any larger runtime implementation.

## Goals / Non-Goals

**Goals:**

- Turn the documented expression families into one cohesive capability with testable timing, binding, and failure semantics.
- Keep the expression vocabulary general and composable rather than card-specific.
- Use the twelve golden cases to expose high-risk interactions early.
- Define acceptance evidence that later implementation changes must satisfy.

**Non-Goals:**

- Implement the expression interpreter or Rust AST in this change.
- Add a runtime parser for printed card text.
- Implement later-set mechanics such as Sing Together, Boost, multi-ink play, or locations.
- Duplicate the full card-file schema; that belongs to `add-card-catalog`.

## Decisions

### One capability for expression semantics

Selections, references, values, conditions, effects, ability categories, trigger timing, durations, keywords, and event queries are different concerns, but they form one vocabulary whose members interact. Keeping them in one capability prevents contradictory timing rules from being split across unrelated specs.

*Alternative:* separate specs per family. That was rejected because many decisions—selected versus affected, resolved versus continuous values, and triggers versus conditions—cross family boundaries.

### Behavior in specs, structure in design

The delta states observable evaluation, binding, timing, and failure behavior. Internal enum names, AST sketches, and continuation strategies remain here and in the canonical design documents.

*Alternative:* copy the proposed AST from `docs/card-schema.md` into the spec. That was rejected because implementation types may evolve without changing externally observable behavior.

### Golden matrix as a blocking gate

The twelve documented cases are treated as proof cases, not examples to defer. They cover support target eligibility, actual damage removed, actual lore lost, “the rest,” singers reused from payment, cost-produced names, highest-cost ties, cards changing zones during their own play process, partial replacement, once-per-resolution timing, independent optional choices, and wording-version interpretation.

The first expression implementation change should deliver the matrix before adding broad card behavior. A case that needs a card-ID branch is evidence that the vocabulary is insufficient.

### Explicit failure for unsupported vocabulary

Unknown or unimplemented expression variants fail validation or execution with a stable diagnostic. This follows the repository invariant that a missing capability must never look like an optional effect that resolved with no result.

*Alternative:* downgrading unknown variants to no-ops. That was rejected because it hides schema drift and creates silent rules bugs.

### Distinguish outcomes at every decision point

Selections expose distinctness and aggregate constraints; optional effects expose declined, accepted-but-ineffective, and effective results; triggered abilities distinguish guards, resolution conditions, and usage receipts. These distinctions prevent later effects from depending on the wrong interpretation of “if you do” or “once.”

## Risks / Trade-offs

- [The vocabulary becomes too large in the first proof] → Keep this change to semantics and golden-case evidence; defer implementation breadth to dependent changes.
- [Golden cases encode an older interpretation] → Each case must cite current Comprehensive Rules or current official text; older set notes are evidence only.
- [Event-derived expressions leak hidden information] → Event queries operate on the engine’s provenance record; public-facing views are a later runtime concern and must not expose private-zone contents.
- [Expression spec overlaps future runtime specs] → Each timing or binding rule has one normative home here; later specs reference rather than restate it.
