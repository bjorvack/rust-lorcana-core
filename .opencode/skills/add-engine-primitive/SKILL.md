---
name: Add Engine Primitive
description: >
  Add new engine vocabulary the disciplined way: first prove the gap with an
  expressiveness probe against the existing expression surface, then a typed
  effect variant with CR-referenced docs, resolution wiring, semantic
  validation, machine tests per spec scenario, and design-doc updates. Use
  whenever the user says "add a primitive", "the engine can't express X",
  "we need a new effect", or names a capability change (e.g.
  `add-location-move-primitives`) whose vocabulary does not exist yet.
---

# Add an engine primitive: probe first, then vocabulary

Goal: add exactly the general effect/query vocabulary a triaged wording
family needs — committed as typed data the resolution machine executes —
after proving the existing surface cannot already express it.

Design invariants that bound every decision (from `AGENTS.md`):

- Cards are data. The engine never branches on a card ID or name to
  implement one card's behavior; a gap becomes a general primitive.
- Unsupported behavior fails loudly: typed errors, exhaustive matches,
  never a silent no-op, never a panic on card data.
- The engine stays deterministic and headless; no runtime text parsing —
  behavior comes from typed AST fields, `text` is display data.
- Current rules win: baseline Comprehensive Rules 2.3.0 and current
  official card text; cite the CR section on the variant itself.

## Step 0 — Confirm the gap (mandatory, before any production code)

Triage claims a primitive need; verify it. This probe saved three whole
changes (location-condition, once-per-turn, opponent-choice — all discarded
2026-12-28 once the machine tests pinned `StaticTarget::Query` over
`at_location: Source`, `TriggeredCard` location filters,
`UsagePolicy::OncePerTurn`, and the opponent-choice selection machinery).

1. Write a focused machine test using the *suspected-existing* vocabulary
   and run it. Precedents to copy harness syntax from:
   - `crates/lorcana-core/src/state/eval/tests.rs`, module
     `location_relation_tests`: `at_location: AtLocationFilter::Source`
     in a `CardQuery`, `Predicate::SourceAtLocation`, `KindFilter::Location`.
   - Opponent-choice and once-per-turn probes: the selection machinery and
     `UsagePolicy` in `crates/lorcana-core/src/resolution/machine/tests.rs`.
   - `ReferenceExpr::TriggeredCard` filters for "the card that caused the
     triggering event" shapes.
2. If the probe passes, the work is grammar/template work
   (`extend-draft-templates`) or import vocabulary — stop, record the
   finding in the change's tasks/proposal ("discard if the vocabulary
   already exists" is a real outcome), and do not add a variant.
3. If the probe fails, record *why* in the change (the exact construct the
   surface lacks) before writing production code. That sentence becomes
   the variant's reason to exist.

## Procedure

1. **Spec first.** The OpenSpec change (`openspec/changes/<name>/`) carries
   the capability delta: the new variant's semantics, cost/payment and
   trigger interactions, validation rules, and one scenario per behavior.
   Tick tasks as the work lands; the proposal's Impact list is your file
   checklist (start from it, then let the compiler correct it).

2. **Typed variant.** Add the variant in
   `crates/lorcana-core/src/expression/effects.rs` (or `values.rs` /
   `cost.rs` / `ability.rs` if it is a query, value, cost, or ability
   shape) with doc comments carrying the CR reference and the semantics —
   `missing_docs` is denied, so an undocumented field is a build failure,
   which is the point. Prefer composition with existing `ObjectRef`,
   `CardSelection`, `AmountSpec`, and destination-owner vocabulary over new
   parallel enums; bind outcomes (`bind: Option<BindingId>`) where later
   clauses must read actual results. Worked precedent:
   `EffectExpr::MoveToLocation { characters, destination, free_move,
   bind }` (CR 4.7) in `add-location-move-primitives`.

3. **Resolution wiring.** Implement in
   `crates/lorcana-core/src/resolution/machine/` (`effects.rs` for
   execution, `choices.rs` for pending selections, `references.rs` for
   reference/binding resolution, `mod.rs`/`step.rs` for event provenance).
   Do not hunt call sites by hand: an exhaustive `match` on the expression
   enum must break compilation everywhere — let those errors be the
   checklist, and decide each site deliberately (a silent wildcard arm is
   a review failure). Route through the normal flows the rules prescribe
   (e.g. MoveToLocation pays the move cost through the planner unless free,
   fires arrival triggers either way, records `CharacterMovedToLocation`
   provenance; shapes the variant deliberately cannot support — inline
   destinations — fail loudly rather than half-resolving).

4. **Semantic validation.** Extend `crates/lorcana-cards/src/semantic.rs`
   so invalid data (non-character movers, non-location destinations,
   dangling bindings, illegal selections) is a typed diagnostic at load,
   with tests beside the existing validation arms. Validation is where a
   new variant earns its invariants; resolution may assume them only
   because validation proved them.

5. **Tests per spec scenario.** Machine tests in
   `crates/lorcana-core/src/resolution/machine/tests.rs` (and
   `state/eval/tests.rs` for query/predicate vocabulary), one per scenario
   in the spec delta, paying real costs through the public seams and
   asserting semantic state plus the key `EventKind`/provenance. A bug fix
   in this area needs a regression test written first where practical.
   Also check the encoding surface: `crates/lorcana-encoding/` (names,
   vocabulary fixtures) must know the new shape before lorcana-nn/wasm see
   card data using it.

6. **Docs in the same change.** Update `docs/expression-semantics.md`
   (denotational semantics of the variant) and `docs/engine-model.md`
   (where it resolves, which flows it routes through); touch
   `docs/set-workflow.md` if import/template behavior changes. AGENTS.md
   documentation discipline: a schema/timing change without its doc update
   is unfinished.

## Gates

```sh
scripts/docker-run.sh cargo test -p lorcana-core <new_tests>
scripts/docker-run.sh cargo clippy --workspace --all-targets --all-features -- -D warnings
scripts/docker-run.sh ./scripts/check.sh
```

`missing_docs`, Clippy pedantic, and rustdoc are all `-D warnings` in the
gate — a variant that compiles but is undocumented, or an arm added with a
clippy suppression instead of a decision, has not landed.

## Gotchas

- Skipping Step 0 is how duplicate vocabulary happens: a moved-to-location
  effect, a conditional-payment reduction, and a hand-inkability modifier
  were each confirmed real only after triage probes; three sibling
  candidates turned out expressible. Probe cheap, build once.
- Exhaustive-match errors after adding a variant are the design working:
  every site must state what the new shape means there. `todo!()`, wildcard
  no-ops, and new `#[allow(...)]` arms are forbidden escapes.
- Keep the change's scope to the primitive. Encoding pending cards that use
  it is a later `encode-set-batch`; the primitive lands with synthetic
  machine tests, not with one card's data smuggled in.
