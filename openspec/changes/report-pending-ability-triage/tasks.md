# Tasks

## 1. Report

- [x] 1.1 `triage --abilities [--set N ...] [--json]`: walk every Unencoded ability and action effect in the configured sets; classify template hit / grammar extension (tracked family + owner, unowned visible) / primitive need (owning change) / interpretation need; total order (set, card, ability).
- [x] 1.2 Primitive needles for the seven queued candidates; reminder text stripped before matching.

## 2. Queue sync

- [x] 2.1 Run over Sets 1-4: 261 placeholders — 1 template hit, 191 grammar extensions, 69 primitive needs, 0 interpretation needs. All seven primitive candidates confirmed (every one owns findings).
- [x] 2.2 The two unowned families the report surfaced became new changes: `extend-draft-templates-activated-abilities` (40) and `extend-draft-templates-modal-effects` (6); their triage owners are wired. `other` (50) is the hand-encoding residue owned by the D/E batches against existing primitives.

## 3. Gate

- [x] 3.1 Tests: total classification, determinism (text and JSON), primitive owners exist on disk.
- [ ] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green except the pre-existing stale trained artifact.
