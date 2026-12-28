# Proposal

## Why

The all-sets probe (sets 5–14, `probe/report.md`) measures 15 triggered
abilities whose events the runtime already records but no trigger reads:
11 "whenever a card is put into your inkwell" wordings (10 in set 6,
concentrated — the ink engine lands a card there every turn) and 4
"Whenever you pay 2 {I} or less to play a card …" wordings (all set 12).
`EventKind::InkedCard` and `EventKind::PaymentApplied` exist in the event
log; `TriggerExpr` has no variant for either, so the importer cannot type
these abilities and they stay placeholders.

## What Changes

- An inkwell trigger variant watching `EventKind::InkedCard`, scoped to
  whose inkwell and whose card (any card, or the source's controller's).
- A payment-observation trigger variant watching
  `EventKind::PaymentApplied`, matching on the paid kind and an amount
  bound (exactly, or less), for play-purpose payments.
- Semantic validation rejecting scopes the events cannot identify.
- Draft templates and triage routing for the two prefixes.

## Capabilities

### Modified Capabilities

- `expression-language`: the two trigger variants; see the spec delta.

## Impact

- `crates/lorcana-core/src/expression/values.rs` (`TriggerExpr`), the
  trigger watcher, `crates/lorcana-cli/src/draft_templates.rs` and
  `triage_abilities.rs`, `docs/expression-semantics.md`.

Measured: 15 findings (11 inkwell: set 5 ×1, set 6 ×10; 4 payment
observation: set 12 ×4).
