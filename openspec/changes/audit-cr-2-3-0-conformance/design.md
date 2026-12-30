# Design

## Context

The `check-rules-currency` skill's first full run (2026-12-30) audited the
engine against CR 2.3.0 — the current official version (effective
2026-10-16, Hyperia City; official PDF sha256-verified live). The full
report with per-item citations is `report.md` in this change; the curated
verdict table becomes `docs/rules-conformance-2-3-0.md`. The audit
verified every item against quoted rule text and cited file+line evidence
— it corrected two items from its own briefing (shift-stack mixing is a
2025 rule renumbered in 2.0.0, not a 2.3.0 change; last-known
characteristics is CR 6.7.7, not a section-7 change), which is the
evidence discipline this change preserves.

## Goals / Non-Goals

- Goals: durable verdict record; pinning tests for conforming behavior
  that only design evidence currently protects; the errata findings on
  the right teams' paths; the one divergence scoped into its own change.
- Non-Goals: no engine-semantics changes (the divergence is
  `add-replacement-choice-ordering`); no re-encoding of cards; no
  snapshot refresh for queued sets (import-path note only); no
  Tournament-Rules work (format-level).

## Decisions

### D1 — The record is a per-version doc, curated from the report

`docs/rules-conformance-2-3-0.md` carries the verdict table with rule
citations and repo evidence, summarized per the no-large-rules-text rule
(link official sources; quote sparingly). Each future audit version gets
its own file; a fully-superseded file is retired by the next run. The
raw `report.md` stays in this change for provenance.

### D2 — Pin tests where the shape exists; defer the rest loudly

NEEDS-TEST items split by testability today: Prince John all-or-nothing
draws and Moana all-or-nothing ready (committed set-1 cards → behavior
scenarios); stack-to-deck mixing (state-level zones test, synthetic —
the rule is about stack moves, not a specific card); mid-play zone
change (machine test, synthetic announce/replay shape per the golden
proof). CR 6.7.6.1 multi-part interleaving and Thomas O'Malley reveal
ties need set-14 cards — recorded as named tasks on their queued batches
(`encode-set4-*`/set-5 notes) instead of forced synthetic stand-ins that
would not survive rewording.

### D3 — Errata findings ride the import path, not this change

The five SN14 Adventurous errata cards and the Jukebox erratum belong to
sets 10–14 whose snapshots predate the errata. `docs/set-import-findings.md`
gains a dated section so the snapshot refresh (or errata override, the
Befuddle mechanism) happens before those sets encode — otherwise
`import-set --check`/crosscheck would bless stale text. Belle (set 1) is
the only committed-card erratum: a cosmetic `text` refresh now, behavior
unchanged, crosscheck re-run to confirm only the warning clears.

### D4 — The divergence is authored, not deferred

`add-replacement-choice-ordering` (CR 6.5.3/6.5.8 + SN10 Rapunzel:
affected player chooses among applicable replacements; duplicates of one
effect — unchosen ceases) is authored alongside this change with its spec
delta and regression test, implementation delegated after the current
parallel work drains. The tracked fixed-order limitation at
`docs/engine-model.md` gains a pointer to the new change.

## Risks / Trade-offs

- Pinning tests can ossify an accidental behavior — mitigated: each test
  cites its CR rule in the assertion comment, per the house pattern
  ("CR 4.7.2" style), so a divergence reads as a rules bug, not a test to
  relax.
- The SN12 card-specific notes remain unverified (URL unfound) — recorded
  as an explicit open item in the record rather than silently omitted.

## Migration Plan

Docs + tests + one cosmetic text field; no data migration. The
conformance record becomes the baseline the next `check-rules-currency`
run diffs against.

## Open Questions

- None blocking. F4 (expiry-caused triggers, CR 3.4.1.2) and F2's
  Under-the-Sea encoding test are recorded for their owning queued
  changes; neither is implementable today.
