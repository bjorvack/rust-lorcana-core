# Design

## Context

The wasm facade today exposes `new_game`, `awaiting`, `view_for`, `enumerate`,
`submit`, `result`, `validate_deck`, `knowledge`, `definitions`, `decks`, and
`turn_state`, all JSON-in/JSON-out with native/wasm parity gated in CI. The
event log already records full provenance (runtime-state, "Event provenance"),
the arena already defines the agent interface with registered reference
agents, and `GameState.exerted_ink` already tracks ink exertion. The gaps are
exposure and redaction, not new machinery.

## Decisions

### D1 — Event tail as a cursor read over the existing event log

`Session::events_since(cursor: u64) -> Result<String>` (JS `eventsSince`)
returns `{ "cursor": u64, "events": [...] }` — every event after `cursor` in
commit order, carrying the fields the event log already stores (kind, cause,
affected cards/players, origin/destination, payment provenance, sequence).
The returned cursor is the last delivered sequence; an unknown or rolled-back
cursor fails loudly instead of replaying or guessing.

- *Why a cursor, not a channel*: polling fits the client's loop (design D2 of
  the client) and keeps the facade stateless between calls.

### D2 — One pending view for the bag and the decision

`Session::pending_view() -> Result<String>` (JS `pendingView`) returns
`{ "bag": [...], "decision": {...} | null }`. The bag lists the pending
triggered effects in resolution order with their source references (public,
CR 7.1.2.1); `decision` describes the current pending choice — kind, chooser,
and source context — or is null when the machine awaits a command, not an
answer. The client's choice panel uses `decision` for titles and context;
its candidates still come from the enumeration alone.

### D3 — Agent stepping bridges the arena's registered agents

`Session::set_agent(player: u64, agent: &str)` attaches a registered arena
agent (heuristic, random) to a seat; `Session::auto_step() -> Result<u64>`
applies exactly one decision for the awaiting agent-controlled seat and
returns it, or fails when the awaiting seat has no agent. Decisions stay
inside the engine (client design D8): the same seed and agents must produce
the same choices and result as the native arena runner — asserted by a
facade-vs-arena parity test that already has the pattern in
`crates/lorcana-wasm/tests/parity.rs`.

### D4 — Effective characteristics and keyword families in object views

`ObjectView` gains effective strength, willpower, lore, and cost plus the
active keyword families split into printed and granted; `ModifierView.amount`
is populated for continuous modifiers too (the redaction existed to avoid
exposing hidden sources, not hidden amounts — the target's visibility already
gates the whole entry). The client drops its "printed values only" marker and
renders signed chips from these fields.

### D5 — Inkwell knowledge tiers with exertion, no free look

`view_for` models inkwell identities per the CR tiers: turn-action inked
cards are public (CR 4.2.1.1); effect-inked from the owner's hand are
owner-known (CR 4.2.3.2); effect-inked from other zones are known only to
viewers who saw the card in its source zone (CR 7.5.6). Inkwell card views
gain `exerted` from `exerted_ink`. The existing prevention stands: no query
path performs a free look at inkwell faces (CR 7.5.4) — knowledge arrives
only through the tiers and look effects. This modifies the runtime-state
requirement that today hides inkwell faces from everyone including the owner.

### D6 — Deck faces redacted unless a look grants them

`view_for` sets `definition_id` to none for deck instances unless the
instance's visibility grants the viewer knowledge (the existing
`PrivatelyKnown`/`Revealed` states cover deck-top looks). This closes the
owner-deck leak (CR 7.2.2) the client currently suppresses; the client's
count-only rendering stays as defense in depth.

### D7 — Challenge targeting: verify, then align (contingent)

The engine rejects challenges against ready defenders, citing CR 4.6.4.2, and
models `ChallengeReadyCharacters` as a waiver grant. Standard play — and the
client's rules reading — treats ready defenders as challengeable. Task 6.1
verifies the official CR text first: if ready defenders are legal, the
limiter is removed (the grant becomes a harmless no-op, kept for card
wordings that restate the permission) and the turn-actions requirement is
updated; if the exerted requirement stands, the delta is dropped and the
exerted behavior documented in rules-map instead. No code changes before the
verification.

## Risks / Trade-offs

- [View shape changes break the client] → the client's facade contract
  declares each addition as `pending` today and flips them at its 7.1 pin
  bump; the changes are additive to existing payloads.
- [Ordering decisions enumerate every permutation] → bounded by the looked-at
  card count (client choice panels already render 24-candidate permutations);
  the pending view carries the same bound.
- [Agent parity drift] → the facade-vs-arena parity test is part of the wasm
  CI job added by the review of `add-web-client-data-surface`.

## Migration Plan

Additive facade methods first (no behavior change), then the view redaction
fixes (the client tolerates both shapes), then the contingent challenge fix.
The client bumps its pin once, after all three land.

## Open Questions

- The exact CR 4.6.4.2 wording for the challenge-defender rule (verification
  task 6.1; no web access was available when this change was written).
