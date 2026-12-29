# Proposal

## Why

Encoding set 3 batch 04 hit a second vocabulary gap at verification time: Lucky Dime ("{E}, 2 {I} — Choose a character of yours and gain lore equal to their {L}") encodes its payoff as `ValueExpr::Stat(characteristic: Lore, of: Binding("chosen"))`, and the state engine's `Stat` reference resolution supports only `Source`/`ThisCard` (plus the special-cased `PaidWith` historical read) — the activation fails loudly with `UnsupportedValue("reference not supported by the state engine")`. No supported encoding expresses "the chosen character's {L}" today: `DamageOn` and the new dynamic cost filter both resolve bindings through `resolve_value_reference`, but `Stat` does not. The committed corpus has no `Stat(of: Binding)` use yet, so lucky-dime is the first — and its declarative scenario is written and ready, currently withheld with the entry honestly left `Encoded`.

## What Changes

- Extend `ValueExpr::Stat`'s reference resolution to `Binding` references via the existing `resolve_value_reference` path with the same exactly-one-live-object rule the dynamic cost filter applies (CR 4.6.2 resolution-time characteristic reads of an in-play object).
- Keep `Source`/`ThisCard` behavior byte-identical; keep the `PaidWith` special case (last-known historical read) unchanged — a binding read is a live read, documented as such.
- Unresolvable references (empty binding, dissolved object) fail loudly with typed errors, matching `DamageOn`'s semantics.
- Unblocks `cards/lucky-dime.ron` verification: land the prepared `scenario::lucky-dime` and flip the entry to `Verified`.

## Capabilities

- expression-language: one ADDED requirement (bound-object characteristic reads).

## Impact

- crates/lorcana-core (state eval value resolution) — shared primitives only; no card-ID branches.
- `cards/sets/set-3-behavior.ron` + `cards/sets/set-3-coverage.ron`: lucky-dime scenario + Verified flip.
- Design docs: `docs/expression-semantics.md` notes the live read on bindings.
