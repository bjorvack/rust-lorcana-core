# Tasks

## 1. Report

- [x] 1.1 `triage --abilities [--set N ...] [--json]`: walk every Unencoded ability and action effect in the configured sets; classify template hit / grammar extension (tracked family + owner, unowned visible) / primitive need (owning change) / interpretation need; total order (set, card, ability).
- [x] 1.2 Primitive needles for the queued candidates; reminder text stripped before matching.

## 2. Queue sync

- [x] 2.1 First run: 261 placeholders — 1 template hit, 191 grammar extensions, 69 primitive needs, 0 interpretation needs. All seven primitive candidates confirmed (every one owns findings).
- [x] 2.2 The two unowned families the report surfaced became new changes: `extend-draft-templates-activated-abilities` and `extend-draft-templates-modal-effects`; their triage owners are wired.
- [x] 2.3 Retriaged after the expressiveness probes (a machine test pins a "while here" static over `StaticTarget::Query` with `at_location: Source` end-to-end; the trigger and predicate layers were already tested): the location-condition, once-per-turn, and opponent-choice candidates were confirmed expressible and discarded; primitive needs fell 69 → 21. The activated reclassification also split the research-kind mislabels ("You pay N {I} less for the next X" is a next-play reduction, not an activated ability) into their own interpretation reason.
- [x] 2.4 Final triage: 261 placeholders — 1 template hit, 195 grammar extensions, 21 primitive needs, 44 interpretation needs (40 activation costs missing from stored text, 4 research-kind mislabels). Confirmed primitives: `add-location-move-primitives` (15), `add-hand-inkability-modifier` (3), `add-conditional-payment-reductions` (2, new change), `add-deck-construction-copy-limits` (1).

## 3. Gate

- [x] 3.1 Tests: total classification, determinism (text and JSON), primitive owners exist on disk.
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green except the pre-existing stale trained artifact.
  - Superseded 2026-12-29: the retuned-policy promotion (trained.json bound to vocab sha 136653df) turned the artifact tests green — the full gate now passes with no exceptions (GATE_EXIT=0, openspec 86/86).
