# Skill: Rules Currency Check

# Check rules currency

Verify the repo's rules baseline is the current official Disney Lorcana
Comprehensive Rules, and that the engine still conforms to it. Use this
skill whenever: a new set is imported or its snapshot pinned; a set is
closed (`verify-set-complete`); the user asks about rules currency, the
CR version, or errata ("are the rules up to date?", "did the CR
change?"); a design doc cites a CR section and the citation matters; or
at least once per released set as part of the set campaign.

## Baseline record

- The pinned baseline lives in [`docs/rules-map.md`](../../../docs/rules-map.md)
  (authoritative-source line: version, effective date, official PDF URL).
- The engine-facing delta of the last audit lives in
  [`docs/rules-conformance-2-3-0.md`](../../../docs/rules-conformance-2-3-0.md)
  (verdict table + follow-ups; created by this skill's procedure, kept
  current by each run).
- The baseline was CR 2.3.0, effective 2026-10-16, when this skill was
  created (2026-12-30). That is a snapshot of the past, not authority —
  step 1 below decides what is current.

## Procedure

1. **Establish the current official version.** The official source is
   Ravensburger's PDF on `files.disneylorcana.com` (the per-release
   `CRUpdate_EN_<Mon>-<YYYY>.pdf` pattern). The practical index is
   `https://duels.ink/rules/en/history` — every version with effective
   dates and per-version sha256 — and `https://lorcana.gg/rules/comprehensive-rules/`
   mirrors the current text with stable anchors. Record: version,
   effective date, official URL, sha256. If the duels.ink transcription
   and the official PDF disagree, the PDF wins.
2. **Compare against `docs/rules-map.md`.** If the version differs from
   the pinned baseline, the repo is stale: continue to step 3. If it
   matches, still scan the newest set's release notes ("set notes") for
   rulings and errata — those arrive between CR versions and bind
   committed cards (precedent: SN11's Belle – Strange but Special wording
   errata was behavior-neutral but text-visible).
3. **On a version bump, extract the delta before touching anything.** The
   CR carries an "Update Summary"; duels.ink's version-compare view lists
   the changed rules with old/new wording. Collect: substantive rule
   changes (with rule numbers), renumberings, rewordings with behavioral
   teeth vs cosmetic ones, new keywords, and glossary changes.
4. **Conformance-audit the delta and the set-notes rulings** against the
   engine, item by item, with the verdict scale the 2.3.0 audit
   (`audit-cr-2-3-0-conformance`, archived; pattern: CONFORMS with cited
   code/doc evidence, DIVERGES, NEEDS-TEST, NOT-APPLICABLE for
   queued-set mechanics, UNVERIFIED). Evidence rules: quote the rule for
   every CR claim; cite file+line or doc section for every repo claim;
   never trust a briefing list — verify each item (the 2.3.0 audit
   corrected two of its own briefing items).
5. **Land the findings as OpenSpec work, never as inline fixes.**
   - Update `docs/rules-map.md`'s authoritative-source line and every
     design-doc CR citation whose meaning changed.
   - Write/refresh `docs/rules-conformance-<version>.md` with the verdict
     table and ranked follow-ups; retire the previous version's file if
     fully superseded.
   - Each DIVERGES item becomes its own OpenSpec change (engine semantics
     + spec delta + regression test citing the rule).
   - NEEDS-TEST items become pinning tests for existing behavior — either
     in this change or named as tasks in the queued-set change that makes
     them testable.
   - Errata to already-imported sets: check committed card text vs the
     official wording (`crosscheck` drift) and record the refresh in the
     set's import findings. Errata to queued sets: note it on the import
     path so the snapshot refresh happens before encoding.
6. **Gate and memory.** Run `scripts/docker-run.sh ./scripts/check.sh`
   green before declaring done, and record the new baseline (version,
   effective date, audit outcome, follow-up pointers) in
   `.opencode/memory.md` so the next session starts from it.

## Cautions

- Set notes are official for rulings and errata; third-party mirrors
  (duels.ink, lorcana.gg) are transcription aids with their own
  annotations — the 2.3.0 audit caught a duels.ink "DR 1" house-rule
  annotation that is NOT official text.
- "Latest" means latest *official English* text; do not import
  third-party interpretations of ambiguous rules into the engine — record
  the ambiguity and the official source's silence instead.
- Multi-language CRs exist; the English text is the official version for
  gameplay purposes (CR 1.1.4).
