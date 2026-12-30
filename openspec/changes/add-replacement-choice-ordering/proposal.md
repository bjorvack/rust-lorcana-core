# Proposal

## Why

The CR 2.3.0 conformance audit (`audit-cr-2-3-0-conformance`) found
exactly one divergence: when several replacement effects apply to the
same proposed event, the engine applies them in a fixed order
(victim-own first, then definition id) instead of letting the affected
player choose — CR 6.5.3, with 6.5.8's duplicate-instance rule (the
player chooses which instance applies and the other ceases to exist).
The main spec already requires this ("Replacements rewrite before events
occur": affected-player choice, no duplicate stacking) — the
implementation lags its own contract, and the gap is reachable today:
Rapunzel – Ready for Adventure (committed set 2) is the SN10 ruling's
card.

## What Changes

- Affected-player choice at the rewrite seam: when more than one
  replacement applies to a proposed event, the affected player chooses
  which applies; unchosen duplicates of the same effect cease to exist
  (CR 6.5.8); distinct effects resolve in the chosen order per CR 6.5.3.
- Self-replacement remains first, unchanged.
- Choice plumbing rides the existing typed-choice machinery (scriptable
  in scenarios; loud when unscripted), replacing the fixed-order
  application recorded at `docs/engine-model.md` (tracked limitation).
- A regression scenario on the committed card (Rapunzel, two applicable
  instances → one event → player chooses → the other ceases).

## Capabilities

### Modified Capabilities

- `effect-resolution`: the replacements requirement gains the
  choice/duplicate scenarios its body already claims.

## Impact

- `crates/lorcana-core/src/resolution/machine/**` (rewrite resolution,
  proposed-event facts, choice offering), machine tests, one set-2
  behavior scenario + coverage-evidence update if the scenario shape
  requires it, `docs/engine-model.md` (tracked-limitation note →
  implemented, citing CR 6.5.3/6.5.8 and SN10).
- Authored alongside `audit-cr-2-3-0-conformance` (its follow-up F1);
  implementation sequenced after the current parallel card/template work
  drains.
