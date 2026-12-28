# Proposal

## Why

The Set 3 batch (encode-set3-08) left Friar Tuck - Priest of Nottingham
Pending: "The player or players with the most cards in their hand
chooses and discards a card" ranks players by a count and acts through
the winner(s). The vocabulary has no player-ranking selection:
`ValueExpr::MaxPlayerCount` requires `owner: Opponent` and yields a
count rather than a player set, and `SelectionExpr::Player` is unwired
(zero references, no criterion field).

## What Changes

- Player-ranking selection: rank players by a counted query ("the most
  cards in their hand"), tie-breaking by the repo's documented total
  order, and let the ranked winner set act as a chooser or iteration
  scope.
- Wiring for `SelectionExpr::Player` (or its typed replacement) with
  the criterion field; semantic validation of the criterion's scopes.

## Capabilities

### Modified Capabilities

- `expression-language`: the player-ranking selection vocabulary.
- `effect-resolution`: winner-set resolution through the pending-choice
  flow.

## Impact

- `crates/lorcana-core/src/expression/`, the selection evaluator,
  `docs/expression-semantics.md`. Unblocks Friar Tuck and later-set
  player-ranking wordings.
