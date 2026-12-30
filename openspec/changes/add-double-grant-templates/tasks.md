# Tasks

## 1. Double-grant template

- [x] 1.1 Exact-match template for double valued-keyword grants
  composing `Sequence[Select(bind), GrantKeyword, GrantKeyword]` per the
  committed charge encoding; both print orders; named refusals for
  mismatched/unvalued variants.
- [x] 1.2 Oracle tests: charge re-derives byte-equal (two-way pin, named
  like the location precedents test); set-2 floor restored to 89+
  (`draft --set 2` measured).
  Landed 2026-12-30 (0c69548): floor ratcheted 88→89/156 via the
  snapshot test — `draft --set 2` is a no-op on a fully-Verified set
  (0 placeholders), so the snapshot test is the measurement; charge
  pinned two-way. draft.rs joined the scope by necessity (the floor and
  propose tiers route through its clause grammar); the optional-"you
  may" banisher arm repaired four committed shapes surfacing in the
  round-trip harness.

## 2. Renderer arm

- [x] 2.1 `grammar_render.rs`: `EventAtLocation` render arm for the
  while-here family (quests / banished / challenged-and-banished while
  here); round-trip test covering the location family's committed
  abilities.

## 3. Gate

- [x] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green.

## Outcome notes (2026-12-30)

- Landed (0c69548): floor ratcheted 88→89/156 with the snapshot test as
  the measurement (`draft --set 2` is a no-op on a fully-Verified set);
  charge pinned two-way; the EventAtLocation arm lifted round-trip
  coverage 135→144 (three while-here abilities plus banisher-retarget
  and inkwell-move repairs). draft.rs joined the scope by necessity —
  the floor and propose tiers route through its clause grammar.
- Recorded follow-up: the renderer cannot yet render double-grant
  sequences (two grants consuming one pending selection), so charge
  stays outside round-trip coverage (skipped, not failed).
