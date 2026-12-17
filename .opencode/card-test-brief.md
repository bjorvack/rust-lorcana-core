# Card behavior test — subagent reference pack

You are writing ONE behavior test for ONE Lorcana card. The test design — scenario,
arrangement, actions, assertions, test name — is yours. This file is only the
harness contract and the mechanical rules the build enforces.

## Files you may modify
- `crates/lorcana-cards/tests/set_one_behavior.rs` — append your test at the end.
- `cards/sets/set-1-coverage.ron` — your card's entry only.
- Nothing else. Create NO new files; if you need scratch analysis, use shell one-liners.

## Machine-checked requirements
1. Your test body must contain the literal quoted definition ID, e.g. `"lantern"`.
   The coverage matrix reads test bodies to derive the card's status.
2. In the coverage entry for your card: set `status: Verified` and APPEND your test
   as `"set_one_behavior::<your_test_name>"` to the `tests:` list. Never remove or
   replace existing references. Never create a duplicate `status:` field.
3. Never modify card RON files or engine code. If the engine contradicts your
   expectation, adapt the test to observed real behavior — but never weaken it into
   a vacuous test.

## Harness API — `crates/lorcana-cards/tests/support/mod.rs`
Verify every signature there before using it. Do not invent methods or arguments.

Scenario builders (all return `&mut Self`, chainable):
- `BehaviorScenario::new()`
- `.card_in_hand(label, player, definition_id)`
- `.card_in_play(label, player, definition_id)` — play zone; also registers the object
- `.card_in_discard(label, player, definition_id)`, `.card_in_deck(...)`, `.cards_in_inkwell(player, definition_id, count)`
- `.arrange_object(label, ObjectArrangement::new().ready().dry().damage(n))`
- `.lore(player, n)`, `.active_player(player)`
- `.script([...])` — queue `ChoiceScript` answers
- `.begin_behavior()` — watermark; event assertions only see events after this

Drivers (each pumps resolution to completion):
- `.play_card(label)`, `.activate_ability(label, ability_id)`, `.quest(label)`,
  `.challenge(challenger, defender)`, `.end_turn(player)`

Assertions:
- `.expect_in_play(label, player)`, `.expect_not_in_zone(label, zone, player)`
- `.expect_in_zone(label, zone, player)`, `.expect_zone_count(zone, player, n)`
- `.expect_object_state(label, ready: bool, drying: bool, damage: u32)`
- `.expect_lore(player, n)`, `.expect_characteristic(label, Characteristic, i32)`
- `.expect_keyword(label, KeywordKind, present: bool)`
- `.expect_behavior_event(EventExpectation::new().kind(EventKind::X).cause(EventCause::Y).affected(&["label"]))`
- `.expect_event_order(&[EventKind::A, EventKind::B])`
- `.expect_command_rejected(TurnCommand::...)`

## Choice scripting — the one rule that matters
The pump answers pending choices from the script queue **in order**. A driver call
triggers resolution immediately, so script BEFORE the driver call that causes the
choice:

```rust
scenario
    .begin_behavior()
    .script([ChoiceScript::cards(&["victim"])])
    .play_card("break");
```

`ChoiceScript` variants (exact, from support/mod.rs): `Optional(bool)`,
`Cards(Vec<String>)`, `AllCards`, `Players(Vec<PlayerId>)`, `Mode(usize)`,
`Modes(Vec<usize>)`, `CostBranch(usize)`, `Ordering(Vec<String>)`,
`ReplacementFirst`, `BagFromSource(String)`, `FirstBag`.
`Cards` matches a card-selection choice; `BagFromSource` is for bag abilities keyed
by source label. The pump fails loudly on unscripted choices, kind mismatches,
non-candidate labels, and unused leftover scripts.

Useful enums: `EventKind` and `Characteristic` in `lorcana_core::expression::values`,
`EventCause` in `lorcana_core::state::events` (`Command`, `Ability`, `Replacement`,
`Rule`), `Zone`, `Visibility`, `PlayerId::new(1)` / `p2 = PlayerId::new(2)`.

## Common pitfalls (observed failures — avoid)
- NEVER use codegraph/explore tools: a single response can be 24K characters and
  will trigger context compaction, which destroys your research. Use
  `grep -n` to locate and `sed -n 'X,Yp' file` for small ranged reads (≤60 lines).
- EXPLORATION BUDGET: at most 6 read/grep/glob calls before you write the test.
  If the task prompt includes a FACTS section, trust it — it was pre-verified by
  the orchestrator and needs no re-checking.
- If you genuinely need broader research (large files, many lookups), do NOT read
  them yourself: spawn ONE explore subagent with a narrow question and use only
  its summary. Keep your own context small.
  The brief plus the card RON are enough. If you have not written the test after
  6 reads, write it anyway with what you have and let compile errors guide fixes.
- Your toolset has NO `search` tool. If your environment prompt mentions one, ignore
  it — locate things with grep/read/glob and run shell commands instead. Never get
  stuck retrying a tool that returns "No tool named ... available".
- Playing a card consumes it; never call a driver twice for one card.
- NEVER guess card stats (cost, willpower, keywords) — read the card's RON file
  and use the printed numbers. Wrong costs make scenarios unpayable.
- Characters enter play DRYING: a freshly played character is
  `(ready: true, drying: true, damage: 0)`. Pre-arranged objects keep whatever
  you arranged.
- Payment events are recorded with cause `Command`, never `Ability` — do not
  assert an Ability-cause PaymentApplied. Prove cost effects by state
  (e.g. a play succeeding with deliberately short ink) and payment provenance.
- Selection candidates come from the card's own query — read the card RON's
  `target`/selection fields and arrange a target that actually satisfies them.
- `.script(...)` after the driver call is too late.
- Existing tests in `set_one_behavior.rs` are the best style reference — read two
  before writing yours.

## Commands
```
cargo test -p lorcana-cards --all-features --test set_one_behavior <your_test_name>
cargo test -p lorcana-cards --all-features --test set_one_catalog
cargo fmt --all
cargo run -q -p lorcana-cli -- gaps | head -2   # your card must leave the Encoded list
```
If the test does not pass after 3 fix attempts, STOP and report the exact errors.
