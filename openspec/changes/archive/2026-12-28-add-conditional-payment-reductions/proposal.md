# Proposal

## Why

The ability triage confirms two pending wordings need a conditional
payment reduction the vocabulary lacks: Belle's House ("If you have a
character here, you pay 1 {I} less to play items") and Pride Lands ("If
you have a Prince or King character here, you pay 1 {I} less to play
characters"). `CreatePaymentReduction` carries an amount, a kind, and a
duration — no condition.

## What Changes

- A condition on created payment reductions, evaluated while the
  reduction is pending: the reduction applies only while the condition
  holds, expiring otherwise.
- Semantic validation: the condition's scopes resolve against the source.

## Capabilities

### Modified Capabilities

- `payments`: created payment reductions honor an activation condition.
- `expression-language`: the condition field on `CreatePaymentReduction`.

## Impact

- `crates/lorcana-core/src/expression/effects.rs`, the payment planner,
  `docs/costs-and-payments.md`.
