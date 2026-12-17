# Design

Rationale lives here while the testable contracts live in the spec deltas; the
long-form architecture record this change creates is `docs/ai-arena.md`.

## D1 — `FormatRules` lives in `lorcana-cards/src/legality.rs`

Deck legality reads `CardDefinition`s and printings, which the registry owns;
`lorcana-arena` and `lorcana-wasm` consume it through the registry. This follows
`future-compatibility.md`:28–36 ("Deck construction should be a separate policy,
not scattered checks") and keeps `lorcana-core` untouched. (The planned
`format.rs` name was taken by the canonical-RON formatter, hence `legality.rs`.)

## D2 — Default legality parameters, verified against CR 1.10.1.1

Verification placed deck construction in **CR 1.10.1.1** (not 2.1): "at least
60 cards, can't contain more than two ink types, can't contain more than 4
cards with the same full name, and can't contain any banned cards" — no
maximum deck size. `FormatRules::standard()` encodes exactly that
(`minimum_deck_size: 60`, `max_copies_per_full_name: Some(4)`,
`max_distinct_inks: Some(2)`, no maximum), with the rule anchor cited in code
and in `docs/ai-arena.md`.

## D3 — Snapshots derive from the already-pinned Lorcast data

The raw Set-1 Lorcast snapshot already exists at
`research/sets/set-1/cards.json` (hash-pinned via `SOURCE.ron`), so no
duplicate `fixtures/lorcast/` blob is committed; the generator
(`scripts/gen-format-snapshots.py`) joins it with
`cards/sets/set-1-printings.ron` on zero-stripped collector numbers and
writes the normalized, hashed `fixtures/formats/{core,infinity}.ron`. SHA-256
is the hand-rolled FIPS 180-4 implementation **moved from `lorcana-cli` to
`lorcana_core::sha256`** (pure std, no new dependencies) so the CLI, the
legality loader, and the wasm client share one pinned implementation.

## D4 — Modifier data enters through `FormatRules::card_modifications`

```rust
enum DeckModification {
    CopyLimitOverride { limit: Option<u32> },   // the adjusting card's own full name
    InkExemption { classification: String },    // filter-matching cards ignore the ink check
}
```

- Scope in this change is `DeckConstruction` only, applied by `FormatRules`.
  The in-play scope (Donald Duck – Flustered Sorcerer's lore-threshold
  modifier, riding `add_rule_modifier` per `engine-model.md`:174) is
  documented in `future-compatibility.md` and implemented when its sets
  encode — not here.
- Data enters via a `BTreeMap<CardDefinitionId, Vec<DeckModification>>` on
  `FormatRules` rather than a new `CardDefinition` field: no official
  modifier card exists in Set 1/Set 2, and adding the schema field would
  touch every definition constructor for zero real users. When the first
  real card encodes, the field lands additively and `FormatRules` collects
  from definitions — the map is the internal representation either way.
- The CR 1.10.1.3 seed rule is verified against both official examples: an
  adjustment applies only while its card is in the deck and passes every
  check its own adjustments do not relax — a self copy-limit override
  relaxes the copy-count seed (Microbots), while the ink seed always applies
  (CR's Christopher Robin example). Application is a bounded fixed-point
  reporting `rule-modifier-cycle` on non-convergence.
- Errata siblings sharing one full name group correctly (limits key on
  `full_name()`), but revision-suffixed definition IDs are not yet
  expressible through registry validation; noted in
  `future-compatibility.md`, no legality-side change needed when they land.
- No card-ID branching: modifiers are typed data matched by definition.

## D5 — The agent boundary is enforced by types

```rust
pub trait Agent {
    fn decide(&mut self, view: &GameView, own_deck: &DeckList,
              legal: &[LegalAction]) -> usize; // index into `legal`
}
```

Agents receive the redacted `GameView` (opponent hand and deck are already
hidden by the engine's view types), their own decklist, and the enumeration.
They never receive `GameState`. The arena rejects an out-of-range index
loudly. This makes "the model cannot cheat" a compile-time property, not a
convention.

## D6 — One enumeration API spans every decision point

`Arena::enumerate(&mut machine) -> Vec<LegalAction>` where `LegalAction` is
`Command(TurnCommand)` (play/quest/challenge/ink/end turn), `Choice { answer }`
(resolution choices and optional answers via the existing `PendingChoice`
machinery), or `Mulligan { keep }`. The existing planner work
(`state/planner/play.rs`, `shift.rs`, `sing.rs`) supplies play-option detail.
Exhaustiveness is property-tested: random games driven solely by enumerated
actions must complete; any engine-accepted action that was absent from the
enumeration fails the test.

## D7 — Telemetry schema is the training repo's data contract

One zstd-compressed bincode shard holds N complete games. Per game:

- Header: schema version, engine version, format name + legality-snapshot
  hash, game seed, both decklists, agent identifiers (weights hash field
  present, placeholder until models exist).
- Records: one per decision point — turn, player, redacted `GameView`,
  mask (indices into the enumeration for that point), chosen action, agent id.
- Footer: final event log and `GameResult`.

Features are derived at training time from the recorded raw views, so the
schema can evolve without re-recording corpora. Version gate: a reader
refusing any shard whose schema version it does not understand, naming the
version, is required behavior (spec), not a nice-to-have.

## D8 — Benchmark methodology

Fixed seed corpus, fixed game counts per agent pair; the harness emits
`benchmark-report.json` (games/sec, enumerations/sec, per-decision p50/p99
latency, host profile). Numbers are recorded in `docs/ai-arena.md` per host
(MacBook; Windows + RX 6800 XT) and become the acceptance input for the
Phase-1 device-split decision (worker inference CPU vs GPU). The report is a
test artifact with a stable schema, not a performance gate.

## D9 — wasm scope is engine + legality only

`lorcana-wasm` compiles `lorcana-core` + `lorcana-cards` (both serde-only,
verified clean of `Instant`/threads/fs/rand) behind a minimal session facade
and runs a node parity smoke test on a fixed transcript. The feature-encoding
crate (`lorcana-encoding`) and model runtime (burn) are later changes; the
discipline this change enforces is that everything destined for the browser
stays wasm-clean from its first commit.

## D10 — Open questions carried into tasks

- Exact CR 2.1 deck-construction wording (T1.1).
- Lorcast's actual dual-ink payload field (the `ink` string is `null` for
  dual-ink cards; T2.2 confirms the real field before the comparison lands).
- Lorcast snapshot refresh policy (manual per encoding round; automated
  refresh is out of scope).
- Heuristic agent's exact priority order and the random-vs-heuristic win-rate
  threshold (T5.1; the spec pins determinism and the threshold mechanism, the
  design tunes the number).
