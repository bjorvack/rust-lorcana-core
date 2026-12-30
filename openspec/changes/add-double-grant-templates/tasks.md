# Tasks

## 1. Double-grant template

- [ ] 1.1 Exact-match template for double valued-keyword grants
  composing `Sequence[Select(bind), GrantKeyword, GrantKeyword]` per the
  committed charge encoding; both print orders; named refusals for
  mismatched/unvalued variants.
- [ ] 1.2 Oracle tests: charge re-derives byte-equal (two-way pin, named
  like the location precedents test); set-2 floor restored to 89+
  (`draft --set 2` measured).

## 2. Renderer arm

- [ ] 2.1 `grammar_render.rs`: `EventAtLocation` render arm for the
  while-here family (quests / banished / challenged-and-banished while
  here); round-trip test covering the location family's committed
  abilities.

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green.
