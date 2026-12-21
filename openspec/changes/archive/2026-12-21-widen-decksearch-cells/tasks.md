# Tasks

## 1. Measure reachability

- [x] 1.1 Add the deterministic reachability probe (D1): sample legal decks, print per-descriptor min/p5/p50/p95/max and the occupied-cell count under the current bands.
- [x] 1.2 Test: the probe is deterministic per seed, and its report is internally consistent (every sampled deck lands in one band per dimension, ordered percentiles). Sampled decks are legal by construction: both sources validate through `FormatRules` (biased random decks and mutations).
- [x] 1.3 Run it on the set-1 catalog, record the ranges and the reachable-cell count in `docs/ai-arena.md`, and apply D1's decision rule (calibrate or report-only).
      Result (docs/ai-arena.md, Descriptor reachability): 11/64 cells (17%) reachable, four bands unreachable, so the decision rule says calibrate — tasks 2.x proceed.

## 2. Calibrate the bands (only if 1.3 says so)

- [x] 2.1 Replace `CURVE_COST_MAX` and the unit-range pace/control banding with measured `[lo, hi]` range constants (D2); bump the archive `schema`.
      Ranges 0.15–0.65 / 0.05–0.40 / 2.0–5.5 (measured p5–p95, rounded); archive schema 2. Re-probe: every band reachable, 29/64 cells (was 11).
- [x] 2.2 Tests: each descriptor's end values land in the first and last band; out-of-range values clamp; old-schema archives are rejected by `--init-archive`.

## 3. Spread reporting

- [x] 3.1 Add `reachable_cells` to the archive `spread` export (D3) and print it in the CLI summary.
      Reachable = the probe sample united with the occupied cells (a lower-bound estimate); the probe runs when `reachability_decks` > 0 (the CLI uses 200) and the field is omitted otherwise.
- [x] 3.2 Test: the export round-trips with the new field and `occupied_cells <= reachable_cells`.

## 4. Re-run and close out

- [x] 4.1 Repeat the production-size search (8 generations, population 16, budget 8, seed 2026) and a longer one; record occupied vs reachable cells in `docs/ai-arena.md`.
      8 generations: 15/64 cells (15/27 reachable), all bands; 24 generations: 19/64 (19/27). Old grid: 9/64. Recorded in docs/ai-arena.md.
- [x] 4.2 Update `docs/ai-arena.md` and the deck methodology descriptor section for the new bands.
- [x] 4.3 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh`; both must pass.
      Ran the check.sh gates with Windows cargo (no Rust in WSL): openspec validate, fmt, clippy -D warnings, workspace tests, rustdoc -D warnings all pass; the script itself was not run.
