# Tasks

## 1. Importer

- [x] 1.1 `map_abilities` prefers the full printed line minus its name (collapsed, braced) over the bare `effect` field.

## 2. Repair

- [x] 2.1 `repair-costs`: 49 pending texts recovered byte-exact across Sets 3/4; 1 research-kind mislabel rekindled to Static (pongo-determined-father); `--check` is idempotent after the run.
- [x] 2.2 The draft suggestion path strips the printed cost prefix before clause matching; the Set 2 coverage floor holds.

## 3. Gate

- [x] 3.1 Triage after repair: interpretation needs 44 → 0; template hits 1 → 6.
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green except the pre-existing stale trained artifact.
  - Superseded 2026-12-29: the retuned-policy promotion (trained.json bound to vocab sha 136653df) turned the artifact tests green — the full gate now passes with no exceptions (GATE_EXIT=0, openspec 86/86).
