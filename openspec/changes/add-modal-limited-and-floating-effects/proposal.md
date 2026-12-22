# Proposal

## Why

Many later cards need effect shapes the vocabulary lacks: "choose one", once-per-turn limits, play from discard or deck, delayed triggers independent of the source staying in play, and general replacement effects.

## What Changes

- Modal effects (choose one, choose both) with a recorded mode choice and legality when no mode is possible.
- Usage limits attached to ability instances, counting only successful resolution ("once per turn", "once during your turn").
- Play and move commands that do not assume a hand origin (discard, deck, under cards).
- Floating triggers that outlive their source; partial-scope replacement effects; damage that ignores Resist.

## Capabilities

### Modified Capabilities

- `effect-resolution`: see the spec delta.

## Impact

These are the most frequent gaps per card after the basics. Estimated: medium; will be driven by the unencoded-wording triage, likely split into several rounds like sets 2.

Planned only. Not scoped against the later-set snapshots yet: refine after the all-sets dry run (`add-importer-vocabulary-for-later-sets`).
