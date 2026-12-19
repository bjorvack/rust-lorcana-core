# Design

## D1 — one-way import, zero runtime dependency

The importer reads the sibling project's cache (`--cache-dir`, default
`../lorcana-deck-builder/.data-cache/inkdecks`) and writes **fully
converted, committed** anchors into this repo. The arena, trainer, and
wasm client never read the sibling path — a moved or reorganized cache
cannot break anything here; it only makes the *next* import see less.
Re-running the import as the sibling cache grows is the documented
refresh path.

## D2 — name matching is normalized full-name matching, with honest rejections

Inkdecks spells cards as full printed names (`"Duke of Weselton -
Opportunistic Official"`). The importer normalizes (lowercase, collapse
whitespace/apostrophe variants) and matches against the registry's
full names; the definition ID follows from the matched full name's
slug. A deck with any unmatched card is **rejected and recorded** in
the rejection log with the unmatched names — Set-1-era decks should
match nearly completely, and later-era cards (rotation-era sets 5+)
are the expected rejection class until those sets encode.

## D3 — legality is enforced by the existing policy, not re-implemented

Every candidate deck validates through `FormatRules::standard()` +
the committed infinity snapshot (exactly the deck-legality module's
job): 60+ cards, ≤4 per full name, ink set, no banned/rotated cards.
Legality failures are rejection-log entries like any other. The
importer adds no validation rules of its own.

## D4 — deduplication by content hash

Tournaments reuse decks. The anchor identity is the SHA-256 of the
sorted definition-ID/count list; identical decks across tournaments
collapse into one anchor whose metadata records every source
(tournament, date, player). The committed `anchors.json` index carries
the identity hash, per-anchor sources, and win-rate fields filled by
evaluations.

## D5 — the anchor is played by the heuristic; the policy keeps its deck

The eval question is "does our *policy* beat a *human deck*" — so the
anchor deck is piloted by the deterministic `HeuristicAgent` while the
policy plays its own deck in the mirrored seat. This reuses the
existing mirrored-seat machinery with one change: the eval harness
gains **per-seat deck support** (`TurnMachine::setup` already takes a
per-player deck map; the harness hard-coded a shared deck). Both
turn orders (policy first / anchor first) are played. Deck-to-pilot
assignment is fixed across orderings — only the turn order mirrors;
the deck-swapped variant (the policy piloting the anchor deck) is a
separate deck-quality measurement, deferred per D8.

v1 measurement note: the policy's deck in this change is its training
deck — AI-built decks arrive with the deck-search change. The
`vs_anchors` gate therefore measures the policy-vs-human-deck
matchup, not yet the full "AI-built decks" success bar.

## D6 — the gate is the standing success bar

`EvalReport` gains per-anchor win rates and a `vs_anchors` gate state
(≥ 55% across the anchor corpus, only computed when anchors are
present). G0/G1/G2 semantics are unchanged; the anchor gate is the
success bar's first live measurement, on a corpus that grows with the
sibling cache. With fewer than 3 anchors the gate reports but its
pass/fail is marked provisional (sample too small to trust).

## D7 — anchors never touch training

The anchor decks are excluded from the PPO buffer, the opponent
snapshot pool, and any rollout sampling — they exist only in the eval
harness. Training on the eval opponents would invalidate every gate.

## D8 — open questions carried into tasks

- The sibling cache currently holds 3 deck files; the tournaments and
  listing directories may embed more decklists — the importer scans
  every JSON in the cache tree that matches the deck shape (T2.1).
- Inkdecks naming variants (typographic apostrophes, "&" spellings)
  — the normalizer handles the known classes; unmatched decks are
  data, not bugs (D2).
- Whether anchor decks should also face the *heuristic playing the
  AI's deck* (the reverse question: does the AI deck hold up when
  both seats play equally well) — deferred; it belongs to the
  deck-quality question, not the policy-eval question.

## Deviations (dated, with rationale)

- **2026-12-19 — no wall-clock import date or win-rate fields in the
  committed index.** Task 1.3's "import date" and D4's "win-rate fields
  filled by evaluations" would both make re-imports non-byte-identical
  (a wall-clock date changes per day; filled win rates are overwritten
  by the next import). The spec's re-import idempotency scenario is
  normative and wins. The import date lives in `docs/ai-arena.md`'s
  provenance section; per-anchor win rates live in the evaluation
  reports (`eval-anchors.json`, eval-latest.json) and the gate record.
  The index instead carries the identity hash, sources, the legality
  snapshot identity, and corpus stats.
- **2026-12-19 — deck inks are derived, not declared.** The inkdecks
  cache records no ink selection, so the importer derives the deck's
  inks as the union of its cards' inks; `FormatRules`' distinct-ink
  check then rejects >2-ink decks exactly as a declared selection
  would. No validation rule is added beyond the existing policy (D3
  holds).
- **2026-12-19 — anchor game seeds occupy a third slot space.** The
  anchor corpus reuses `mix_corpus` with slots `2 + anchor_index`, after
  the random (0) and heuristic (1) reference slots, so anchor games
  neither collide with nor perturb the reference corpus's seeds.
  Existing reports are unchanged (empty anchors keep the historic
  corpus id byte-for-byte).
