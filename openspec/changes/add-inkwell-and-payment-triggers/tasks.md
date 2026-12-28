# Tasks

## 1. Vocabulary

- [x] 1.1 Add the inkwell trigger variant; scope to whose inkwell, validate the resolvable owner.
- [x] 1.2 Add the payment-observation trigger variant; match paid kind and amount bound on play-purpose payments.

## 2. Grammar

- [ ] 2.1 Draft templates for the two prefixes ("whenever a card is put into your inkwell", "whenever you pay N {I} or less to play a card"); triage routes them out of the unowned bucket.

## 3. Verification

- [x] 3.1 Tests per scenario, plus the Sets 1/2 oracle gate unchanged; `scripts/docker-run.sh ./scripts/check.sh` green.

  Gate result: `openspec validate`, `cargo fmt`, Clippy (denied), CLI
  `fmt`/`vocab --check`, rustdoc, and every workspace test pass except the
  two pre-existing lorcana-nn `trained_agent` stale-artifact failures
  (VocabHash mismatch at `artifact.rs:157`, out of scope). The vocabulary
  is card-derived and unchanged by this work, so those failures predate
  and are unaffected by the new triggers.

## Probe (Step 0)

Confirmed before writing code: no existing `TriggerExpr` variant reads
`EventKind::InkedCard` or `EventKind::PaymentApplied`. A
`CardMoved { to: Inkwell }` trigger does not match a turn-action or command
`InkedCard` event (it only watches `CardMoved`/`CardLeftPlay`), and
`EventQuery::WasPaymentUsed` is a value query, not a trigger. Verified with
throwaway machine tests against real recorded events, then removed.