# Design

## D1 — measure reachability before touching the grid

Changing the bands moves every archive key, so it must be justified by data. A `reachability` probe (a test-gated example or a `lorcana-decksearch` subcommand) samples N legal decks, using seeded random construction plus short mutation walks from the anchor decks, and prints per-descriptor min / p5 / p50 / p95 / max and the number of distinct occupied cells under the current bands. It is deterministic per seed.

Decision rule: a band is *unreachable* if no sampled deck lands in it. If fewer than 75% of cells are reachable, calibrate (D2). Otherwise the cause is budget, and this change stops at reporting (D3) and the re-run (task 4).

Outcome (2026-12-21): 11/64 cells reachable, four bands unreachable → calibrated. After calibration every band is reachable but only 29/64 cells are, because the descriptors correlate; the requirement is therefore per band, and D3 reports occupied against the reachable count rather than 64.

## D2 — calibrated ranges are named constants, not a learned grid

If calibration is needed, each descriptor gets a `[lo, hi]` range constant taken from the measured p2–p98 span (rounded), and `band` maps `(value - lo) / (hi - lo)` clamped into `[0, bands)`. Constants rather than per-run quantiles because archives must stay comparable across runs and chunked searches (warm-start depends on a stable key meaning). Values outside the range clamp into the end bands, as today.

The archive `schema` field is bumped. `load_warm_start` already fails loudly on a wrong schema, which is the desired behavior for old-grid archives.

## D3 — report against reachable cells

`spread` gains `reachable_cells`, computed from the measured reachability set shipped as a constant table (or recomputed by the probe and checked by a test against the constant). `occupied_cells / reachable_cells` is the headline figure; `total_cells` stays for context.

## D4 — alternatives considered

- **More generations only**: cheap to try, but if bands are unreachable no budget fixes it. The re-run in task 4 covers it either way.
- **Finer grids (5×5×5)**: raises the cell count without addressing reachability; deferred until the reachable fraction is known.
- **New mutation operators**: only worth it if reachable cells stay unfilled after calibration and a longer run.

## D5 — open questions

- Whether pace saturates at 1.0 (`PACE_LORE_PER_COST_NORM` caps efficiency); the probe answers it.
- Whether a fourth descriptor (ink-pair diversity) is wanted later; the metadata already records ink pair.
