# Proposal

## Why

The engine's guarantee — it always follows the current official rules —
was verified by a full conformance audit against CR 2.3.0 (effective
2026-10-16, confirmed latest; official PDF sha256-verified; report in
`report.md`). Result: 39 items conform with cited evidence, 15 are
not-applicable to queued sets, 6 plausibly conform but have no pinning
test, exactly 1 diverges (replacement-effect choice among applicants,
CR 6.5.3/6.5.8 — reachable today via committed set-2 card Rapunzel –
Ready for Adventure), and one set-notes erratum touches a committed set-1
card's stored text (Belle – Strange but Special, wording-only). The
verdicts and their citations must become durable repo records and tests
so the next audit — run by the `check-rules-currency` skill — starts from
landed evidence instead of a session's memory.

## What Changes

- A durable conformance record: `docs/rules-conformance-2-3-0.md`
  (curated from `report.md`: verdict table, source citations, ranked
  follow-ups), linked from `docs/rules-map.md` and `docs/index.md`.
- Pinning tests for the NEEDS-TEST items whose shapes exist today:
  all-or-nothing "for each" draws (Prince John – Greediest of All), the
  all-or-nothing ready selection (Moana – Of Motunui), shift-stack moves
  into a deck "in any order" (CR 7.2.3/7.2.3.1), a mid-play zone change
  replaying the card from its new zone (CR 4.3.2). Items testable only
  with queued-set cards (CR 6.7.6.1 multi-part interleaving, Thomas
  O'Malley reveal ties) are recorded as named tasks on their queued-set
  batches, not forced.
- The Belle – Strange but Special stored `text` refresh to the SN11
  errata wording (cosmetic; behavior already conforms).
- Errata/snapshot-drift findings recorded for the import path: the five
  SN14 Adventurous errata cards and the Jukebox erratum live in sets
  10–14 whose pinned snapshots carry pre-errata text — noted in
  `docs/set-import-findings.md` so the snapshot refresh happens before
  those sets encode.
- The one DIVERGES item gets its own change: see
  `add-replacement-choice-ordering` (authored alongside this change;
  CR 6.5.3/6.5.8 + SN10 Rapunzel ruling).
- Expiry-caused triggers (CR 3.4.1.2, the vacuous end-of-turn step 3
  recorded at `docs/engine-model.md`) and the SN12 card-specific notes
  (URL not located during the audit) are recorded as named open items —
  not silently dropped.

## Capabilities

No capability deltas: this change pins existing conforming behavior,
records findings, and refreshes display text. (skip_specs.)

## Impact

- `docs/rules-conformance-2-3-0.md` (new), `docs/rules-map.md`,
  `docs/index.md`, `docs/set-import-findings.md`,
  `docs/set-1-status.md` (regenerated).
- Set-1 cards: `cards/prince-john-greediest-of-all.ron` /
  `cards/moana-of-motunui.ron` (scenario evidence only if missing — no
  encoding change), `cards/belle-strange-but-special.ron` (text field).
- Tests: `crates/lorcana-core/src/state/game/tests.rs` (stack-to-deck),
  `crates/lorcana-core/src/resolution/machine/tests.rs` (mid-play zone
  change), `crates/lorcana-cards/tests/set_one_behavior.rs` (Moana,
  Prince John scenarios).
- Depends on nothing; parallel-safe with the set-3/4 card work (touches
  only set-1 data) and the location-templates work (touches only
  lorcana-cli).
