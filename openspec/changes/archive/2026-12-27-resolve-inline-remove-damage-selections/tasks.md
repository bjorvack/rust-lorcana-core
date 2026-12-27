# Tasks

## 1. Resolution

- [x] 1.1 Add `SelectionAction::RemoveDamage`; route inline selections through the choice work via a shared `remove_damage_up_to` helper.

## 2. Regression

- [x] 2.1 Assert inline and bound RemoveDamage agree on choice, event, and state (core regression test).

## 3. Gate

- [x] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
