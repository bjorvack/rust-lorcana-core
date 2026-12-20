# Proposal

## Why

The program now has three compute nodes — the MacBook (interactive + evals), the UGREEN NAS (always-on, 4 weak cores, patient queue), and the Windows desktop (Ryzen 5 5600, 32 GB, RX 6800XT — the strongest sustained-throughput node and the only one with a training-step-capable GPU) — but no way to route work between them. Long jobs (production deck-search runs, training batches, MCTS budget rows) are launched by hand on whichever machine is free, competing with interactive work, and results stay local. The comparison tooling (SPRT) makes cross-machine promotion decisions sound; what's missing is the dispatch layer and the two features the fleet needs (decksearch warm-start, a verified GPU backend for the training step).

## What Changes

- **Self-hosted runner fleet**: GitHub Actions self-hosted runners on the Windows desktop (label `desktop`) and the NAS (label `nas`, Docker-based, CPU-capped) — zero Actions minutes (private repo, self-hosted is unmetered).
- **`experiments` workflow**: `workflow_dispatch`-parameterized job types — `anchor-eval`, `sprt-compare` (two agent specs + bounds), `decksearch` (generations/population/budget/seed), `mcts-rows` (budgets) — routed to runners by label; results (archive JSON, eval reports, gate states) uploaded as artifacts and committed back to a results branch by the workflow.
- **Decksearch warm-start**: `lorcana-decksearch` gains `--init-archive <path>` (seed the population from a previous archive's genomes, continue the generation counter) — the prerequisite for chunking long searches across runner invocations and for resuming an interrupted production run.
- **Vulkan spike (first task, decision-gating)**: benchmark burn's wgpu/Vulkan backend on the RX 6800XT for the PPO update step vs the Flex CPU baseline (the Metal-vs-CPU methodology, repeated on this hardware). Outcome recorded in `docs/ai-arena.md`; if Vulkan wins, the desktop's training-step device becomes wgpu.
- **Docs**: `docs/ai-arena.md` compute-fleet table (three nodes, roles, runner labels) and the runner-setup runbooks.

## Capabilities

### Added Capabilities

- `compute-fleet`: runner registration and labeling, the experiments workflow with parameterized job types and result sync, decksearch warm-start, and the GPU backend decision.

## Impact

- **Modified crates**: `crates/lorcana-decksearch` (warm-start init), `crates/lorcana-cli` (compare/eval flags if the workflow needs CLI-only entry points).
- **New infra files**: `.github/workflows/experiments.yml`, `.github/workflows` self-hosted runner setup docs, `docs/ai-arena.md` fleet section.
- **Untouched**: engine internals, training loop semantics, wasm client.
- **Hardware prerequisites (human)**: runner registration tokens for the desktop (Windows) and NAS (Docker); the desktop needs Rust (rustup) + a fresh clone.
