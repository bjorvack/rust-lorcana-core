# Proposal

## Why

The first production-size deck search (8 generations, population 16, budget 8, seed 2026) filled only 9 of the 64 archive cells: 3 pace bands, 3 control bands and 2 curve bands. Quality-diversity search exists to return a *portfolio*, so low spread defeats the point.

Two causes are plausible, and they need different fixes:

1. **Structural**: the bands may span ranges real decks never reach. `curve_band` normalizes mean cost over `[0, 8]`, so a legal 60-card deck with a mean cost of roughly 2.5–4.5 can only land in bands 1 and 2; bands 0 and 3 may be unreachable. Control density (disruptive-op share) is likely similarly compressed into the low bands.
2. **Budget**: 143 evaluations cannot cover 64 cells whatever the bands are.

Nothing in the repo separates the two. This change measures first, then fixes what the measurement shows.

## What Changes

- **Reachability measurement (first task, decision-gating)**: sample the descriptor values (pace, control density, mean cost) of many legal decks from the set-1 catalog (random legal decks plus mutation walks) and record the observed ranges and quantiles in `docs/ai-arena.md`. The outcome decides whether the bands change.
- **Calibrated bands**: if the measurement shows unreachable bands, replace the fixed normalization (`CURVE_COST_MAX`, the linear `[0, 1]` pace/control bands) with named range constants derived from the measurement, so every band is reachable. The archive `schema` version is bumped and old archives are rejected loudly by `--init-archive`, since their keys would mean something else.
- **Spread reporting**: the archive export gains a `reachable_cells` figure next to `occupied_cells`, so spread is reported against what is attainable rather than against 64.
- **Re-run**: repeat the production-size search on the calibrated grid and record the spread in `docs/ai-arena.md`.

Out of scope unless the measurement says otherwise: new mutation operators, a different fitness function, GPU work.

## Capabilities

### Modified Capabilities

- `deck-map-elites`: the descriptor bands SHALL cover the range legal decks can reach, and the archive export SHALL report spread against reachable cells.

## Impact

- **Modified crates**: `lorcana-decksearch` (`descriptors.rs`, `export.rs`, tests), possibly `lorcana-encoding` (measure range constants).
- **Docs**: `docs/ai-arena.md` (measured ranges, new spread); the descriptor section of the deck methodology doc.
- **Compatibility**: archives written by the old grid are not loadable by `--init-archive` after the schema bump. The only existing production archive (`runs/decksearch-prod-1`, gitignored) is regenerated, not migrated.
- **Untouched**: engine, training loop, wasm, the fleet change.
