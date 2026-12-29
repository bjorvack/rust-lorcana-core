# rust-lorcana-core — architecture decisions

## New-set import (lorcana-cli)
- 2026-12-15: Sets bootstrap from pinned snapshots in `research/sets/set-N/` (cards.json=Lorcast, abilities.json=LorcanaJSON, SOURCE.ron with per-file SHA-256); `import-set` verifies hashes before anything else.
- 2026-12-15: Import is append-only and typed-only: new-ID card files with `Unencoded` placeholders, Pending matrix entries, field-level drift reported never applied; `--check` fails CI on `missing-ability` (one CI line per imported set).
- 2026-12-15: `befuddle` text is the one committed edit that differs from the pinned snapshot ("chosen character" wording) — its drift finding is expected, not a defect.
- 2026-12-15: `lorcana-cli draft <id>` was output-only by spec (the Anna defect motivated this); superseded 2026-12-24 by `draft --apply` — see Template-assisted encoding below.
- 2026-12-15: SHA-256 is hand-rolled in lorcana-cli (NIST-vector pinned) to keep deps at serde/ron/serde_json; `many_single_char_names` expect sits on `sha256_hex` (spec's a..h working variables).
- 2026-12-15: Coverage matrix types carry Serialize/Clone/PartialEq so import can rewrite the matrix canonically while preserving its comment header.
- 2026-12-16: Shift target requirements derive from Lorcast display text (named/classification/any templates; unrecognizable text fails the import), never from LorcanaJSON reminderText; `LorcanaAbility.reminder_text` was removed as dead code.
- 2026-12-16: Decided convention from set 2 onward: imported card texts carry stat glyphs normalized to braced notation (`¤`→`{S}`, `⬡`→`{I}`, `⟳`→`{E}`, `◊`→`{L}`; Lorcana prints no willpower glyph), in written files and report echoes; drift compares normalized-to-normalized. Pinned snapshots keep raw glyphs.

## Behavior-test organization (multi-set)
- 2026-12-15: Effect tests live in set-agnostic family modules (`behavior_*`); only vanilla/keyword representative sweeps are per-set (`set_one_representatives`).
- 2026-12-15: A reprint adds a `Printing` to the existing definition — never a new definition, matrix entry, or test; errata go in the matrix `interpretation` field.
- 2026-12-15: Printings live in `cards/sets/set-N-printings.ron` — paired with the set manifest by filename, sorted by collector number; card files hold only the definition, and every definition must be printed.
- 2026-12-15: A new set adds `cards/sets/set-N.ron` + `set-N-coverage.ron` plus its own representatives module; its new definitions join the shared `behavior_*` modules.

## Coverage evidence mechanics
- 2026-12-29: A card is Verified only when referenced executable evidence contains its quoted definition ID; `gaps` re-derives status, and since 2026-12-29 (`enforce-per-set-verification`) the ordinary gate validates every configured set's matrix and gates the registered completed sets.
- 2026-12-15: Every new test module must be registered in the single evidence registry — `BEHAVIOR_SOURCES` in `crates/lorcana-cards/src/coverage/devtool.rs`; the CLI `gaps` reader, catalog tests, and `crosscheck --completed` all share it.
- 2026-12-15: Set 1's completion gate runs un-ignored; since 2026-12-29 the same protection is generic — every set registered in `devtool::completed_sets()` (Sets 1–2) fails the normal quality gate if any card regresses to Pending/Encoded.

## Set 2 (Rise of the Floodborn)
- 2026-12-16: Resist (CR 8.8) reduces only damage dealt — challenge or effect DealDamage; put/moved damage bypasses (8.8.3); floored at 0; valued, so instances stack.
- 2026-12-16: Reduction is a damage modifier applied before counters are placed (1.9.4.2, 4.6.6.1); `DamageDelivery::{Dealt,Put}` carries the mode through `damage_step`/`apply_damage` because the application path is shared.
- 2026-12-16: `GameState::resist_total` (eval/liveness.rs) mirrors `challenger_bonus`: intrinsic instances + grants + continuous statics, duration-aware.
- 2026-12-16: Set-2 snapshot dry-run maps all 216 entries → 204 new definitions (12 reprints of set-1 definitions), zero refusals.
- 2026-12-16: LorcanaJSON abilities.json keys are camelCase (`reminderText`) — snake_case reads silently return None; always verify against the real key.
- 2026-12-16: `set_two_keywords.rs` coverage tests build synthetic definitions through the real `CardRegistry::build` (validation included) because no set-2 card data exists yet; they drive the turn machine directly.
- 2026-12-16: Set 2 imported (`import-set --set 2 --write`): 204 card files as Pending placeholders, printings, Pending coverage matrix; manifest `cards/sets/set-2.ron` (code `rotf`, 2023-11-17, 204 cards) is hand-authored; matrix references normalized from the `SET2` fallback to `ROTF`.
- 2026-12-16: Corpus test harnesses are set-scoped: `support::load_registry_for_set(N)` picks card files by that set's printings and builds strictly; Set 1 tests stay green while Set 2 sits unencoded, and set-2 harnesses reuse it later.
- 2026-12-16: CLI `load_corpus` globs every `set-N.ron` manifest (was hard-coded `set-1.ron`) so catalog commands pair printings of all committed sets.

## Encoding round 3 engine gaps (openspec change 2026-12-16-encoding-round-3-engine-gaps)
- 2026-12-16: `TriggerExpr::CardLeftPlay { card, player }` + the extended leaves-play watcher scan (banished-scan pattern; departure provenance names the departed object for effect moves AND command `MoveCard` — provenance scans rely on `event.source`).
- 2026-12-16: `TriggerExpr::CardMoved { from, to, filter }` matches `CardMoved` AND play-origin `CardLeftPlay` (a play→hand return records `CardLeftPlay`, not `CardMoved`); zone-change events carry origin/destination via `record_card_event`'s new zones param.
- 2026-12-16: `PlayerRef` lost `Copy` (`OwnerOf(BindingId)`); reference-bound reads clone explicitly. Trigger scopes reject `OwnerOf` like `Iterated`. CLI needed 2 mechanical fixes (CreateTrigger literal field, clone in draft.rs parse_chosen) — disclosed to the batch runner.
- 2026-12-16: `ValueExpr::DamageOn { of }` sums damage over in-play referenced objects (Source/ThisCard/Binding); static amounts evaluate with scope.source = the static's source, so `of: Source` reads the bearer itself.
- 2026-12-16: `StaticModifier::GrantKeywords` (non-empty, one printed static → several keywords) and `StaticModifier::GrantAbility { target, ability }` (continuous activated-ability grant, query-time payload from the granter's definition, no instances). Grant payloads: explicit id + EMPTY printed name; direct activation of an empty-named activated ability is legal only through an active static grant covering the object.
- 2026-12-16: `EffectExpr::Optional` offers the choice to `iterated_player.unwrap_or(controller)` inside ForEachPlayer.
- 2026-12-16: `EventQuery::CountKindPlayedThisTurn { kind }` counts the controller's matching plays this turn (provenance kind read); gate triggers with `ValueComparison >= n` + AtTrigger. Direct `place_card` records NO event — plays must go through `Command::MoveCard` or the machine.
- 2026-12-16: `EffectExpr::GrantPermission { target, grant, duration }` + `PermissionModifier` registry (`ModifierRegistry.permission_grants`, mirrors rule-modifier duration semantics); `validate_defender` takes the challenger and waives the ready-defender check (and the Bodyguard limiter counts ready Bodyguards) under `ChallengeReadyCharacters`.
- 2026-12-16: `EffectContext.bindings` + `GeneratedEffect.bindings` + `CreateTrigger.carry_bindings`: snapshot at creation → generated effect → queued context → seeded via `ResolutionContext.seed_binding` at bag resolution. Queue-time guards see NO carried bindings.
- 2026-12-16: `EffectPlayRestrictions.source_zone` is honored (default Hand) and `PlayCards.enter_exerted` exerts entering characters; candidates validate against the declared zone with the playing player as zone owner.
- 2026-12-16: Machine test modules in resolution/machine/tests.rs are siloed (`tests`/`choice_validation_tests`/`trigger_and_bag_tests`/`duration_and_replacement_tests`) — helpers are per-module; round-3 behavior tests live in `trigger_and_bag_tests`. Empty decks draw nothing: deal deck cards before draw assertions. Single-card `Select` (non-AllMatching) suspends for a choice — submit via `submit_cards`.
- 2026-12-16: Addendum: challenge damage proposes to replacements via `ChallengeStep::DamageRewrites` (one rewrite per pass, pre-Resist amount in `ProposedEventFacts`); `damage_watermark` captured BEFORE `propose_challenge_damage` or `CharacterDamaged` triggers never queue (bit beast-relentless). Rewrite resolvers need `set_schedules_check(false)` or their events queue twice at the post-damage check.
- 2026-12-16: Addendum: `DamageRemoved.card` is now a full `CardQuery` (Play zone required, owner scope = healed card's owner); `CharacterDamaged` keeps Source/ThisCard-only. `ControlledChallenger`/`ControlledDefender` added to `ChallengeDeclarationParticipation` for whole-board wordings. Dissolved-source query references degrade to empty set; `Stat`/`DamageOn` stay loud.
- 2026-12-16: Addendum gotcha: `ObjectRef::ThisCard` in a target resolves to `context.source` — a test DealDamage helper with source=attacker damages the ATTACKER, not the victim; seed a `Binding::Cards` on `EffectContext.bindings` and target `ObjectRef::Binding` instead.
- 2026-12-16: Tracked limitation (documented in engine-model.md): multiple applicable challenge-damage rewrites apply in fixed order (victim-own first, then id) — CR 6.5.3 affected-player choice NOT implemented.

## Encoding round 2 engine gaps (openspec change 2026-12-16-encoding-round-2-engine-gaps)
- 2026-12-16: `add_modifier`/`add_rule_modifier` take `controller: PlayerId` explicitly; no `players.active()` fallback — player-relative durations anchor to the effect controller (CR 3.2.1.3). `UntilStartOfNextTurn` stays active through the whole Start-of-Turn phase of the anchor turn (engine-model duration note); state-unit tests must be parity-consistent (`turn.number` vs player order) and phase-aware.
- 2026-12-16: `TriggerExpr::CharacterDamaged { card, victim }` matches `DamageDealt` with victim-owner scoping (event controller = damage source); `DamageRemoved { card, player }` matches `DamageRemoved` (event controller = remover). `CharacterDamaged.card` accepts only Source/ThisCard; `DamageRemoved.card` was retyped to a CardQuery in the round-3 addendum (see above).
- 2026-12-16: Replacement applicability derives `ProposedEventFacts { kind, victims, amount }` from the clause at the proposal checkpoint (`run_cursor_work`), rides `EvalScope.proposed_event` and the rewrite frame's `EffectContext.proposed_event`; `Predicate::ProposedEvent` is replacement-only (diagnostic `proposed-event-outside-replacement`), `ValueExpr::ProposedEventAmount` reads "that much".
- 2026-12-16: `GameState.challenge: Option<ActiveChallenge>` spans declaration → end step; `Predicate::InChallenge(ChallengeRole)` reads it in static conditions.
- 2026-12-16: `AbilityInstance` carries `granted: Option<AbilityExpr>` + `grant_effect` anchor. `granted_ability_payload` resolves the named ability from the granting card's definition at grant time (loud error when undefined). Trigger scan queues granted triggered payloads (in-play scan + banished snapshot, no expiry check in the banished snapshot so bearer-anchored grants fire their own banishment); printed ability IDs shadow granted ones (no double-fire); boundary sweeps drop instances with dead anchors.
- 2026-12-16: `StaticTarget::AnyOf(Vec<CardQuery>)` ORs whole sub-queries (each stays AND-composed); semantic rejects empty AnyOf (`empty-any-of-target`) and character-only modifiers when any alternative is non-character; dissolves DuplicateAbilityName for multi-classification statics.
- 2026-12-16: `EffectPlayRestrictions.at_most_cost_of: Option<BindingId>` caps a candidate's printed cost at the single bound card's definition cost; missing binding → `UnknownBinding`, multi-card → `Unsupported`, over-ceiling → `PlayRestrictionViolation`. `PrintedCostFilter` serde shape untouched.
- 2026-12-16: clippy gates require `-D warnings` cleanliness on test targets too: `#[expect(clippy::too_many_lines, reason=..)]` on long test fns, no `crate::` qualifications where imports exist, file-level `#![expect(clippy::expect_used, ..)]` for integration fixtures (resist.rs/granted_triggers.rs pattern).

## BehaviorScenario harness gotchas
- 2026-12-15: `active_player()` desynchronizes `turn.number` from the live cursor — cross-turn windows (DuringNextTurnOf…) need real `end_turn`s.
- 2026-12-15: Directly arranged in-play objects are `drying=false`; only real plays set drying. Payment choices inside resolution are deterministic, not scriptable.

## Agent test-writing policy
- 2026-12-15: Engine contradictions found by tests block progression: keep failing repro as `#[ignore]` with the defect, never weaken assertions; report leads with "Engine bugs / gaps".
- 2026-12-16: Behavior tests must assert the documented rules reading (rules-map/engine-model CR references), not current output; a divergence is a defect lead, not an expectation to relax.

## Coverage gate (close-core-coverage-gaps)
- 2026-12-16: Codecov enforces project 88% workspace lines (measured 89.1% minus one point; ratchet by re-measurement, never lower to pass) and patch 80%; branch coverage stays a nightly local advisory scan.
- 2026-12-16: Baseline re-measurement corrected the planning numbers: workspace 86.3% lines / 72.8% branches pre-closure (planning draft claimed 87.7/74.6; did not reproduce).
- 2026-12-16: Coverage exemptions (docs/testing.md § Coverage expectations): diagnostics plumbing (error Display/From/fmt), defensive arms behind loud invariants (planner non-OneOf submit_cost_branch, apply_choice CostBranch, resolve_objects Select), and tracked engine gaps (banish bind_affected empty binding, CR 7.1.6).

## split-large-modules mechanics
- 2026-12-15: Splitting a module's `impl` into submodules: child modules see the parent's private items (fields, methods, flow enums) for free; only items a submodule DEFINES and a sibling/parent CALLS need `pub(super)` (48 widenings in resolution/machine: 46 methods + 2 matching.rs free fns; 11 in turn/machine: 8 actions.rs + 3 steps.rs).
- 2026-12-15: turn/machine split placements: `plan_failure` moved to actions.rs (its only callers), `draw_one` stayed in mod.rs (2 of 3 call sites); rustfmt rewrapped ensure_actionable/activate_ability/start_of_turn_step vertically.
- 2026-12-15: `pub(super) ` pushes some single-line signatures past 100 chars; rustfmt then re-wraps them into vertical argument lists WITH a trailing comma. Verbatim-move audits must compare whitespace- and `,)`-insensitively; 6 such rewraps in the resolution/machine split.
- 2026-12-15: Test mods moved into `tests.rs`: inner mods gain a module level, so their `super::super::X` paths break (fix to `crate::X`); `use super::*;` chains work if the file does `use super::*;` first (planner/tests.rs pattern). Only `mod tests` inside `tests.rs` needs the `clippy::module_inception` expect.
- 2026-12-15: rustdoc (nightly only) emits pre-existing `redundant_explicit_links` warnings at lib.rs:12/15 on the baseline; stable rustdoc — the check.sh gate — is clean. Don't chase them during splits.

## Set-2 encoding batch 10 (2026-12-17)
- 2026-12-17: `ChoiceScript::bag_from_source` errors when a source queues MULTIPLE entries ("matched 2 entries") — use `FirstBag` per entry (prince-john's per-discard draws).
- 2026-12-17: `MoveCards` to Deck Bottom of >1 card asks an `Ordering` choice; script `ChoiceScript::ordering(&[...])` (sisu).
- 2026-12-17: Challenge rejections: "the challenged character must be exerted" — arrange the defender exerted before `scenario.challenge` (last-stand).
- 2026-12-17: `PayThen(Ink(1))` auto-pays from ready inkwell ink with no script; leave ink headroom beyond the played card's own cost (maurices-workshop: gumbo-pot cost 2 + 1 for the pay).
- 2026-12-17: `CountKindPlayedThisTurn` is turn-scoped: an "If you played a song this turn" activated gate must have song + activation in the SAME turn (sleepys-flute).
- 2026-12-17: Challenge-damage proposals carry the challenge participants (`ProposedEventFacts.challenge`) and evaluate against the pre-damage state — CR 4.6.6.2 simultaneity: one side's placed damage must not flip the other side's gate mid-loop.
- 2026-12-17: "Enters play exerted" is `StaticModifier::EntersPlayExerted`, an entry state both play paths consume after Shift inheritance (no exert event); validated to unconditional + while-source-in-play + character-only (`invalid-entry-marker`).
- 2026-12-17: Round-5 engine gaps closed (raya's defender-gated rewrite, sleepy's own-play exerted entry) — intended as the final engine round of the Set 2 campaign; uncommitted, gate green.

## Template-assisted encoding (add-template-assisted-encoding, 2026-12-24)
- 2026-12-24: `draft --apply` (id or `--set N`) supersedes output-only drafting: writes exact template matches only — trigger prefix plus effect/static clauses where EVERY clause matches; one refusal keeps the placeholder.
- 2026-12-24: Oracle gate (tests in draft_apply.rs): wherever templates match, output must equal the committed set-1/2 hand encoding SEMANTICALLY — canonical form expands inline Select↔Select+binding pairs, unifies Source↔ThisCard, collapses whitespace; both sides normalized.
- 2026-12-24: Templates REFUSE corpus-split shapes and stay manual: discard-return destination_owner (CardOwner set 1 vs EffectController set 2), your-other-characters stat exclude (dopey omits, mulan keeps), multi-clause object effects (hand-picked binding names).
- 2026-12-24: "Leaves play" templates expand to TWO triggers (CharacterBanished + CardLeftPlay) — the merlin-crab shape the card-schema doc mandates.
- 2026-12-24: Reminder clauses (fully parenthesized) are never encoded; trigger prefixes end at comma boundaries (strip_prefix_word accepts space/comma); optional ("you may") mixed with mandatory refuses.

## Set 3 (Into the Inklands)

- 2026-12-24: Set 3 imported (manifest `cards/sets/set-3.ron`, code `iti`, hand-written): 204 definitions, 36 cards template-applied; worklist = `lorcana-cli draft --set 3`.
- 2026-12-24: Harness loaders (decksearch main+tests, lorcana-nn train/eval/tests/example, lorcana-encoding test) now scope card files to their declared sets' printings — importing a later set never leaks into them; extending a set list is deliberate.
- 2026-12-24: Verification caught two lossy encodings — minnie-mouse-musical-artist's "with Bodyguard" qualifier (PlayedCardFilter has no keyword field) and 99-puppies' floating trigger (no CreateTrigger template) — both reverted to placeholders; templates now refuse trigger-led effect clauses and unconsumed play-trigger qualifiers.
- 2026-12-24: Behavior-test gotchas: bag triggers always need a `bag_from_source`/`FirstBag` script even when choiceless; only exerted characters are challengeable; the Bodyguard limiter needs an exerted guard; UpTo removal takes the full amount with no amount choice.
- 2026-12-24: CI green on e2ee7e8 — all 5 checks pass (check, wasm, coverage, codecov patch + project).
- 2026-12-24: CI stable moved to Rust 1.101.0 (2026-12-16): new `needless_borrows_for_generic_args` clippy and `redundant-explicit-links` rustdoc lints fire on pre-existing code; the docker container pins 1.100.1 — reproduce CI lints by installing a fresh stable toolchain under /tmp inside the container.
- 2026-12-24: codecov patch floor is 80% of the diff; draft_apply's command/report/apply_set/flip paths needed direct unit tests to clear it.
- 2026-12-24: Canonical card files end WITHOUT trailing newline; writers must not append one (fmt --check enforces).
- 2026-12-24: Gotcha: `git clean -f cards/` deletes untracked set-3 files including the hand-written set-3.ron manifest — recreate before re-importing.
- 2026-12-29: Batch 02 (`actions-movement-and-riding`) closed: divebomb, olympus-would-be-that-way, on-your-feet-now, voyage all Verified with scenario evidence; matrix now 115 Verified / 2 Encoded / 87 Pending; next batch is 03 (`activated-items-and-titans`).
- 2026-12-29: Scenario-DSL seams that force a Rust test: rejected commands (`expect_command_rejected` seam, e.g. CanQuest bans) and boosted-strength last-known comparisons; still write the scenario for every branch the DSL can express.
- 2026-12-29: Batch 03 (`activated-items-and-titans`) closed (07561ad, worktree `encode-set3-03`): airfoil, alice-tea-alchemist, gizmosuit, gyro-gearloose-gadget-whiz, hades-hotheaded-ruler, heart-of-atlantis, heart-of-te-fiti + hydros (already Verified) — matrix now 122 Verified / 2 Encoded / 80 Pending; next batch is 04 (`activated-payment-and-deck`).
- 2026-12-29: Batch 04 (`activated-payment-and-deck`) closed (8832191, worktree `encode-set3-04`): lucky-dime, magica-de-spell-thieving-sorceress, mickey-mouse-trumpeter, pluto-friendly-pooch, pongo-determined-father + lythos/patch (already Verified) — matrix now 129 Verified / 2 Encoded / 73 Pending; next batch is 05 (`activated-items-tail`). Two engine changes landed WITH the batch (see their section below): add-dynamic-cost-filter, add-stat-binding-reference. Project coverage measured 88.62% workspace lines (floor 88%).

## Set-3 encoding engine gaps and precedents (batches 02–04, 2026-12-29)

- 2026-12-29: Batch 03 needed ZERO engine changes — all 8 cards encoded with existing vocabulary. Precedent map for recurring set-3 shapes: activated count gates = sleepys-flute (`CountKindPlayedThisTurn` + `GreaterOrEqual`, songs count as actions — minnie-mouse-wide-eyed-diver); "gains Resist +N until start of your next turn" = mouse-armor (`GrantKeyword`, either-side `AnyCharacter`); "pay N less for the next X you play this turn" = lantern (`CreatePaymentReduction{amount, kind, ThisTurn}`); "put top card of deck into inkwell facedown and exerted" = mickey-mouse-detective (`MoveCards{destination: Inkwell, enter_exerted: true}`, mandatory wording drops the `Optional` wrapper); self-banish costs = `CostExpr::BanishSource` (cleansing-rainwater); "{E}, N {I}" costs = `CostExpr::All([ExertSource, Ink(Fixed(N))])` (sword-in-the-stone); classification-filtered whole-board effects = moana-of-motunui (`classifications: Some([...])` + `AllMatching`).
- 2026-12-29: `NameFilter` mode `AnyNameOf(Binding(...))` — alice-tea-alchemist is its first card use (engine-tested, `name: ""` + binding is the accepted shape): "all other characters with the same name" = any-name intersection against the bound chosen card + `exclude: Some(Binding)`. If the draft-template oracle later prefers a different name-relative shape, alice's third Sequence step is the clause to revisit.
- 2026-12-29: Set-3 `draft --apply` applies ZERO cards (0% exact template matches, 87 placeholder cards) — every batch until the open `extend-draft-templates-*` changes land is a pure hand-encode; still run the measure+apply step first per the batch skill (it refuses loudly and that refusal is the record).
- 2026-12-29: Scenario closed-format limitations recorded as file comments (Jafar-note discipline): inkwell entry exertion (`enter_exerted`) not observable via `ObjectState` (no in-play object); deck POSITION never assertable (zones only); `UntilStartOfNextTurn` expiry assertions are vacuous post-acts (assert grant presence+function instead, lythos precedent). vocab walk ignores name-filter modes: first card use of `AnyNameOf` did NOT drift the fixture (sha 35feb467 stable).
- 2026-12-29: Batch 04 precedents: "play a character for free" = madam-mim-rival-of-merlin (`PlayCards` with `cost: Free` + `EffectPlayRestrictions{kind, source_zone}`; free-ness provable by the exactly-N-ink arrangement trick — a charged play would be unpayable); once-per-turn paid activations = `usage_policy: OncePerTurn` + `cost: Ink(Fixed(N))` (no ExertSource when the text has no {E}); pongo's "is it a character" reveal test reuses the Mufasa pattern (`Reveal` binds, card stays in deck, `CardExists` over `Deck` + `filter_group` + `card_type`); import `kind: Static` on "Once per turn, you may pay..." wordings is an import guess — re-type to Activated.
- 2026-12-29: Batch 04 engine primitives (both merged 4d2a9b8 / 9964dc9, owning changes add-dynamic-cost-filter + add-stat-binding-reference): `CardQuery.dynamic_cost: Option<DynamicCostFilter{op, of, characteristic}>` compares the candidate's PRINTED cost against a referenced object's CURRENT characteristic (additive sibling field — PrintedCostFilter serde byte-frozen, pinned by test; exactly-one live resolution, loud typed failures); `Stat` reads of `Binding` references route through `resolve_value_reference` (live read, modifiers included — Source/ThisCard/PaidWith semantics unchanged). Orchestrator patch-split technique: extract one change's hunks into a filtered patch (`git apply --check --reverse` to validate), reverse before commit 1, re-apply for commit 2 — clean commits without hunk surgery.
- 2026-12-29: Coverage measurement gotchas: `cargo llvm-cov --summary-only` strips DA records from `--lcov` output (patch coverage impossible — run WITHOUT it); the lcov/report lands in the target VOLUME (docker cp from the container, or a container cat); project floor 88% measured 88.62% after batches 03-04.

- 2026-12-29: `CostExpr::BanishBound { selection, bind }` — a banish cost that records its paid cards plus last-known characteristics just before payment (CR 6.7.7); play-zone selections only; `PaidWith` reads answer from the snapshot; an unrecorded characteristic fails loudly. Documented in costs-and-payments.md "Named payments".
- 2026-12-29: Planner cost queries now honor the `keyword` filter (effective keywords in play, printed elsewhere — CR 6.4.2.3); it was silently ignored before BanishBound needed it.
- 2026-12-29: `Predicate::InChallengeWith { role, other }` — the EVALUATED OBJECT (modifier carrier / static candidate) holds `role` in the in-progress challenge and the opposite participant matches `other` (CR 4.6.4–4.6.8); effect-created modifiers outlive their source, so `InChallenge`'s source read is constantly false for them. Consumer shape: `ApplyModifier` with a continuous `Conditional` amount + `ThisTurn` duration. Documented in expression-semantics.md.
- 2026-12-29: `semantic.rs` walk_clause's PayThen arm now collects the PayThen cost's declared bindings (regression test `pay_then_dependent_effects_read_their_costs_payment_bindings`) — bound costs inside PayThen were flagged UnresolvedBinding before divebomb.

## Wasm gate infrastructure (2026-12-29)

- 2026-12-29: `CHECK_WASM=1 ./scripts/check.sh` was never runnable on this host: check.sh invoked check-wasm.sh via `sh` (dash lacks `set -o pipefail`) and the script pinned a macOS-only `$HOME/.cargo/bin` toolchain — both fixed (bash invocation; `~/.cargo/bin` preferred when present, PATH fallback in the container).
- 2026-12-29: OPEN: lorcana-nn's wasm32 build needs clang (cc-rs) and the dev image doesn't install it, so `bash scripts/check-wasm.sh` still fails at lorcana-nn locally; CI gets clang from the runner image. Adding clang to the Dockerfile would make the local CHECK_WASM=1 gate pass end-to-end.
- 2026-12-29: The required close gate is the DEFAULT check.sh (green end-to-end); the wasm parity test (`cargo test -p lorcana-wasm --test parity the_trained_agent_matches_the_native_runner`) passes standalone.

## OpenSpec archive + spec sync (2026-12-29)

- 2026-12-29: Archived `enforce-per-set-verification` (tasks reconciled to 14/14 — the code had landed in f49be0a but 8 boxes were unticked), `encode-set3-02-actions-movement-and-riding`, `add-banish-bound-cost`, `add-challenge-defender-condition` (commit 56282f0); all deltas synced to main specs first (card-behavior-testing +3, card-catalog +7/-1 retiring "Kind-specific required statistics" for "Kind-specific statistics for supported card kinds", catalog-crosscheck +1, effect-resolution +1, payments +1, expression-language +1).
- 2026-12-29: openspec CLI is NOT on the host — run it through the dev container: `scripts/docker-run.sh openspec <cmd>`.

## RL training policy (2026-12-29)

- 2026-12-29: Train only on fully verified sets — current card data and behavior evidence must derive every card as Verified (sets 1-2 qualify; sets 3-4 stay out until complete).
- 2026-12-29: Rationale (user decision): a partially encoded set biases the policy toward early-encoded vanillas; wholesale set exclusion beats skewed subsets.
- 2026-12-29: Enforcement pending: `catalog.rs` seats encoded definitions from all declared sets; queued change `train-on-fully-verified-sets` adds shared evidence-derived filtering + seated-set printout. Until it lands, operators run `gaps` and check the seated-set list before training.
- 2026-12-29: Artifact current (supersedes the iter-150 retuned-policy promotion): `retrain-move-to-location` best promoted (iter 275, 55% vs heuristic / 100% vs random, 40 games), bound to vocab sha `35feb467`; the prior artifact was VocabHash-stale and refused to load.
- 2026-12-29: Default checkpoint eval OOMs this 7.5 GiB host (anchor corpus + 50-game eval spike past ~4 GiB): train with `--no-anchors --eval-games 20 --workers 1` under a 4 GiB cgroup; the anchor gate then reports None.
- 2026-12-29: Trainer entropy floor (0.250) halts runs cleanly (exit 2); the promoted best is the pre-halt checkpoint — resuming without raising the entropy knob re-halts immediately.
- 2026-12-29: Trainable vocabulary = the card-registry walk (definitions, effect/trigger ops, keywords, classifications, play options); CostExpr shapes and condition/predicate variants are never collected — cost-only or condition-only card encodings cannot drift the fixture, but a first card USE of an EffectExpr op does (then: `vocab --write`, retrain, re-promote).
- 2026-12-29: PPO profile retuned for the 816-def action space (`PpoConfig::smoke`): entropy_bonus 0.003, target_kl 0.03, epochs 3, episodes 16, lr 2.5e-4, entropy_ceiling warning 1.0; validation run peaked 71%, no H0.
- 2026-12-29: Host discipline: bounded `--max-minutes` cycles with an RSS watcher (7.5 GiB host); never launch unbounded training here; see the 2026-12-29 eval-OOM profile above for the memory-safe flag set.

## Set-2 encoding batch 11 (2026-12-17)
- 2026-12-17: Empty-named `ActivatedAbility` is a grant payload (design D9): direct activation rejects with `AbilityUnknown` unless a static `GrantAbility` covers the object; an unnamed printed self-activated ability cannot be encoded (sword-in-the-stone, Unsure).
- 2026-12-17: `ReferenceExpr::PaidWith` is declared but unimplemented (eval catch-all → UnsupportedValue) and cost payments never enter effect bindings (activation seam passes empty bindings), so cost-referencing amounts like "the discarded character's {L}" cannot resolve (the-queen-disguised-peddler, Unsure).
- 2026-12-17: `PlayedCardFilter` has no stat comparison and trigger guards cannot read the triggering card's characteristics, so strength-gated play triggers like "a character with 4 {S} or more" cannot gate (weight-set, Unsure).
- 2026-12-17: `StaticModifier::Prevent` denies only Quest/Challenge/Ready/SingSongs; no primitive denies playing actions ("opponents can't play actions", tiana-celebrating-princess, Unsure).
- 2026-12-17: `strip_deck_except` moves stripped deck cards into the DISCARD — it poisons discard-scoped effects and selection candidates; do not strip when the test asserts on discards.
- 2026-12-17: Choice-script order: an action's own selects ask before the post-play BagAbility ask; quest triggers ask BagAbility right after quest resolution; optional-wrapped selections ask accept first, then the selection.
- 2026-12-17: Paid ink cards stay in the Inkwell zone (exerted in place) — assert ink exertion via labeled cards, never zone counts; plays auto-pay from ready ink.
- 2026-12-17: Coverage-matrix `tests:` need module prefixes ("set_two_behavior::<fn>") or the gaps tool counts the card Encoded; repaired 130 pre-existing bare set-2 references.
- 2026-12-17: "Shuffle into their player's deck; that player draws" composes as Search(Discard, Any)+Shuffle(BoundCardOwners)+Draw(OwnerOf) (yzma); PlayerRef::OwnerOf resolves in effect scopes only.

## Encoding round 6 engine gaps (2026-12-17-encoding-round-6-engine-gaps)

- 2026-12-17: Empty-named activated ability is a grant payload only when a static `GrantAbility` on the SAME definition references its id (derived, no `payload_only` field — CLI's full struct literal is frozen); otherwise it is a directly activatable unnamed printed ability (sword-in-the-stone).
- 2026-12-17: `CostExpr::DiscardBound { selection, bind }` (new leaf; plain `Discard` frozen by the CLI) records paid cards in `PaymentPlan.payment_bindings`; the activation seam seeds them as `Binding::Cards` into `EffectContext.bindings` — the round-3 carried-bindings path does the rest.
- 2026-12-17: `PaidWith` resolves like a card binding; `Stat { of: PaidWith }` reads the single paid card's PRINTED definition characteristic (card is usually in the discard); `Stat { of: Binding }` and `DamageOn { of: PaidWith }` stay loud-unsupported. Validation pre-resolves an activated ability's cost bindings into its effect scope.
- 2026-12-17: `StaticModifier::PreventPlay { players, kind }` scopes PLAYERS (You/Opponent/Any from the source's controller) + KindFilter; checked at declaration on both play paths (hand → new `RejectionKind::PlayPrevented`, effect → `PlayRestrictionViolation`); no target, so no character-only rule.
- 2026-12-17: `PlayedCardFilter.stat` (StatFilter) compares the played card's PRINTED definition characteristic; threshold evaluates at trigger time with NO effect bindings (validation walks it with an empty scope); definition without the stat fails loudly. PlayedCardFilter lost its unused Hash derive (ValueExpr is not Hash).
- 2026-12-17: Payment planner's selection resolution accepts kind/owner/state only — name/classification/ink/stat/group/exclude filters fail loudly there; test determinism comes from single-candidate hands (clear the opening hand first).

## AI arena foundation (add-ai-arena-foundation)
- 2026-12-17: SHA-256 moved from lorcana-cli to `lorcana_core::sha256` (pub, NIST-pinned); the CLI imports it; zero new deps.
- 2026-12-17: Deck legality lives in `lorcana-cards/src/legality.rs` (`FormatRules`, CR 1.10.1.1 defaults: ≥60, ≤4/full name, ≤2 inks, no max, no banned). `format.rs` is the RON formatter — do not confuse them.
- 2026-12-17: Format snapshots `fixtures/formats/{core,infinity}.ron` regenerate via `scripts/gen-format-snapshots.py` from pinned `research/sets/set-1/cards.json`; loader verifies canonical-content SHA-256. All 204 Set-1 cards are core-`not_legal` (rotation), infinity-`legal`; v1 AI target format is infinity.
- 2026-12-17: CR 1.10.1.3 rule modifiers live in `FormatRules::card_modifications` (map keyed by definition, not a CardDefinition field yet). Seed rule: a self copy-override relaxes the copy-count seed; the ink seed always applies (CR's Christopher Robin example).
- 2026-12-17: Collector numbers join zero-stripped (printings pad to 3 digits, lorcast doesn't). Lorcast dual-ink cards carry an `inks` array with `ink: null`.
- 2026-12-17: Errata siblings (same full name, distinct ids) are not expressible through registry validation yet; legality copy grouping already keys on `full_name()`, so no legality-side change needed later.
- 2026-12-17: crosscheck --set 1 findings pending review: if-its-not-baroque capitalization (registry "It's" vs lorcast "it's", fatal class); simba-returned-king Challenger reminder "While" vs official "When"; belle-strange-but-special generated ink-reminder wording (befuddle finding is the known committed edit).
- 2026-12-17: add-ai-arena-foundation complete (29/29): `lorcana-arena` (probe-based enumeration, run/run_recorded, telemetry shards bincode2+zstd, RandomAgent/HeuristicAgent, benchmark harness), `lorcana-wasm` (wasm-bindgen facade, node parity via `RUSTC=~/.cargo/bin/rustc wasm-pack test --node`), core decision types gained serde derives.
- 2026-12-17: Agent trait = decide(GameView, own_deck, &Knowledge, &[LegalAction]) -> usize; Knowledge is public card data (costs/inkable/characters/lore). Enumeration is probe-on-clone: guaranteed alignment with engine acceptance; ~4.6 games/s release on macOS aarch64 (330 decisions/s) — policy inference budget ~3ms/decision.
- 2026-12-17: wasm gotchas: Homebrew cargo shadows rustup (no wasm32 std) — use `RUSTC=~/.cargo/bin/rustc ~/.cargo/bin/cargo`; arena's batch module is `#[cfg(not(target_arch = "wasm32"))]`.
- 2026-12-17: crosscheck --set 1 still-open data findings for review: if-its-not-baroque capitalization, simba-returned-king Challenger reminder ("While" vs "When"), belle-strange-but-special ink-reminder wording.

## RL training loop (add-rl-training-loop, phase 2)
- 2026-12-17: Phase 2 implemented (17/19; overnight batch 6.2 + G2 assessment 6.3 open). burn-rl provides only Environment/Policy/TransitionBuffer seams; burn-train's rl feature is off-policy DQN-style only — PPO is hand-rolled on burn tensors.
- 2026-12-17: Backend decision: Flex CPU for both roles. Metal loses 3.6× at batch-1 inference; `burn-cpu` (CubeCL) needs llvm-sys and does not build on this Mac — Flex is the CPU backend of record.
- 2026-12-17: `GameView` gained per-player lore (Phase-1 view omitted the win condition); telemetry shard schema bumped to v2.
- 2026-12-17: burn gotchas: masked softmax padding must be finite (−1e9; −INF NaNs backward); Flex reorders reductions — batch-composition tolerance ~1e-3, argmax-stable.
- 2026-12-17: Smoke run (89s, 10 iters × 12 eps): vs-random 75%→100% (G1 pass), vs-heuristic 0%→37.5% climbing, 1.8 episodes/s model-in-loop; overnight batch awaits launch.
- 2026-12-18: First gate eval (iter 100, 1.2k episodes): vs-random 100% (G1 ✓), vs-heuristic 75% (G2 ✓ — bar 50%, stretch 65%). Measured on 200-game mirrored corpus. Watcher auto-bumped 2→4 workers via SIGTERM+resume exactly as designed.

## RL training loop (add-rl-training-loop, phase 2) — run results
- 2026-12-18: First full batch complete (1,500 iters / ~17k episodes / 10h): G1+G2 passed, peak 89% vs heuristic (iter 1000), best-checkpoint retention survived a collapse episode (entropy spike to 1.26, vs-heuristic 37% at ~iter 1500, recovered to 69% by cap). Stabilization follow-ups queued: KL-target tuning, entropy-floor monitoring, SPRT-gated promotion. Best artifact: runs/day1/best/ (89%).
- 2026-12-18: Pool-ratchet dynamics confirmed: mirror-plateau at 75% (iters 100-400), pool activation broke it (86% at 500, 89% at 1000), with 71-74% adaptation dips between peaks — dips are variance, not regression; best-retention is what makes them free.

## Methodology complete (add-search-and-deck-methodology, archived 2026-12-19)
- 2026-12-19: All 24 tasks landed: SPRT/Elo (exact binomial LLR), tunable strategy family (6 profiles in fixtures/strategies/, SPRT-gated promotion), IS-MCTS (decklist-fair determinization; budget table: 32 sims 0-4, 100 sims 3-1 recommended, 500 2-0, 2000 ~5h/game), synergy miner + MAP-Elites decksearch crate.
- 2026-12-19: First MAP-Elites search (6gen×12pop, 2,352 games, ~30min QoS): archive spread 9/64 cells, elites Tempo 0.576 / Disruption 0.485 (AWN+Flynn shaped by mined pairs) / Control 0.107 floor. Empty aggro/ramp/combo cells → basin init needs stronger pulls. Production run pending (bigger gen/pop/budget).
- 2026-12-19: MCTS corpus discipline: search measures even vs heuristic on vanilla decks (4-4) — strength claims must name the deck; tactical corpus (removal actions) is where search pays. Rollouts: heuristic-guided beat uniform 2-0.
- 2026-12-19: Known flake: lorcana-nn weight_sync test depends on Flex's per-process init draw (fails once, passes 3/3 on rerun) — recorded for hardening. Synergy corpus at 3 decks is trust-floor: signature combos (Beast+Sheriff+Bayou) not yet minable until the sibling cache grows.
