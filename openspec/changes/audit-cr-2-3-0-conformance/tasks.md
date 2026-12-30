# Tasks

## 1. Conformance record

- [ ] 1.1 Curate `report.md` into `docs/rules-conformance-2-3-0.md`:
  verdict table (39 CONFORMS / 6 NEEDS-TEST / 1 DIVERGES / 15 N/A / 1
  UNVERIFIED) with rule citations and repo evidence links, the ranked
  follow-ups (F1–F7 with their statuses after this change), and the
  UNVERIFIED open item (SN12 card-specific notes) stated explicitly.
- [ ] 1.2 Link the record from `docs/rules-map.md` (next to the
  authoritative-source line) and `docs/index.md`; note the
  `check-rules-currency` skill as the re-run procedure.

## 2. Pinning tests (NEEDS-TEST items testable today)

- [ ] 2.1 Prince John – Greediest of All: "for each" draws are
  all-or-nothing (CR 6.1.8) — behavior scenario, set 1.
- [ ] 2.2 Moana – Of Motunui: the mandatory all-or-nothing ready
  selection (SN9 ruling) — behavior scenario, set 1.
- [ ] 2.3 Stack-to-deck mixing: a stack moved to a deck "in any order"
  moves atomically with faceup-order knowledge preserved
  (CR 7.2.3/7.2.3.1) — state-level test with a synthetic stack.
- [ ] 2.4 Mid-play zone change: a card that changes zones during its own
  play process is played from its new zone (CR 4.3.2) — machine test per
  the golden proof.
- [ ] 2.5 Record CR 6.7.6.1 (multi-part per-player interleaving) and the
  Thomas O'Malley reveal-tie case as named pinning tasks on the set-14
  batch notes — not implementable today.

## 3. Errata findings

- [ ] 3.1 Refresh `cards/belle-strange-but-special.ron`'s stored `text`
  to the SN11 errata wording ("During your turn, you may ink an
  additional card."); re-run `crosscheck --set 1` and confirm the
  reminder-text warning clears with zero behavior change.
- [ ] 3.2 `docs/set-import-findings.md`: dated section recording the
  five SN14 Adventurous errata cards + the Jukebox erratum as
  pre-errata-snapshot drift risks for sets 10–14 (refresh snapshots or
  errata-override before encoding; cite SN14).

## 4. Divergence hand-off

- [ ] 4.1 Confirm `add-replacement-choice-ordering` exists with its spec
  delta (CR 6.5.3/6.5.8 + SN10 Rapunzel) and add the pointer from the
  tracked-limitation note in `docs/engine-model.md` to that change.

## 5. Gate

- [ ] 5.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy
  `-D warnings`, tests, strict openspec validate, vocab check, doc
  build); regenerate `docs/set-1-status.md` if scenario evidence changed.
