# Testing, linting, and quality

This document defines the required quality gates and test strategy.

## Local gate

Run:

```bash
./scripts/check.sh
```

The gate must pass:

- `openspec validate --all --strict --no-interactive`
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo run -p lorcana-cli -- fmt --check` (card files must be in the canonical layout)
- `cargo run -p lorcana-cli -- crosscheck --completed` (each completed set's pinned offline snapshot crosscheck: error-level findings fail, reminder-text findings warn)
- `cargo test --workspace --all-features`
- rustdoc build with warnings denied

CI should run the same commands. Rust documentation links and public APIs are part of the contract, so broken docs are build failures.

Without a local Rust toolchain, run the gate in the dev container: `scripts/docker-run.sh ./scripts/check.sh` ([docker.md](docker.md)).

## Dev profile

The workspace dev profile uses `debug = "line-tables-only"` (root `Cargo.toml`). Backtraces keep file/line info, but per-CGU object files no longer carry full debuginfo — on macOS, incremental codegen objects accumulate under `target/debug/build/` and full debuginfo made that directory grow by hundreds of megabytes per rebuild generation. Run `cargo clean` if `target/` grows again; stale generations are never pruned automatically.

## Rust quality rules

- Use stable Rust.
- Deny missing public documentation.
- Enable Clippy pedantic warnings.
- Treat all warnings as errors in CI.
- Keep dependencies minimal.
- Prefer explicit typed errors over panics in library code.
- Do not use `unwrap()` or `expect()` in production paths except for provably safe internal invariants with a documented comment.

## Test categories

### 1. Schema validation tests

Cover:

- valid minimal card,
- unknown field rejection,
- duplicate ID rejection,
- invalid ink sets,
- invalid card kind statistics,
- song-only classification,
- missing bindings,
- dangling effect references,
- unsupported kind or effect variants,
- invalid cost composition,
- invalid name matching,
- malformed RON,
- the version-2 authoring shape: `missing-ability-name`, `legacy-ability-condition`, `redundant-play-option`, `misplaced-card-text`,
- `unencoded-ability` reported in `Lenient` mode and fatal in `Strict` mode,
- the schema migration: a refused migration names the card and writes nothing, and a successful one loads and is canonically formatted.

### 2. Registry tests

Cover:

- loading all configured cards,
- deterministic registry order,
- stable lookup by definition ID,
- collection diagnostics,
- set manifests loading and unknown set reference rejection,
- per-set membership views derived from printings with deterministic order,
- duplicate collector-number handling where required,
- printings versus gameplay definitions.

### 3. Engine unit tests

Cover state primitives without full game setup:

- zones,
- visibility,
- identifiers,
- modifiers,
- damage,
- counters,
- stacks,
- turn order,
- duration expiry,
- event records.

### 4. Rules tests

Cover official sections with targeted scenarios:

- game-state checks,
- bag ordering,
- condition timings (`AtTrigger`, `AtResolution`, `Intervening`),
- once-per-resolution behavior,
- nested action timing,
- quest timing,
- challenge phases,
- simultaneous damage,
- leave-play batches,
- last-known information,
- replacement ordering,
- duration expiry.

Each important test should reference the relevant CR section or official card interaction in its name or documentation.

### 5. Cost and payment tests

Cover:

- `All`,
- `OneOf`,
- nested composition,
- duplicate obligations,
- payment-order independence,
- rollback on failure,
- cost reductions,
- alternate costs,
- Shift,
- singing,
- free play,
- `PayThen`,
- cost-produced bindings,
- payment-purpose history.

### 6. Expression tests

Cover:

- selection quantities,
- distinct selections,
- separate choices,
- set operations,
- dynamic values,
- resolved-once values,
- continuous values,
- historical values,
- reference after zone change,
- last-known characteristics,
- optional outcomes,
- modal outcomes.

#### Text-fidelity audit

`crates/lorcana-cards/tests/card_text_fidelity.rs` audits the Set 1 catalog against `CardDefinition::rules_text()` and the typed data only; it reads no stored whole-card text string. It has a hard check that every ALL-CAPS printed ability name has at least one encoded ability or effect, and an advisory word-to-field audit (`opposing`, `may`, `up to`, `your`, `another`/`other`) over the reminder-stripped text. An audit hit is resolved by fixing the data or by recording a non-empty `interpretation` in `cards/sets/set-1-coverage.ron`.

### 7. Card behavior tests

Every non-vanilla card should have at least one behavior test. Vanilla cards need validation and basic playability coverage, not a bespoke test each.

### Coverage status and gap evidence

Each set's `cards/sets/set-N-coverage.ron` is the committed per-card status
source. Its `tests:` entries name real `module::function` tests or a
`scenario::<card-id>` test synthesized from `cards/sets/set-N-behavior.ron`.
A test counts as evidence for a card only when its body mentions that card's
quoted definition ID in executable code; a quoted ID inside a Rust comment is
not evidence. Statuses are checked against fresh evidence on every test run:

- `Pending` means the card data contains an `Unencoded` placeholder;
- `Encoded` means mechanics are encoded but no referenced test exercises the
  card;
- `Verified` means mechanics are encoded and a referenced test exercises the
  card.

Run `cargo run -q -p lorcana-cli -- triage` for the matrix grouped by typed
behavior family, or `cargo run -q -p lorcana-cli -- gaps --set N` for the
outstanding `Pending` and `Encoded` worklist plus the set's matrix
diagnostics. Both evaluate through the same shared path as the catalog tests,
from current files; no generated triage or draft artifact is committed.

#### The shared evidence proxy and its limits

One implementation owns evidence discovery and status evaluation:
`lorcana_cards::coverage::devtool`. The catalog tests and the CLI both
evaluate through it, so their answers cannot diverge. It reads one ordered
registry of every behavior-test source a matrix entry may reference — the
per-set behavior modules (for example `set_one_behavior`,
`set_two_keywords`), the shared `behavior_*` family files, and the
`turn_actions` directory module, read recursively in sorted file order —
strips comments with a small Rust-aware lexer (nested block comments
included; string, character, and raw-string contents are preserved verbatim,
so a URL inside a string survives), and extracts the body of every
top-level `fn` per module, keyed `module::function`. The declarative
scenario bodies synthesized from `cards/sets/set-N-behavior.ron` are merged
in as `scenario::<card-id>` keys, crediting only the card under test. The
family instance bodies synthesized from the typed family registry
(`lorcana_cards::scenario_family`) merge in under the same `scenario::<card-id>`
keys; where a member has both, the family body supersedes the member's bespoke
scenario body in the registry while the bespoke scenario keeps executing.

The extraction is a smoke check with review limits. A body runs to the next
top-level `fn`; there is no control-flow analysis. Evidence proves only that
a referenced test mentions the card in executable code, not that its
assertions are strong: human card review remains necessary, and declarative
scenarios are preferred for simple cards.

#### Per-set matrix validation and the completed-set gate

Every configured set's matrix (one per manifest under `cards/sets/`) is
validated on every gate run by the generic tests in
`crates/lorcana-cards/tests/coverage_matrix_diagnostics.rs`: membership is
exact — exactly one entry per printed gameplay definition, with no missing,
stale, or duplicate IDs — every evidence reference resolves, and every
declared status equals the evidence-derived status. An in-progress set's
outstanding `Pending` and `Encoded` cards are reported without failing the
gate merely for being unfinished.

Completion is registered, never inferred. A set designated complete
(`lorcana_cards::coverage::devtool::completed_sets()`, currently Sets 1 and
2) must derive `Verified` for every entry under fresh evidence: the catalog
tests fail the ordinary quality gate naming the set and outstanding cards if
any entry regresses to `Pending` or `Encoded` or its matrix stops being
clean, and the gate and CI replay each registered set's pinned offline
snapshot crosscheck through `cargo run -q -p lorcana-cli -- crosscheck --completed`,
where error-level findings fail and reminder-text findings stay warnings
(`--strict` makes the reminder-text audit fatal). The completed-set list
exists once: tests, `scripts/check.sh`, and CI consume the same registry.

For complex cards, tests should assert:

- final state,
- event trace,
- chosen values,
- duration expiry,
- trigger order,
- payment context,
- player decisions.

Catalog-backed tests should use the reusable scenario harness in
`crates/lorcana-cards/tests/support/` rather than repeating setup machinery. A
`BehaviorScenario` loads the real Set 1 catalog, completes setup, normalizes the
opening hands back into the decks, and then arranges only labeled test-relevant
state:

```rust
let mut scenario = BehaviorScenario::new();
scenario
    .card_in_play("gothel", p1(), "mother-gothel-selfish-manipulator")
    .arrange_object("gothel", ObjectArrangement::new().exerted().dry())
    .card_in_play("opposing", p2(), "abu-mischievous-monkey")
    .arrange_object("opposing", ObjectArrangement::new().ready().dry())
    .active_player(p2())
    .cards_in_inkwell(p1(), "abu-mischievous-monkey", 3)
    .lore(p2(), 1)
    .begin_behavior();
```

Labels identify cards and in-play objects in later commands, choice scripts, and
assertions. Arrangement can place cards in hand, deck, discard, inkwell, or play
and can explicitly set readiness, drying state, damage, lore, and active player.
Unknown card definitions, duplicate labels, unknown players, and impossible zone
arrangements fail during setup with the label or arrangement in the diagnostic.

Direct arrangement is setup noise, not behavior evidence. Call `begin_behavior()`
after arrangement; event assertions inspect only events after that watermark.

### Choice scripting and the resolution pump

Pending resolution choices are answered by scripting `ChoiceScript` values in
order before (or between) driver calls; `scenario.pump()` matches each pending
`ChoiceRequest` against the next script:

- `Optional(accept/decline)` for optional clauses,
- `Cards(&labels)` or `AllCards` for card selections, resolved by label against
  the pending candidates,
- `Players(&ids)`, `Mode/ModeS`, `CostBranch`, and `Ordering(&labels)` for the
  remaining selection kinds,
- `ReplacementFirst` for replacement choices,
- `BagFromSource(label)` for a bag ability, matched by the entry's source
  object rather than by position.

The pump fails loudly — with the diagnostic surfaced in the test — when a
choice arrives with no script (`unscripted pending choice`), when the script's
kind does not match the request (`does not match pending choice`), when a
labelled candidate is not among the pending candidates, when a bag source
matches zero or several entries, and when scripts remain after resolution
(`unused choice scripts`).

Driver methods (`play_card`, `activate_ability`, `quest`, `challenge`,
`end_turn`) go through the public `TurnMachine` seams and pump the resolution
to completion; they never invoke effect machinery directly. Rejections go
through `expect_command_rejected`, which asserts the rejection is typed and
left the game state untouched. Known limitation: payment choices inside
resolution use the deterministic payment selector, so a scripted ink choice is
not possible today; ink-dependent scenarios arrange enough ready ink instead.

### Semantic assertions versus raw state equality

Assertion helpers read semantic game facts — zone contents and counts, object
readiness/drying/damage, controller, lore, effective characteristics, keywords,
and behavior events after the watermark. They deliberately ignore internal
identity noise: object ids, event ids, and event ordering that carries no
meaning, so two equivalent arrangements assert identically while a one-damage
difference, a missing card, a wrong controller, or a dropped reveal still
fails. Event matchers are composable filters (`kind`, `source`, `cause`,
`affected`, `affecting_players`, `paid_for`, `banished_by`, `as_victim_role`)
rather than whole-log equality; use `expect_event_order` when relative order
carries the meaning.

Reuse the harness for every catalog-backed behavior test. Reach for bespoke
`scenario.machine_mut()` access only for arrangements the drivers cannot
express (for example synthetic zone moves) or assertions over internal state
the helpers do not cover; the selftests in `tests/behavior_harness.rs` prove
both that unsupported behavior cannot pass vacuously and that the bespoke
escape hatch stays available.
Use `machine_mut()` only for bespoke interactions the harness does not model;
do not treat direct mutation during behavior as a substitute for the public
command seam.


Behavior drivers use ordinary engine seams: `play_card`, `activate_ability`,
`quest`, `challenge`, and `end_turn` submit `TurnCommand`s, then pump resolution
until the machine is idle. Meaningful resolution answers are explicit
`ChoiceScript`s: optional accept/decline, labeled cards, all candidates, players,
single or multiple modes, cost branches, ordering, replacement selection, and
bag entries matched by source label. The pump fails when a choice is unscripted,
when a script has the wrong kind or names a non-candidate, when a bag source is
ambiguous or absent, or when scripts remain unused. Payment planner decisions
are currently deterministic inside the engine rather than exposed as interactive
turn choices; arrange unambiguous ink or assert payment provenance instead of
inventing a separate payment-script model.

Assertions are semantic and focused. Prefer `expect_in_zone`,
`expect_zone_count`, `expect_in_play`, `expect_object_state`, `expect_lore`,
`expect_characteristic`, `expect_keyword`, `expect_behavior_event`, and
`expect_event_order` over equality of raw `GameState`. Raw state contains
instance allocation, setup residue, visibility internals, and ordering details
that are irrelevant to most card behavior. Full-state equality remains useful
for one purpose: `expect_command_rejected` compares the complete state before
and after a rejected command to prove the validation seam changed nothing.
Complex timing interactions may still use bespoke `TurnMachine` access when the
harness would hide the interaction being tested.

### Declarative behavior scenarios

A single card's verified behavior can be written as data in a per-set scenario
file, `cards/sets/set-N-behavior.ron`. Each `Scenario` names the card under
test, arranges the board with the same `Setup` operations the harness exposes
(`InHand`, `InPlay`, `InDiscard`, `InDeck`, `Inkwell`, `Arrangement`,
`ActivePlayer`, `Lore`), scripts its `Choice`s in offer order, drives the
window with `Act`s (`Play`, `Quest`, `Challenge`, `Activate`, `EndTurn`), and
asserts observable `Expect`s (`InZone`, `InPlay`, `ObjectState`, `Lore`,
`Keyword`, `Characteristic`, `Event`). Static abilities need no `Act`.

The generic runner in `crates/lorcana-cards/tests/behavior_scenarios.rs` loads
every `set-N-behavior.ron`, validates each scenario, and plays it against the
real `TurnMachine` through the shared harness. The format is closed: unknown
operations or fields fail to parse, an unrecognized file name fails, and a
scenario with an empty `expect` is rejected at load time as bookkeeping rather
than evidence. Scenario files use explicit `Some(...)` for `Option` fields,
matching the rest of the RON catalog. Each scenario contributes one
`scenario::<card-id>` evidence body to coverage status checks, naming only
the card under test; a card that merely appears in another scenario's setup
earns no verification credit from it.

### Parameterized scenario families

A behavior shape shared by several cards — the activated count gate, for
example — is authored once as a `ScenarioFamily` in the typed registry
`crates/lorcana-cards/src/scenario_family.rs` and instantiated once per member
card. A family pairs a `ScenarioTemplate` — the same closed setup/act/expect
vocabulary as a declarative scenario, with typed parameter slots (card
definition, ability name, amount, zone, readiness, and the card under test) in
the positions members vary over — with a member manifest binding each card to
its parameter values. Families are set-scoped, like the per-set
representative modules; the parameter set is closed, and anything more exotic
stays a bespoke scenario.

The runner in `crates/lorcana-cards/tests/scenario_families.rs` instantiates
every bound member and plays each instance against the real `TurnMachine`
through the same shared harness and scenario interpreter as bespoke scenarios,
so a family is genuine per-card behavioral evidence, not oracle equality with
a verified sibling. Members execute and record independently: a member whose
parameters cannot be filled refuses at load, naming the member and the
parameter, and gains no instance or evidence; a member whose behavior diverges
fails its own instance, naming the member and the divergent fact, leaving its
siblings' results standing. Manifest-level defects — an empty manifest, a
member-less manifest, a template that asserts nothing — refuse the load the
way an empty scenario expectation does. Instantiation and each run are
deterministic: the same manifest fills the same instances and records the same
outcomes per member.

Each cleanly instantiable member contributes one `scenario::<card-id>`
evidence body quoting only its own definition ID; cards that appear only in an
instance's setup earn no credit, exactly as with bespoke scenarios. A member
whose instance fails at runtime never reaches `Verified`: the runner fails the
gate, so a divergent member cannot coexist with a green build.

### The card text grammar and its gates

Card text is a controlled language, and the toolchain treats it as one. The
read side is `crates/lorcana-cli/src/draft_templates.rs` (trigger prefixes and
composed effect clauses) plus `crates/lorcana-cli/src/draft.rs`
(`compose_effect`); the write side is
`crates/lorcana-cli/src/grammar_render.rs`, which renders the covered subset
of typed abilities back to canonical printed text and refuses anything else
with a typed `RenderError` — never a paraphrase. The normalizer
(`normalize_text`: whitespace collapse and apostrophe folding) is the one
canonical text shape both sides compare on. The engine never parses or
renders text; the grammar is authoring-time toolchain that produces committed
data.

Two gates pin the grammar to the committed corpus, both in
`crates/lorcana-cli/src/draft_apply.rs`:

- **Parse oracle** (`the_parse_oracle_reproduces_the_committed_encodings`):
  whenever the grammar claims a match on any committed ability — or on an
  action's definition-level printed text — the produced encoding must equal
  the hand encoding in the oracle's canonical form (inline selections
  expanded, bindings renamed positionally, self-references unified, signed
  amounts unified, and a selected-card `MoveCards` unified with the
  `Select` + bound-`MoveReferencedCards` pair). A divergence fails naming
  the card and both shapes.
- **Round-trip harness**
  (`rendered_shapes_round_trip_to_the_committed_encoding`): every committed
  ability and action effect the renderer covers must render, normalize,
  re-parse, and compare equal in the canonical form, with the printed text
  carried through unchanged. A minimum covered-shape floor keeps the gate
  from rotting to vacuous when the grammar shrinks.

The `draft` report prints each suggestion's canonical text next to its
canonical RON, so the phrasing the applier would write is visible before it
is applied.

### 8. Golden expression matrix

Before expanding runtime behavior, validate the AST against high-risk official interactions. The completed matrix lives in [`golden-expression-matrix.md`](golden-expression-matrix.md).

Each golden case should include:

```text
Official card text
Rules meaning
AST sketch
Resolution/event trace
Expected result
Official reference
Regression-test scenario
```

Required early cases include:

1. Support-derived target eligibility.
2. Rapunzel – Gifted with Healing’s actual damage removed.
3. Ursula – Power Hungry’s actual lore lost.
4. Ariel – Spectacular Singer’s “the rest”.
5. I2I’s singers reused from payment.
6. Merlin’s Wand’s name bound from a cost.
7. Thomas O’Malley – Savvy Vagabond’s highest-cost ties and player ordering.
8. The Black Cauldron + Belle changing zones during payment.
9. Intense Research’s payment history and partial replacement.
10. Port Authority – Center Hub’s once-on-resolution behavior.
11. Minnie Mouse – Urban Visionary’s independent optional choices.
12. Moana – Of Motunui’s printing/version interpretation.

If a case requires card-specific Rust logic, the expression model is not ready.

### 9. Determinism and replay tests

Cover:

- same seed produces same state,
- same seed produces same event log,
- different seed changes only intended random choices,
- replay from event log reproduces state,
- private-state views do not leak hidden information,
- rollback does not leave partial events.

### 10. Property and invariant tests

After the core engine exists, add property tests for:

- game-state-check fixpoint termination,
- no duplicate object instances,
- no card instance in two zones,
- no modifier outliving its duration,
- no stack card counted as in play unless top,
- bag exhaustion,
- legal command rollback.

These are not required for the first scaffold but are required before claiming a complete Set 1 kernel.

## Coverage

CI runs a coverage job alongside the quality gate. It generates an LCOV report with [`cargo-llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov) and uploads it to Codecov, which renders the coverage badge in `README.md`.

Codecov enforces two targets on every PR (see `codecov.yml`):

- **project**: a floor on workspace line coverage. It was ratcheted to **91.4%** after the close-cards-cli-coverage-gaps families closed (2026-12-16: 92.4% workspace lines), then deliberately lowered to **85%** on 2026-12-21 because the training-loop and trained-agent work landed with workspace coverage near 89%. Re-measure and ratchet the target back up when coverage meaningfully improves; do not lower it again to make a diff pass.
- **patch**: 80% of the lines a change touches.

Branch coverage stays a local advisory scan: instrumentation requires nightly (`-Z coverage-options=branch`), and moving CI to nightly for one metric is not worth the toolchain cost. The measured branch figure stands at **82.6%** workspace / **80.0%** `lorcana-core`; the uncovered tail is audited and classified in [Coverage expectations](#coverage-expectations) rather than chased with contrived tests. The behavior-based contract in [Coverage expectations](#coverage-expectations) remains the primary gate; the floors are the backstop.

Reproduce the CI report locally:

```bash
cargo llvm-cov --workspace --all-features --lcov --output-path lcov.info
# Or an interactive HTML report:
cargo llvm-cov --workspace --all-features --open
```

`cargo-llvm-cov` requires the `llvm-tools-preview` component. The Codecov upload for this private repository uses the `CODECOV_TOKEN` secret; the README badge renders once the repository is connected on Codecov and the badge URL carries its badge token.

### Measured baseline and local quirks

Baseline scan of 2026-12-16 (`cargo llvm-cov --workspace --all-features
--branch`, union across test binaries, verified reproducible at HEAD):
**86.3% lines / 72.8% branches** workspace-wide, with `lorcana-core` src at
**86.1% lines / 71.7% branches**. The remaining gap is concentrated in
`lorcana-cards`/`lorcana-cli` diagnostics plus the core families tracked in
[Coverage expectations](#coverage-expectations).

Two local-tooling quirks when reproducing the reports on macOS:

- `/opt/homebrew/bin/cargo` (a real Homebrew cargo, not the rustup shim)
  usually shadows `~/.cargo/bin` in `PATH`. The Homebrew rust sysroot does not
  carry `llvm-tools-preview`, so `llvm-profdata`/`llvm-cov` are not found
  unless the rustup shim leads `PATH` — prefix coverage commands with
  `PATH="$HOME/.cargo/bin:$PATH"`.
- Branch instrumentation passes `-Z coverage-options=branch`, which requires
  nightly. Line-only reports run on stable; branch reports must select the
  nightly toolchain explicitly.

Advisory branch scan (CI measures lines on stable only):

```bash
PATH="$HOME/.cargo/bin:$PATH" cargo +nightly llvm-cov --workspace --all-features --branch --lcov --output-path lcov-branch.info
```

Per-crate numbers come from summing the `SF: crates/<crate>/src` records of
that report (`LF`/`LH` for lines, `BRF`/`BRH` for branches).

Coverage counts production files only: `cargo-llvm-cov` excludes `tests.rs`
module files and integration-test sources from the report, while inline
`#[cfg(test)]` mods inside production files are counted. Tests exercise the
same production arms wherever they live, but the reported percentages move
only with the production code they execute.

## Fixtures

Use small, explicit test fixtures. Do not build monolithic fixtures shared by unrelated tests.

Recommended layout:

```text
crates/lorcana-cards/tests/fixtures/
crates/lorcana-core/tests/
crates/lorcana-cards/tests/
```

Scenario fixtures may be synthetic. They should not be mistaken for official card definitions. Official later-set cards should not be configured merely to test future mechanics; use synthetic fixtures to prove model constraints.

## Documentation tests

- Keep public rustdoc examples compilable.
- Treat broken rustdoc links as errors.
- Update design docs when behavior or schema changes.

## WebAssembly

The engine, catalog, and arena compile to `wasm32-unknown-unknown` for the
JS client (`crates/lorcana-wasm`, a wasm-bindgen facade exposing game
creation, legality, enumeration, and submission over JSON).

```sh
# Build the npm package (requires the wasm32 target and wasm-pack):
PATH="$HOME/.cargo/bin:$PATH" wasm-pack build crates/lorcana-wasm \
  --target nodejs --out-dir pkg

# The node suite: the wasm facade's tests under node:
PATH="$HOME/.cargo/bin:$PATH" wasm-pack test --node --release crates/lorcana-wasm

# The parity test (the facade's JSON surface vs the arena runner, native):
cargo test -p lorcana-wasm --test parity

# The wasm-cleanliness gate (client-facing crates, including
# lorcana-encoding; pins the rustup toolchain itself):
./scripts/check-wasm.sh
```

Homebrew's `cargo` and `rustc` shadow the rustup ones, and Homebrew's rust
has no wasm32 std. `wasm-pack` probes `rustc` from `PATH` (it ignores
`RUSTC`), so the wasm-pack commands prepend `~/.cargo/bin` to `PATH`;
`scripts/check-wasm.sh` pins `RUSTC` and `CARGO` itself.

CI runs the wasm gate unconditionally: the `check` job's
`cargo test --workspace` runs the native parity test, and the `wasm` job
runs `scripts/check-wasm.sh` plus the node suite, so a native/wasm
divergence fails the build. The default local `./scripts/check.sh` runs
the native parity test and skips the wasm-pack build to stay fast; opt in
with `CHECK_WASM=1 ./scripts/check.sh` or run the node suite command above
directly.

## Coverage expectations


Line coverage alone is not a goal. Required coverage is behavior-based:

- every supported effect primitive has a unit or integration test;
- every keyword has interaction tests;
- every Set 1 non-vanilla card has at least one behavior test;
- every timing rule with a known failure mode has a regression test;
- every unsupported capability has a clear failure test.

The full Set 1 kernel is not complete if any non-vanilla card lacks a behavior test or any known timing edge case is untested.

### Exempt regions

Some uncovered code is deliberately untested. Every remaining uncovered region must be a closed behavior family (tracked by the coverage-gap change) or one of these exemptions:

- **Diagnostics plumbing** — error `Display`/`From`/`Default` implementations, `fmt` arms, and constructor-only paths whose behavior is the rendered message itself: `resolution/error.rs`, `turn/command.rs`, `state/game/mod.rs` (`GameStateError` rendering), `state/player.rs`, `state/keyword.rs`.
- **Defensive arms behind loud invariants** — rejection branches the type system or an upstream validation already prevents from firing: the planner's non-`OneOf` `submit_cost_branch` mismatch arm (single-branch payments auto-plan and never suspend), `apply_choice`'s `CostBranch` answer arm (branches are submitted through `submit_cost_branch`), and `resolve_objects`' `Select` arm (inline selections route through the choice work).
- **Structurally uncoverable short-circuit sub-arms** — the tail of `&&`/`||` chains whose later conjuncts are only evaluated after an earlier conjunct already failed (for example the ink-allowance event scan's `cause`/`controller` conjuncts behind `event.kind == InkedCard`, or `watcher.is_some()` behind `event.source == watcher`). The behavior each chain encodes is tested; the individual sub-arms cannot be evaluated without impossible states.
- **Mid-flight-mutation guards** — `let Some(...) else { continue }` arms for objects, definitions, or top cards that the engine's atomic command/commit structure removes no earlier than the surrounding function completes (dead-object skips inside effect loops, dangling-binding filters). The resolution seams filter stale references before these loops run.

### Measured families outside `lorcana-core`

The close-cards-cli-coverage-gaps scan (2026-12-16) classified every missed
branch line in `lorcana-cards`/`lorcana-cli` and closed the behavior families.
Baseline missed branch lines → post-closure state:

| Family | Files | Baseline | Post-closure |
|---|---|---|---|
| Migration engine | `lorcana-cards/src/migrate.rs` | 39 | **Closed** — 93.3% lines / 84.4% branches. Residual (exempt): corpus equality-gate and placement error arms that semantic normalization and the inverse-by-construction round trip make unreachable, plus arms inside the file's own `#[cfg(test)]` internals. |
| Semantic audit | `lorcana-cards/src/semantic.rs` | 27 | **Closed** — 96.4% lines / 92.7% branches. These are kind-semantics/reference-validation arms; the word-to-field audit itself lives in the integration test `card_text_fidelity.rs`, which the report excludes. |
| Import & draft commands | `lorcana-cli/src/import_set.rs`, `draft.rs` | 28 | **Closed** — 92.7% / 89.8% and 97.0% / 82.5%. Residual (exempt): arms requiring tampered snapshot data — the snapshot root is compile-time pinned and SHA-256 verified. |
| Validation & loader | `lorcana-cards/src/validation.rs`, `loader.rs`, `registry.rs`, `format.rs` | 14 | **Closed** — 94.9–98.2% lines. Residual (exempt): a let-else guard inside an inline `#[cfg(test)]` fixture check. |
| Command dispatch | `lorcana-cli/src/main.rs` | 5 | **Closed** — 93.9% lines / 85.0% branches. Residual (exempt): the format-refusal arm after `format_card_file_text` (the round trip provably preserves the loaded registry). |
| Command-line integration | `lorcana-cli/tests/cli.rs` | — | New harness: 28 process-level tests driving the compiled binary (dispatch, flags, error exits, temp-dir mutations). |
| Diagnostics plumbing | `lorcana-cards/src/diagnostics.rs` | 1 (of 4; plus 33 of 63 lines) | Exempt — `Display`/`Debug`/diagnostic rendering. |

An exemption must name its region and the reason. When a gap can be closed with a behavior test through public seams, close it instead of listing it.
