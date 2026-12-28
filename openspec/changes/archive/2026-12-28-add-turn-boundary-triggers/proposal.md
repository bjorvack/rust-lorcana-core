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

## Step 0 probe outcome: the gap is narrower than the proposal assumed

The expressiveness probe ran before any production code, per the
`add-engine-primitive` method, and **passed**: the existing vocabulary
already expresses every measured turn-boundary wording. The bare
`StartOfTurn`/`EndOfTurn` triggers watch every player's boundary, and
the scoping the printed text needs composes on the documented
`Predicate::ControllerIsActive` convention:

- "your turn" = boundary trigger + `ControllerIsActive` condition (the
  encoded Beast – Tragic Hero pattern already does exactly this);
- "each opponent's turn" = boundary trigger + `Not(ControllerIsActive)`
  (the Dopey – Always Playful engine pattern; the predicate's docs
  define the negation as an opponent's turn);
- "any turn" = the bare boundary trigger;
- "during an opponent's turn, whenever X" = the inner trigger X plus the
  `Not(ControllerIsActive)` window flag on its condition.

Per-turn counts, negated counts, exerted-state, and board thresholds are
all implemented condition machinery (`CountKindPlayedThisTurn`,
`EventCount { this_turn: true, owner }`, `StateFilter::Exerted`,
`ConditionExpr::Not`). So no new trigger field is added: a struct-variant
`player` scope would duplicate one behavior with two encodings, and the
spec's scenarios pin the composition directly. The remaining work
reduces to pinning the scenarios with machine tests, routing the triage
prefixes out of the unowned bucket, and documenting the convention.

## What Changes

- Player scoping on the turn-boundary triggers: your turn, each
  opponent's turn, any turn — delivered by the documented
  `ControllerIsActive` composition, pinned by machine tests per spec
  scenario (`tests/turn_actions/turn_boundary.rs`); no new trigger
  vocabulary.
- Turn-boundary trigger templates composed with the existing condition
  vocabulary, including the per-turn count and negated-count conditions
  (template work lives in `draft_templates.rs`).
- Triage routing: the prefixes move out of the unowned bucket into a
  `turn-boundary` family owned by this change.
- Documentation: the scoping convention is recorded in
  `docs/expression-semantics.md` and the deliberate-milestone note in
  `docs/engine-model.md` is corrected (the planned "controller filter on
  the trigger vocabulary" is superseded by the composition convention).

## Capabilities

### Modified Capabilities

- `expression-language`: player-scoped turn-boundary triggers via the
  composition convention; see the spec delta.

## Impact

- `crates/lorcana-core/tests/turn_actions/turn_boundary.rs` (new pin
  tests), `crates/lorcana-cli/src/triage_abilities.rs`,
  `crates/lorcana-cli/src/draft_templates.rs`,
  `docs/expression-semantics.md`, `docs/engine-model.md`.

Measured: 43 findings (set 5 ×9, set 6 ×7, set 8 ×6, set 9 ×3, set 12
×12, set 14 ×6).
