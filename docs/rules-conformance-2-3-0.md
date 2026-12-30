# Rules conformance record — Comprehensive Rules 2.3.0

This is the durable, engine-facing record of the rules-currency audit of
**Disney Lorcana CR 2.3.0** (Hyperia City, effective 2026-10-16) against
this repository, run on **2026-12-30** with the `check-rules-currency`
skill. The raw audit evidence — every item with its quoted rule text and
file:line citations — is `openspec/changes/audit-cr-2-3-0-conformance/report.md`
(kept for provenance); this document curates the verdicts, the ranked
follow-ups, and the open items. The next audit run diffs against this file
and writes its own per-version record.

## Baseline

- **Authoritative source:** [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf),
  effective 2026-10-16; the official PDF was downloaded and hash-verified
  during the audit (sha256 `8b7a458169978a13b688493d4b24d713bdc8baee32ce5e774b0515079a0b91fe`).
  The [lorcana.gg mirror](https://lorcana.gg/rules/comprehensive-rules/)
  carries the same 2.3.0 text with stable anchors; the PDF governs.
- **Currency:** duels.ink's version history lists 2.3.0 as the newest
  version; nothing newer existed as of 2026-12-30.
- **Tournament Rules** (effective 2026-07-14) are a separate document
  covering tournament types, set legality, and the banned list. They are
  format-level only and out of engine scope; the research snapshots'
  `legalities` fields are the repo's only consumer.
- Set notes SN9–SN14 (Fabled through Hyperia City) were checked for rulings
  touching implemented mechanics; their findings ride below.

## Verdict summary

The audit covered the 2.3.0 Update Summary (11 substantive changes, 8 QoL
updates, 7 glossary updates), the parent checklist it was briefed from
(verified and corrected item by item), SN9–SN14 rulings, and the
high-risk areas of [`rules-map.md`](rules-map.md). Verdicts as reported:

| Verdict | Count | Meaning |
| --- | --- | --- |
| CONFORMS | 39 | evidence cited (code, docs, or committed tests) |
| NEEDS-TEST | 6 | plausibly conforms; no committed pinning test at audit time |
| DIVERGES | 1 | delta described; owned follow-up |
| NOT-APPLICABLE | 15 | queued-set mechanics/keywords/multiplayer |
| UNVERIFIED | 1 | SN12 card-specific notes (see below) |

**Curation correction — Prince John moves from NEEDS-TEST to DIVERGES.**
The report classified "Prince John draws all or nothing" (CR 6.1.8) as
NEEDS-TEST, but the committed evidence shows the engine does not conform:

- CR 6.1.8's own example is this exact card: *"If the opponent discards 2
  cards, then the active player may draw 2 cards. The active player can't
  choose to draw only 1 card. They must choose to draw either 2 cards or
  none at all."*
- The committed encoding is one trigger per discarded card with an
  independent optional single draw (`cards/prince-john-greediest-of-all.ron`:
  `TriggerExpr::CardDiscarded` + `Optional(Draw(Fixed(1)))`); one discard
  event is recorded per card, so a batch discard is one trigger opportunity
  per card (documented in the archived
  `openspec/changes/archive/2026-12-17-encoding-round-4-engine-gaps/design.md`,
  decisions D1 and D6).
- The committed test
  `set_two_behavior::prince_john_greediest_of_all_draws_one_card_per_discarded_card`
  pins exactly the behavior the official example forbids: accepting one of
  the two draws draws exactly one card.

The corrected tally is therefore **39 CONFORMS / 5 NEEDS-TEST / 2
DIVERGES / 15 N/A / 1 UNVERIFIED**. The totals are right for effect
discards; what diverges is the choice granularity (and cost-discards, which
record no `CardDiscarded` event and never trigger — also a documented D6
gap). A faithful fix needs a batch-counted "for each" primitive (an
event-card-count value or an explicit batch trigger); that is engine
semantics work outside this change's scope, and no pinning test was added
for it (a conforming test would fail the gate; a per-card test would ossify
the divergence as if it were conformance).

**Curation correction — Rapunzel – Ready for Adventure is not a committed
card.** The report's SN10 section calls it "a committed set 2 card
(`cards/`)"; no such definition exists in `cards/` (verified by grep). It
is a **Whispers in the Well (set 10)** card per the pinned snapshot
(`research/sets/set-10/cards.json`, "Rapunzel / Ready for Adventure",
released 2025-11-07). The SN10 duplicate-replacement scenario is therefore
not reachable on committed cards today; F1's reachability claim is corrected
accordingly (the divergence itself is unchanged and still tracked).

## CR 2.3.0 update summary — verdicts

| # | Rule(s) | Change (summary) | Verdict | Evidence |
| --- | --- | --- | --- | --- |
| 1 | 1.13–1.13.3.4 | Counters section: damage counters and ink drop counters; ink drops are a distinct payment resource | CONFORMS | `state/game/resources.rs`, `state/planner/commit.rs`, `state/payment.rs`; [`costs-and-payments.md`](costs-and-payments.md) quotes CR 1.13.1/1.13.1.2 |
| 2 | 4.3.2 | A card that changes zones during its own play process is played from the zone it changed to | CONFORMS (design + code seam; behavior test deferred — F3) | `turn/machine/actions.rs:358-371` (re-derivation, cites CR 4.3.2); [`engine-model.md`](engine-model.md); golden proof [`golden-expression-matrix.md`](golden-expression-matrix.md) case 8 |
| 3 | 4.3.3 | Paid card enters play; enters-effects apply first | CONFORMS | `turn/machine/actions.rs:373`; `set_two_behavior` Mother Gothel regression (the CR 6.7.9 example card) |
| 4 | 4.7.1 | Move choices are inherent to the move, turn actions and effects alike | CONFORMS | [`rules-map.md`](rules-map.md), [`engine-model.md`](engine-model.md), [`expression-semantics.md`](expression-semantics.md) |
| 5 | 4.7.2 | Same-location move doesn't happen (failed move, not prohibition) | CONFORMS | `turn/machine/actions.rs:716,749`; committed no-cost/no-event tests |
| 6 | 6.1.4.2 | Each "may" instance is its own choice; only the following part is affected | CONFORMS (design; no committed two-"may" pin — F7) | [`expression-semantics.md`](expression-semantics.md) optional-outcome codes; Minnie – Urban Visionary golden case |
| 7 | 6.7.6.1 | Multi-player multi-part effects resolve part-by-part in turn order | NEEDS-TEST (set 14 cards; named tasks S14-A/S14-B below — F7) | [`expression-semantics.md`](expression-semantics.md) per-player iteration; golden matrix case 7 |
| 8 | 6.7.7 | Last-known-detail reference for cards that left play; explicit characteristic list | CONFORMS | `state/planner/plan.rs` (`last_known_characteristics`), `state/eval/query.rs`; committed last-known-Strength test |
| 9 | 6.7.9 | Enters-effects moved from replacements to statics; card's own effects apply first | CONFORMS | [`engine-model.md`](engine-model.md) enter-play pipeline; `semantic.rs` validation; Mother Gothel pin |
| 10 | 8.1.2 | Non-stacking keyword: longer duration applies, the other ceases | CONFORMS (the engine implements the new rule) | `state/keyword.rs`, `state/game/effects.rs`; committed duplicate-grant test |
| 11 | 8.16 | Adventurous keyword (set 14) | NOT-APPLICABLE (queued) | [`set-expansion-plan.md`](set-expansion-plan.md); Reckless mirror machinery exists |

QoL updates (all wording-level): 4.3.2.1 reveal-from-current-zone
CONFORMS; 4.3.2.4/4.4.3.4/4.7.3.4 ink-drop payment language CONFORMS
(mixed ink-card + ink-drop payment is the planner's model); 5.1.1.5
cross-reference fix N/A; 6.1.14.3 revealed-cards restriction CONFORMS
(`RemainderOf("looked_at")`); 6.4.2.1/6.4.2.3 statics affecting game rules,
ending with the source CONFORMS. Glossary updates conform or are N/A; the
removed "turn action" entry has no engine dependency.

## Parent-list items verified as not 2.3.0 changes

- **Shift-stack cards mixing into the deck (CR 7.2.3/7.2.3.1)** is not a
  2.3.0 item: it was added by the Whispers-in-the-Well CR (2025-10-31, as
  8.2.4.–8.2.4.1) and renumbered by the 2.0.0 restructure. The engine moves
  stacks atomically (`state/game/zones.rs` `move_object`), satisfying CR
  5.1.1.7/8.10.7; the deck-destination ordering/mixing behavior is now
  pinned by `state/game/tests.rs`
  `stack_to_deck_mixing_moves_atomically_with_faceup_order_known` (this
  change). *Under the Sea* itself is still unencoded (set 4, queued).
- **"Enters" effects (6.7.9)** and **keyword stacking (8.1.2)** are genuine
  2.3.0 changes — CONFORMS (items 9 and 10).
- **Last-known characteristics** is CR 6.7.7 (section 6), not a section-7
  change; 7.1.6 was reworded and 7.1.6.1 removed (redundant with 6.7.8.1),
  with no engine dependency on the removed rule.
- **Forced quest with 0 lore earns no points** rests on CR 1.11.2 (pre-2.3.0):
  CONFORMS — the quest completes (exert + triggers) with zero lore gained
  (`turn/machine/actions.rs:642-647`).
- **A card played "for free" cannot Shift** (since CR 2.0.0): CONFORMS —
  free play is a distinct option from Shift (`state/planner/play.rs`), per
  CR 1.5.5.3/6.1.7. SN9's Mickey Mouse – Trumpeter ruling is superseded;
  the repo docs already account for this.

## Set-note rulings (SN9–SN14) touching implemented mechanics

Full item-by-item verdicts are in `report.md` §3. Highlights:

- **SN10 / CR 6.5.3 + 6.5.8 — replacement choice among applicants:
  DIVERGES (partial, tracked).** The general resolution seam offers the
  affected player a choice (`ChoiceRequest::Replacement`,
  `resolution/machine/mod.rs`; committed test
  `the_affected_player_chooses_among_applicable_replacements`), but the
  **challenge-damage checkpoint applies the first applicable replacement in
  a fixed order** instead of asking (`turn/machine/actions.rs`
  `first_applicable_challenge_replacement`; tracked at
  [`engine-model.md`](engine-model.md)). Duplicate-instance ceasing is
  designed but unimplemented. Owned by the
  `add-replacement-choice-ordering` change (F1). Note the reachability
  correction above: the SN10 Rapunzel card is set 10, not committed.
- **SN11 — Belle – Strange but Special wording errata (the only committed
  set 1–4 erratum found).** Behavior already conforms
  (`AdditionalInk(player: You, amount: 1)`); the committed `text` field
  carried the pre-errata wording. Refreshed by this change (F6): the ability
  now reads "During your turn, you may ink an additional card."
- **SN14 — five Adventurous errata cards + the Jukebox erratum** target
  sets 10–14 only; no committed-card drift. The pinned snapshots carry
  pre-errata text (verified for Ariel – Curious Traveler, set 12), so
  snapshots must be refreshed or errata-overridden before those sets encode
  (F5, recorded in [`set-import-findings.md`](set-import-findings.md)).
- **SN9 — Moana – Of Motunui all-or-nothing ready selection:** now pinned by
  `set_one_behavior::moana_of_motunui_ready_selection_is_all_or_nothing_across_a_mixed_board`
  (this change), covering the committed First Chapter wording's group
  semantics per golden matrix case 12.
- Everything else in SN9–SN14 that touches implemented mechanics conforms
  (per-player optionals, simultaneous-damage triggers, bag ordering,
  challenge-declaration timing, damage codification, enter-play states,
  payment-provenance distinctions, receipt checks at resolution, and the
  rest — each cited in `report.md` §3).

## High-risk semantics re-check

Every high-risk area of [`rules-map.md`](rules-map.md) was re-checked
against 2.3.0 (report §4): game-state checks (1.8.1/1.8.5), bag ordering
(7.7), trigger timing (6.2), effects and nested play (6.7), zones and
stacks (5.1/7), inkwell knowledge tiers (4.2/7.5), challenges (4.6),
locations and movement (4.7), zone-change identity (7.1.6), and durations
(6.1.13/3.4). **No 2.3.0 rewording contradicts a design-doc assumption.**
The only rewordings with behavioral teeth are 4.7.1/4.7.2 and 8.1.2, both
already conforming. One caution recorded: the "DR 1" annotation on
duels.ink's 7.5 page is that site's house rule, not official text.

## Ranked follow-ups (with statuses after this change)

1. **F1 — Replacement-effect choice among applicants (CR 6.5.3, 6.5.7.2–3,
   6.5.8).** *Status: owned by `add-replacement-choice-ordering` (change
   exists; tasks pending); untouched by this change.* Remaining work:
   affected-player choice at the challenge-damage checkpoint, duplicate
   instances ceasing, and loud failures for unscripted choices. Carry the
   SN10 Rapunzel ruling — with the set-10 correction above — into its
   regression test when that card encodes.
2. **F2 — Stack-to-deck mixing (CR 7.2.3/7.2.3.1).** *Status: the
   state-level pinning test landed with this change*
   (`stack_to_deck_mixing_moves_atomically_with_faceup_order_known`). The
   *Under the Sea* encoding test (set 4, `encode-set4-15`) remains on that
   batch: a shift stack leaving play to a deck moves as one batch, with its
   cards individually orderable for "in any order" placements.
3. **F3 — Mid-play zone change behavior test (CR 4.3.2).** *Status: still
   open; not implementable today.* The seam exists and is code-cited
   (`turn/machine/actions.rs:358-371`), but the official golden-proof shape
   (Black Cauldron + Belle) needs a play-from-under-an-item permission that
   the vocabulary does not have yet (`PlayOption` has no permission field;
   free play ignores declared costs; the declaration gate requires the
   announced card in hand), and the set 10/14 cards are not committed. The
   only reachable driver shapes today (e.g., a discard cost selecting the
   announced card itself) have no citable legality basis. The behavior test
   belongs to the set-10 encoding, exactly as the report's F3 anticipated.
4. **F4 — Expiry-caused triggers (CR 3.4 step 3, 3.4.1.2).** *Status:
   open; no event/trigger variant exists for "triggers caused by
   expiration", making that step of the end-of-turn order vacuous.* Needed
   before queued sets whose cards trigger off expiring effects.
5. **F5 — Snapshot refresh for SN14 errata before sets 10–13 encode.**
   *Status: recorded with this change* as a dated section in
   [`set-import-findings.md`](set-import-findings.md); the refresh (or
   errata override via the Befuddle/LorcanaJSON errata mechanism) still has
   to happen on the import path before those sets encode.
6. **F6 — Belle – Strange but Special text refresh (SN11).** *Status:
   **done by this change**, with one correction to the expected outcome.*
   The committed `text` now reads "During your turn, you may ink an
   additional card." The task expected a reminder-text warning to clear,
   but the baseline crosscheck had **no** Belle warning to clear: the
   pinned set-1 snapshot carries the pre-errata wording and the committed
   text matched it. `crosscheck` compares generated text against the
   *snapshot* text, so refreshing to the official errata turns the finding
   into a snapshot-staleness warning instead (verified empirically:
   baseline = 1 reminder-text finding, befuddle only; post-refresh = 3,
   befuddle + belle×2, all warning-level). This is the same situation as
   Befuddle — committed errata text against a stale snapshot — and per
   AGENTS.md such findings are recorded, not silenced. Behavior is
   unchanged: `text` is display-only, the `AdditionalInk(player: You,
   amount: 1)` encoding is untouched, and the full `lorcana-cards`
   behavior suite is green. Clearing the warning needs a set-1 snapshot
   refresh on the import path, outside this change's scope.
7. **F7 — Small pin tests for 2.3.0/2.2.0 QoL rules with design-only
   evidence.** *Status: partially done by this change.* Moana all-or-nothing
   ready: pinned. Prince John all-or-nothing draws (CR 6.1.8): reclassified
   as a divergence (see the correction above) — the pin belongs to the
   future batch-count "for each" work, not to this record. The
   multiple-independent "may" pin (CR 6.1.4.2, SN14 Minnie ruling) remains
   open for a future test pass.

   **Named tasks for the set-14 batch** (not implementable today: Thomas
   O'Malley – Savvy Vagabond is a Hyperia City / set-14 card and the
   `encode-set14-*` batch does not exist yet; carry both into the batch
   notes when the set-14 campaign is created):

   - **S14-A — multi-part per-player interleaving (CR 6.7.6.1).** Pin that
     a multi-part effect with multiple acting players resolves part-by-part
     in turn order — every player completes part 1 in turn order, then all
     players complete part 2, and so on — never part-by-player. Golden
     proof: [`golden-expression-matrix.md`](golden-expression-matrix.md)
     case 7 (assert the event order reveal(P1), reveal(P2), move(P1),
     move(P2) for a 6/5 pair; the interleaving assertion is the
     load-bearing part — a per-player-complete implementation fails it).
     Design basis: per-player iteration and per-player binding groups in
     [`expression-semantics.md`](expression-semantics.md).
   - **S14-B — Thomas O'Malley reveal tie (CR 6.7.6.1 + Hyperia City
     Q&A).** Pin that the highest-cost comparison spans all revealed cards
     and that on a tie every tied card goes to its player's hand (5/5 →
     both to hand) while the rest go to the bottom of their players' decks
     in turn order (golden case 7, trace steps 3–4).

## UNVERIFIED open item

**SN12 (Wilds Unknown) card-specific notes were not fetched** — the page
URL is not listed in [`rules-map.md`](rules-map.md)'s sources — so any
rulings on that page are UNVERIFIED by this audit. Everything else was
verified against quoted sources. The CR 2.1.0 changes that ship with SN12
were fully accounted for and conform (report §3, SN12).

## Re-run procedure

Use the `check-rules-currency` skill (`.opencode/skills/check-rules-currency/`):
it re-establishes the current official CR version, diffs the engine against
it, and writes the next per-version record (this file's pattern). Run it on
every new set import, every set closure, and at least once per released
set.