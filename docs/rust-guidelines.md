# Rust engineering guidelines

Normative Rust guidelines for every crate in this repository. They apply to all contributors, human and agent. They complement the [design invariants](../AGENTS.md) and the quality gates in [`testing.md`](testing.md). Where a design document conflicts with this document, the design document wins and this document is updated to match.

## 1. Status and terminology

The words **MUST**, **MUST NOT**, **SHOULD**, **SHOULD NOT**, and **MAY** describe requirement strength:

- **MUST / MUST NOT**: required. An exception requires a design decision recorded in `docs/`.
- **SHOULD / SHOULD NOT**: the default. A deviation needs a concrete reason, visible in review or as a narrow `#[expect(...)]` with a reason.
- **MAY**: optional and context-dependent.

Correctness, determinism, and maintainability outrank cleverness. Performance work MUST be driven by measurement, but determinism and boundedness are architectural properties: they MUST be designed into APIs before profiling, not retrofitted.

Authoritative background (summarize and link; never copy large rules text into this repo):

- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) — naming, interoperability, documentation checklist
- [Clippy lint groups](https://doc.rust-lang.org/clippy/lints.html)
- [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/) — lint configuration practice
- [Rust Engineering Best Practices (auser gist)](https://gist.github.com/auser/c3161f55a8393faa8af5ddda68c6befa) — allocation and `debug_assert!` discipline adapted here

## 2. Core principles

1. **Make invalid states unrepresentable.** Use the type system: newtypes for identifiers, enums for closed sets of alternatives, `Option<T>` for absence, `Result<T, E>` for recoverable failure, private fields so illegal values cannot be constructed.
2. **Prefer explicit control flow.** Allocation, capacity limits, error behavior, ownership transfer, mutation, and panic conditions SHOULD be visible in types and signatures. Avoid hidden global state, implicit initialization, and environment-dependent defaults.
3. **Keep runtime work bounded.** Game-state loops, stack resolution, bag iteration, and trigger processing MUST have explicit bounds on iterations, recursion depth, queue length, and output size. When a limit is reached, return a typed error; never grow silently or fall back to an unbounded algorithm.
4. **Determinism is a feature.** Same seed plus same command sequence MUST produce the same state and the same event log (enforced by the [replay tests](testing.md)). No wall-clock time, no unseeded randomness, no environment-dependent behavior in the engine.
5. **Fail loudly.** Unsupported mechanics MUST surface as typed errors, not silent no-ops. An exhaustive `match` on an internal enum is a feature: adding a variant must break compilation until every site decides what it means.
6. **Cards are data.** The engine MUST NOT branch on a card ID or card name to implement behavior. Card rules text is display/reference data, never a runtime parser input. New behavior requires a new general effect primitive.

## 3. Types and API design

### 3.1 Naming

Conform to [RFC 430](https://rust-lang.github.io/api-guidelines/naming.html):

| Item | Convention |
| --- | --- |
| Types, traits, enum variants | `UpperCamelCase` |
| Functions, methods, modules, locals | `snake_case` |
| Constants, statics | `SCREAMING_SNAKE_CASE` |
| Constructors | `new`, `from_*`, `with_*` |
| Conversion methods | `as_*` (free, borrowed), `to_*` (expensive or owned-creating), `into_*` (consumes `self`) |
| Iterator methods | `iter`, `iter_mut`, `into_iter`; iterator type names match the method that produces them |
| Error types | end in `Error`; use a consistent word order within the crate |

Getters drop the `get_` prefix: `cost()`, not `get_cost()`. Setter-style methods are `set_cost()`.

### 3.2 Newtypes and enums

- Every domain identifier MUST be a distinct newtype, not a raw integer: card definition ID, card instance ID, player ID, zone. Distinct types prevent accidental interchange and make signatures self-documenting.

  ```rust
  #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
  pub struct CardInstanceId(u64);
  ```

- Arguments MUST convey meaning through types, not booleans. Prefer a destination zone over `to_deck: bool, to_top: bool`; prefer an outcome enum over `optional: bool`.
- Mutually exclusive states are enums; genuinely combinable flags MAY use a bitflag representation, but only with a defined bit type and total ordering.
- Complex construction with many optional inputs SHOULD use a builder or a validated `from_*` constructor; a constructor named `new` MUST NOT return `Result` — validation failures belong in a named, fallible constructor.

### 3.3 Struct shape and traits

- Fields are private by default. Expose read access through methods. A plain public-field data type is acceptable only for simple, stable value records.
- Types SHOULD eagerly implement the common traits they can: `Clone`, `Copy`, `Debug`, `Eq`, `PartialEq`, `Hash`, `Ord`, `PartialOrd`, `Default`. Do not put derived traits as generic bounds on struct definitions; deriving them is non-breaking, bounding them is not.
- Implement `From`, `TryFrom`, and `AsRef` for conversions instead of bespoke method pairs where a standard trait fits.
- Traits that exist for crate-internal dispatch SHOULD be sealed so later additions are non-breaking.

### 3.4 Functions and visibility

- Prefer methods for operations with a clear receiver; prefer `&self`/`&mut self` over taking the value by parameter.
- Functions MUST NOT take out-parameters to return values. The exception is the buffer-reuse pattern, where the caller owns storage (`fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>`-style) and the return value reports status or length.
- Start with the narrowest visibility: private, then `pub(crate)`, then `pub`. Every `pub` item is an API obligation; this workspace is unpublished, so `pub` is justified only for cross-crate use between `lorcana-core`, `lorcana-cards`, and `lorcana-cli`.
- `#[non_exhaustive]` is MAY for enums consumed by crates outside this workspace. Inside the workspace, prefer exhaustive matches so the compiler forces every site to handle a new variant loudly.
- Avoid wildcard imports outside test modules and controlled preludes.

### 3.5 Module layout and file size

- A source file SHOULD stay under about 1,500 lines of non-test code. Exceeding it requires a documented reason (in the module's header doc or `docs/engine-model.md`).
- Split along the concept seams of [engine-model](engine-model.md), one directory module per concept; the concept-to-module map lives there. `mod.rs` holds the public types and re-exports; `impl` blocks for one type MAY span a module's submodules.
- A type re-exported through a `pub use` chain MUST be defined in the public module itself, not in a private submodule re-exported outward: rustdoc canonicalizes re-export paths, which silently changes API paths and rendered signatures.
- Prefer composition over accumulation: when a concept owns distinct state, extract a component struct the parent holds, instead of growing the parent's field list.
- Refactor commits are either pure verbatim moves or component extractions, never both, so each diff stays reviewable and bisection stays meaningful.

## 4. Errors, panics, and arithmetic

### 4.1 Errors

- Recoverable failure MUST be `Result<T, E>` with a typed, domain-specific error enum. Do not encode failure as `Option`, sentinel values, or empty collections.
- Error types are small, `Copy` where possible, and carry the data needed to diagnose: an out-of-bounds error carries the index and the length; a payment failure carries the shortfall.
- `unwrap()` and `expect()` MUST NOT appear in production paths. In tests they are fine (the workspace lints allow them via `clippy.toml`).
- When a dependency is eventually justified: `thiserror` for library crates (`lorcana-core`, `lorcana-cards`), `anyhow` only at the `lorcana-cli` binary boundary. Until then, hand-write `Display` for error enums.
- Use `?` for straightforward propagation; use explicit `match`/`map_err` when the translation carries policy that must be visible.

### 4.2 Panics

- Panic only for genuine programmer defects (a broken internal invariant). Caller input, malformed card data, capacity exhaustion, and unavailable resources are typed errors, never panics.
- Public functions that can panic under documented conditions MUST have a `# Panics` rustdoc section. Fallible public functions MUST have a `# Errors` section.

### 4.3 Arithmetic

- Offsets, lengths, capacities, and any value derived from card data MUST use checked arithmetic before it drives indexing or slicing:

  ```rust
  let end = start
      .checked_add(length)
      .ok_or(SchemaError::IntegerOverflow)?;
  if end > bytes.len() {
      return Err(SchemaError::OffsetOutOfBounds { offset: end, len: bytes.len() });
  }
  debug_assert!(start <= end && end <= bytes.len());
  ```

- Domain arithmetic that can overflow MUST document its semantics explicitly: checked (erroring), saturating, or wrapping. Do not rely on debug-only overflow checks as the release contract.
- Prefer `usize` for lengths and offsets; cast only at serialization boundaries with `try_into`/`u32::try_from`, never `as` for lossy casts.

## 5. `debug_assert!` and internal invariants

Use `debug_assert!`, `debug_assert_eq!`, and `debug_assert_ne!` for internal invariants when **all** of the following hold:

1. The condition is already established by types or by release-active control flow.
2. It is a programming invariant, not caller-input validation.
3. Release correctness does not depend on the assertion executing.
4. Removing it cannot introduce undefined behavior.
5. It has no required side effects.
6. The condition and message allocate nothing.

Good engine uses: an instance occupies exactly one zone after a transition; the stack is empty after resolution; a paid cost left no unfulfilled obligations; damage counters are non-negative.

Rules:

- **Never validate caller input with `debug_assert!` alone.** External input (RON files, card data, user choices) MUST be validated in all builds with a typed error; the `debug_assert!` may additionally document the invariant.
- **Never use a `debug_assert!` as an `unsafe` precondition.** It disappears in optimized builds and is not a soundness proof.
- **No side effects inside the assertion.** `debug_assert!(advance_cursor(&mut cursor))` vanishes in release; bind the result first.
- Keep messages static and cheap. `debug_assert_eq!` formats values only on failure.

## 6. Determinism rules

- Engine state MUST NOT iterate over `HashMap`/`HashSet` when the iteration order is observable in behavior, event logs, or output. Use `BTreeMap`/`BTreeSet`, or a `Vec` with stable indices, or sort before consuming. A `HashMap` is acceptable only for pure lookups where order never leaks.
- Ties MUST be resolved by a documented, total order. "Highest-cost character" cases MUST define tie-breaking (for example, by card definition ID, then play order) and assert it in tests. See the [golden matrix](golden-expression-matrix.md) cases on ties and player ordering.
- Event provenance and event ordering MUST be reproducible: the event log is part of the replay contract, so ordering decisions belong in typed, comparable values (indices, IDs), never in memory addresses or map iteration.
- Sorting for display or simulation MAY use `sort_unstable` when the sort key is a total order (equal elements are then indistinguishable in output); use `sort` when equal-key elements must keep insertion order.

## 7. Ownership, borrowing, and allocation

This project is allocation-conscious, not heapless: allocation is allowed, but it MUST be justified, bounded, and visible.

- Take borrowed input by default: `&str`, `&[T]`, `&Path`, `&Card`. Take ownership only when the function consumes, stores, or must outlive the borrow. Pass small `Copy` values by value.
- Every `clone()` is a design decision. If a clone exists to satisfy the borrow checker, fix the ownership model instead. Never remove a clone if the removal makes ownership unsound or obscure.
- Avoid intermediate collections: fuse iterator chains or write to caller-owned storage instead of collecting a `Vec` only to iterate it once. Returning `impl Iterator<Item = &T>` is preferred over a collected `Vec<T>` for views over game state.
- Capacity exhaustion MUST be explicit and typed. A bounded stack, queue, or bag MUST NOT silently discard entries, overwrite unrelated entries, or spill to an unbounded representation; it returns a capacity error naming the limit.
- Prefer static dispatch (generics, `impl Trait`) in hot paths; use `dyn Trait` only for genuine runtime polymorphism, and prefer enum dispatch when the implementation set is closed and small.
- Do not build owned diagnostic strings inside engine operations; return typed errors and format them at the CLI boundary.
- Optimize only with measurement. Before/after MUST use release-mode benchmarks on a representative workload. Change algorithms and data layout before micro-tuning; keep a readable reference implementation when an optimized path becomes hard to review.

## 8. Unsafe code

- `unsafe_code = "forbid"` is the workspace default. Every crate MUST keep it unless a recorded design decision justifies otherwise.
- If unsafe is ever introduced: isolate it in the smallest possible module, expose a safe API, write a `// SAFETY:` comment on every block stating pointer, alignment, initialization, aliasing, and lifetime invariants, enforce preconditions in release-active code or types, add focused tests, and run Miri. A `debug_assert!` is never the proof of an unsafe invariant.

## 9. Lints, formatting, and tooling

- Lint levels are declared once in the root `Cargo.toml` under `[workspace.lints]` and inherited by every crate via `[lints] workspace = true`. Do not use `#![deny(...)]`/`#![warn(...)]` at crate roots.
- Lint policy (mirrored in the root manifest):

  ```toml
  [workspace.lints.rust]
  unsafe_code = "forbid"
  missing_docs = "warn"
  unused_qualifications = "warn"

  [workspace.lints.clippy]
  pedantic = { level = "warn", priority = -1 }  # group at priority -1 so individual lints can override
  unwrap_used = "deny"
  expect_used = "deny"
  panic = "deny"
  dbg_macro = "deny"
  todo = "deny"
  unimplemented = "deny"
  ```

- Restriction lints are cherry-picked one by one; the `restriction` and `nursery` groups MUST NOT be enabled as wholes.
- `unwrap_used`/`expect_used`/`panic` are allowed in test code through `clippy.toml` (`allow-*-in-tests`), not through scattered attributes.
- Suppressions use `#[expect(lint, reason = "...")]` (MSRV 1.81+) so stale expectations resurface as warnings. A suppression MUST be local, tied to one lint, and justified. Never disable a lint workspace-wide to avoid fixing one call site.
- Warnings are failures: `./scripts/check.sh` runs rustfmt, clippy with `-D warnings`, tests, and rustdoc with warnings denied, and MUST pass before work is finished. Formatting is owned by `rustfmt`; do not hand-tune what it decides.
- The MSRV is declared as `rust-version` in the root manifest and inherited by every crate. An MSRV bump is a deliberate change.

## 10. Dependencies

- Keep dependencies minimal; the standard library is the default choice and an external crate needs a reason.
- Shared versions MUST be declared once in `[workspace.dependencies]` and referenced with `dep = { workspace = true }` so every crate stays on one version.
- Before adding a dependency, check: maintenance activity, MSRV compatibility, license, transitive weight, and whether a small hand-rolled equivalent fits the engine's determinism requirements.
- `Cargo.lock` is committed. Once the first runtime dependency lands, CI SHOULD run `cargo audit` (and `cargo-deny` if license policy needs enforcing), and local builds SHOULD use `--locked`.

## 11. Documentation and comments

- Comments explain **why**: non-obvious invariants, algorithmic rationale, rules references (CR section), measured tradeoffs, and why a simpler-looking alternative is wrong. No narration of obvious syntax, no commented-out code.
- Public items are documented (enforced by `missing_docs`). Docs state the contract: semantics, `# Errors`, `# Panics`, ordering/determinism guarantees, and complexity when meaningful.
- Doc examples MUST compile (doc tests run in the gate); broken intra-doc links are errors.
- TODOs reference a tracker or decision (`// TODO(#123): ...`); vague unowned TODOs MUST NOT be committed.
- When behavior or schema changes, the relevant design document in `docs/` is updated in the same change.

## 12. Testing

[`testing.md`](testing.md) defines **what** to test (categories, fixtures, coverage expectations). This section defines **how**:

- Test names describe the condition and the expected outcome: `parse_returns_output_too_small_when_capacity_is_insufficient`.
- One behavioral reason per test; several assertions may jointly establish that one behavior.
- Boundary cases are mandatory for bounded APIs: empty input, one element, exact capacity, one less than capacity, maximum declared capacity, and every recoverable error variant.
- `unwrap()`/`expect()`/`panic!` are permitted inside tests to make failures loud and readable.
- Determinism requirements (same seed → same events; replay; tie-breaking) are regression-tested, per the [determinism and replay category](testing.md).
- A bug fix without a regression test is incomplete.

## 13. Rules for agents

Agents working in this repository MUST:

1. Run `./scripts/check.sh` and leave it green before finishing any change.
2. Never branch on a card ID, card name, or rules text to implement behavior; add a general effect primitive and encode the behavior as card data.
3. Return typed errors for every recoverable failure; never `unwrap()`/`expect()`/`panic!` in production paths.
4. Add or update tests for changed behavior; bug fixes need a regression test named after the defect.
5. Update the relevant design document when behavior, schema, cost, or timing semantics change.
6. Keep changes minimal and structurally consistent with surrounding code; comment only the *why*.
7. Never silence a lint with a broad `#![allow]`; use a local `#[expect(..., reason = "...")]` when justified.
8. Preserve determinism: no map-order iteration, no wall-clock or unseeded randomness in engine state transitions, and new tie-breaking rules need explicit ordering plus tests.

## 14. Review checklist

- [ ] Invalid states are unrepresentable (newtype IDs, enums over booleans, private fields)
- [ ] Identifiers are distinct types; no raw `u64`/`usize` identity leakage across concepts
- [ ] Names follow RFC 430; conversions use `as_`/`to_`/`into_` correctly; getters lack `get_`
- [ ] All recoverable failures are typed `Result`s; no `unwrap`/`expect` in production paths
- [ ] Panics exist only for broken invariants; `# Errors`/`# Panics` sections present where applicable
- [ ] Arithmetic at trust boundaries is checked; overflow semantics are documented, not incidental
- [ ] `debug_assert!` entries pass the six-condition test; external input is validated in all builds
- [ ] No observable `HashMap` iteration; ties have documented total orderings with tests
- [ ] Borrows over clones; every remaining `clone()` is justified
- [ ] Capacity exhaustion returns typed errors; no silent growth, discard, or overwrite
- [ ] New `pub` items are cross-crate necessities; everything else is `pub(crate)` or private
- [ ] Source files stay under the ~1,500-line non-test budget or carry a documented reason; public types re-exported through `pub use` chains are defined in the public module
- [ ] Lint suppressions are `#[expect]` with reasons, local to one call site
- [ ] Public docs state the contract; doc tests compile; design docs updated with behavior
- [ ] `./scripts/check.sh` passes; changed behavior has tests; bug fixes have regression tests
