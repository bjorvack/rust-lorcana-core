# Design

## Context

Card `text` is display data and must never be parsed at runtime (design invariant 4). The audit is a test/CLI-time check over card files, not engine behavior. A first heuristic pass found Anna as the only confirmed ownership mismatch; hits for "another"/"other" on Support, Bodyguard and Musketeer cards were keyword false positives. An ability-header count (ALL-CAPS ability names in `text` versus encoded abilities) found Mickey – Wayward Sorcerer with 2 named abilities and 1 encoded. Jasmine – Queen of Agrabah, John Silver and Tamatoa encode one printed "when you play and whenever he quests" ability as two abilities, so the count must allow one name to cover several encoded abilities.

## Goals / Non-Goals

**Goals:**
- Remove the known defect with a regression test that would have failed before the fix.
- Make wording-versus-data mismatches reviewable instead of discovered by accident.

**Non-Goals:**
- Auto-deriving behavior from text, or blocking the build on heuristic hits.
- Re-reviewing mechanics unrelated to selection ownership and quantity wording.

## Decisions

1. **Audit is advisory, with a checked-in allowlist.** A test scans `text` (outside reminder parentheses) for trigger words and checks the matching typed field exists (e.g. "opposing" requires an `Opponent` owner in a selection). Hits not on an allowlist fail the test. The allowlist lives in the coverage matrix `interpretation` field so exceptions carry a reason. Alternative: a lint without an allowlist; rejected because keyword-reminder false positives would train people to ignore it.
2. **Word-to-field table is data in the test, not engine code.** Table: "opposing" → owner Opponent; "another"/"other" → `exclude` or non-source reference; "your" → owner You; "up to" → `UpTo` quantity; "may" → `Optional`.
3. **Negative tests assert legality, not just outcome.** Each ownership fix asserts the illegal target is absent from the offered choices.

4. **Ability-count check is a hard failure, not advisory, and it stays after schema v2.** It is the interim guard until `simplify-card-expression-schema` adds `Unencoded` placeholders and `add-set-import-command` adds the source comparison. After that it remains as an independent cross-check: a test that compares printed ability names with encoded names, catching a hand-written card with neither a placeholder nor an encoding. Each printed ability name must be covered by at least one encoded ability; keyword lines are excluded. Unlike the word heuristic it has no false positives on current data apart from the multi-trigger case, which `simplify-card-expression-schema` turns into one named ability with several triggers.

## Risks / Trade-offs

- Heuristic false positives add allowlist noise. Mitigation: skip reminder text and keyword-only cards.
- Heuristic false negatives remain possible. The audit reduces risk but does not replace official-text review (task 5.2 of the archived Set 1 content change).
