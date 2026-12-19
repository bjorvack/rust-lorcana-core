# Proposal

## Why

The `lorcana-web` client (its `bootstrap-web-client` change) drives the engine
through the wasm facade and surfaced six facade gaps plus one rules question
while implementing its board, visibility, interaction, and autopilot
capabilities:

- **No event tail.** The client cannot read the events committed by one
  action; it diffs consecutive seat views instead, losing cause, affected
  cards, zones, and payment provenance that the event log already records.
- **No pending-decision or bag view.** The resolution strip (a public zone,
  CR 7.1.2.1) cannot render, and the client's choice panel cannot show what
  decision is being asked or by what source.
- **No per-seat agent stepping.** AI seats must decide inside the engine
  (autopilot-modes spec, design D8 of the client); the facade exposes no way
  to attach or step an agent, so AI-vs-AI and human-vs-AI are impossible in
  the browser.
- **Effective characteristics are redacted.** `ModifierView.amount` is `None`
  for continuous modifiers and the view carries no effective stats or keyword
  families, so the client renders printed values with a "printed values only"
  marker.
- **Inkwell faces are fully redacted.** The view hides every inkwell face —
  including hand-inked cards, which are public knowledge (CR 4.2.1.1) — so
  the knowledge tiers (CR 4.2.3.2 / 7.5.6) cannot render.
- **Inkwell readiness is not exposed.** `GameState.exerted_ink` tracks which
  ink cards are exerted, but `view_for` omits it; the meter's public
  ready/exerted split (CR 7.5.4) cannot render.
- **The view leaks the owner's deck faces.** Deck instances carry their
  definition for the owner (CR 7.2.2 makes the deck count-only for
  everyone); the client suppresses the leak, but the engine must not leak it.
- **Challenge targeting question.** The engine requires an exerted defender
  (waivable by `ChallengeReadyCharacters`); the client's rules reading and
  standard play treat ready defenders as challengeable (CR 4.6). This needs
  verification against the official rules before any change.

## What Changes

- Add `Session.events_since(cursor)` returning the events committed after a
  cursor, in order, with the provenance the event log records.
- Add `Session.pending_view()` returning the ordered public bag and, when one
  is pending, the decision context (kind, chooser, source).
- Add per-seat agent stepping: `Session.set_agent(player, agent)` and
  `Session.auto_step()`, driven by the arena's registered agents.
- Expose effective characteristics (strength/willpower/lore/cost) and active
  keyword families — printed and granted — in object views, with modifier
  amounts visible.
- Apply the inkwell knowledge tiers to `view_for` (public for turn-action
  inked, owner-known for effect-inked from hand, seen-in-source otherwise)
  and expose per-card exertion; free inspection of the inkwell stays
  prevented.
- Redact deck faces in every view unless a look effect grants the knowledge.
- Verify the challenge-defender rule against CR 4.6.4.2. **Verified: the
  official CR 2.3.0 wording requires an exerted defender** (“Second, the
  player chooses an exerted opposing character to be challenged”), so the
  current behavior stands, the basis is documented in `rules-map.md`, and no
  turn-actions delta is carried.

## Capabilities

### New Capabilities

### Modified Capabilities

- `engine-wasm`: event tail, pending view, agent stepping, effective
  characteristics.
- `runtime-state`: tiered inkwell knowledge in views, inkwell exertion
  exposure, deck-face redaction.

(The contingent `turn-actions` delta was dropped after the CR 4.6.4.2
verification confirmed the exerted-defender requirement.)

## Impact

- `crates/lorcana-wasm` (facade additions; the client flips its declared
  contract entries and bumps its pin).
- `crates/lorcana-core` (`view_for`, visibility tiers, redaction).
- `crates/lorcana-arena` (agent registration bridged into the facade).
- `docs/` (rules-map and engine-model updates where the view model changes).
- Consumers: `lorcana-web` groups 7.x (AI/autoplay) and its renderer upgrades
  unblock when the pin bumps.
