# Tasks

## 1. Vocabulary and loader

- [x] 1.1 Add the named-selector enum and load-time expansion, and verify equality with explicit queries plus rejection of unknown selectors.
- [x] 1.2 Allow inline selections as single-target effect targets with implicit single-use bindings, and verify behavior equals the bound form and reuse without `bind` fails validation.
- [x] 1.3 Add `condition` plus `ConditionTiming`, and verify trigger-time, resolution and intervening scenarios against the golden matrix cases.
- [x] 1.3a Add `triggers: Vec<TriggerExpr>` with one trigger opportunity per occurrence, and verify Jasmine, John Silver and Tamatoa behave as before once merged.
- [x] 1.3b Derive the Sing play option from song kind and reject explicit Sing options, and verify all 12 songs remain singable.
- [x] 1.3c Replace structural `is_support_trigger` detection with an explicit keyword-origin marker, and verify each quest still queues exactly one Support trigger.
- [x] 1.4 Require ability names (including replacement abilities), derive `id` from `name` unless explicit, and verify existing grant references still resolve.
- [ ] 1.4a Add `AbilityExpr::Unencoded` and `EffectExpr::Unencoded` with the `unencoded-ability` diagnostic, and verify validation reports each placeholder by card and ability name.
- [ ] 1.4b Add `lorcana-cli validate [--strict]`, and verify strict mode exits non-zero on a fixture with a placeholder while non-strict loading succeeds and lists it.
- [ ] 1.4c Reject game setup for decks containing placeholders with a typed error, and verify no game state is created.
- [ ] 1.5 Add per-ability `text` and generated keyword reminder text, and verify display output for each Set 1 keyword.

## 2. Migration

- [ ] 2.1 Bump the schema to version 2 and add `lorcana-cli migrate` with a loaded-semantics equality gate, and verify a failing migration reports the card.
- [ ] 2.2 Produce the per-card report of cards whose guard and resolution conditions differ, review each against official text, and resolve every entry.
- [ ] 2.3 Migrate all card files, drafts output and `scripts/set_one_templates.py`, and verify the full Set 1 behavior suite is unchanged.

## 3. Documentation and gate

- [ ] 3.1 Update `docs/card-schema.md`, `docs/expression-semantics.md` and the golden matrix examples to the new vocabulary.
- [ ] 3.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
