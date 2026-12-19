# Tasks

## 1. Event tail

- [x] 1.1 Add `Session::events_since(cursor)` (JS `eventsSince`) returning the events after a cursor in order with full provenance, failing loudly for an unusable cursor. Verify: parity-test asserts one submitted action yields exactly its events in sequence order and a bad cursor names the failure.
- [x] 1.2 Wire the tail into the node parity twin (`crates/lorcana-wasm/tests/wasm.rs`) with the same assertions through the JSON surface. Verify: `wasm-pack test --node` agrees with the native test.

## 2. Pending view

- [x] 2.1 Add `Session::pending_view()` (JS `pendingView`) returning the ordered bag with source references and the pending decision (kind, chooser, source) or null. Verify: a queued trigger lists both entries in order, identically for both viewers; a command wait reports a null decision.

## 3. Agent stepping

- [x] 3.1 Add `Session::set_agent(player, agent)` and `Session::auto_step()` bridging the arena's registered agents; unknown names and agent-less seats fail loudly. Verify: an agent seat steps one decision per call and a human seat rejects stepping.
- [x] 3.2 Add the facade-vs-arena parity test: the same seed and agents produce the same choices and result as the native runner. Verify: the test passes for both the random and the heuristic agent over the tiny catalog.

## 4. Effective characteristics

- [x] 4.1 Populate `ObjectView` with effective strength, willpower, lore, and cost, split printed/granted keyword families, and expose continuous modifier amounts for visible targets. Verify: view tests cover a buff, a debuff, a cost modifier, and a granted keyword against a fixture definition.

## 5. Inkwell tiers, exertion, and deck redaction

- [x] 5.1 Apply the inkwell knowledge tiers in `view_for` (public for turn-action inked, owner-known for effect-inked from hand, seen-in-source otherwise) and expose per-card exertion. Verify: view tests cover all three tiers for both viewers and the exerted split after a three-ink payment.
- [x] 5.2 Redact deck faces in every view unless a look effect grants the knowledge, keeping the grant window covered by the existing visibility states. Verify: a regression test asserts the owner's deck carries no definitions and a deck-top look grants and then withdraws them.
- [x] 5.3 Confirm no query path performs a free look at inkwell faces beyond the tiers. Verify: the existing prevention tests still pass and a new test asserts the viewer's inkwell view exposes nothing but tiered identities and exertion.

## 6. Challenge targeting verification

- [x] 6.1 Verify CR 4.6.4.2 against the official comprehensive rules (the exact wording for the challenged character's status). Verify: the finding is recorded in `docs/rules-map.md` with the citation.
- [x] 6.2 If ready defenders are legal: remove the exerted-defender limiter, keep the grant as a restatement, and add the ready-defender challenge tests; otherwise update `docs/rules-map.md` to document the exerted requirement's basis and drop this delta. Verify: the challenge enumeration includes the legal defender set under the verified rule.

## 7. Documentation and gates

- [x] 7.1 Update `docs/engine-model.md` (view model: event tail, pending view, effective characteristics) and `docs/rules-map.md` (inkwell knowledge tiers with CR citations; the challenge finding). Verify: the docs name the new view fields and their CR bases.
- [x] 7.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh` (plus `CHECK_WASM=1 ./scripts/check.sh` for the wasm job), and resolve all failures.
- [x] 7.3 Note the consumer steps in the change: `lorcana-web` flips its facade contract entries to available and bumps its pin once all tasks land.

  Consumer steps (recorded per task 7.3): once this change lands on the
  pinned revision, `lorcana-web` flips its facade contract entries for
  `eventsSince`, `pendingView`, `setAgent`, `autoStep`, effective
  characteristics, inkwell tiers/exertion, and deck redaction from
  `pending` to available, then bumps its engine pin once — not per task.
  The payloads are additive, so the client tolerates both shapes during the
  window; the "printed values only" marker and its inkwell-leak suppression
  come off with the flip.
