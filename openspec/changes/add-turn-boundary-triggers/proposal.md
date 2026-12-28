# Proposal

## Why

The all-sets probe (sets 5–14, `probe/report.md`) measures 43 triggered
abilities keyed on turn boundaries: "At the start of your turn, if …"
(12), "At the end of your turn, [if] …" (22), "At the end of each
opponent's turn …" (1), and "During an opponent's turn, when/whenever …"
(8). `TriggerExpr::StartOfTurn`/`EndOfTurn` exist but carry no player
scope, so "each opponent's turn" cannot be typed, and no template family
covers the prefix — the whole family lands in the triage's unowned
bucket. The condition shapes ("if this character is exerted", "if you
have N or more exerted characters", per-turn counts like "if you played
2 or more characters this turn" or "if you didn't put any cards into
your inkwell this turn") ride on the existing condition machinery; the
count conditions need the per-turn event queries the event log already
records.

## What Changes

- Player scoping on the turn-boundary triggers: your turn, each
  opponent's turn, any turn.
- Turn-boundary trigger templates composed with the existing condition
  vocabulary, including the per-turn count and negated-count conditions.
- Triage routing: the prefixes move out of the unowned bucket.
- Semantic validation for scopes that cannot be resolved.

## Capabilities

### Modified Capabilities

- `expression-language`: the scoped turn-boundary triggers; see the spec
  delta.

## Impact

- `crates/lorcana-core/src/expression/values.rs` (`TriggerExpr`), the
  turn-boundary watcher, `crates/lorcana-cli/src/draft_templates.rs` and
  `triage_abilities.rs`, `docs/expression-semantics.md`.

Measured: 43 findings (set 5 ×9, set 6 ×7, set 8 ×6, set 9 ×3, set 12
×12, set 14 ×6).
