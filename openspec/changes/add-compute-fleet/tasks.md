# Tasks

## 1. Fleet setup

- [ ] 1.1 Install a self-hosted runner on the Windows desktop (label `desktop`), document the setup in `docs/ai-arena.md` (service vs manual start per D6).
- [ ] 1.2 Install a Docker-based self-hosted runner on the NAS (label `nas`, CPU-capped container), documented likewise.
- [ ] 1.3 Verify both runners pick up a trivial dispatch job and that a run on each produces byte-identical gate outputs for the same seed (cross-machine determinism sanity).

## 2. Experiments workflow

- [ ] 2.1 Implement `.github/workflows/experiments.yml`: `workflow_dispatch` with inputs (job type, runner label, seed, budget, generations/population, agent specs); routes to labeled runners; uploads results as artifacts; commits result JSONs to the results branch.
- [ ] 2.2 Implement the job types: `anchor-eval` (best checkpoint vs the anchor corpus — checkpoint passed via workflow artifact per D6), `sprt-compare` (two agent specs, SPRT bounds as inputs), `decksearch` (chunked: warm-start artifact in, archive out), `mcts-rows` (budget list).
- [ ] 2.3 Tests: workflow syntax (actionlint), a dry-dispatch of each job type on the self-hosted runners, artifact round-trip.

## 3. Decksearch warm-start

- [ ] 3.1 Implement `--init-archive <path>`: seed the population from a previous archive's genomes (fitness re-evaluated at the current budget), generation counter offset persisted in the output; absent file = fresh init unchanged.
- [ ] 3.2 Tests: warm-start from a fixture archive continues the generation counter; a chunked search (two invocations) reaches the same archive as an unchunked equivalent within tolerance; absent-file default is byte-identical to today.

## 4. Vulkan spike + close-out

- [ ] 4.1 Benchmark burn wgpu (Vulkan) vs Flex CPU on the desktop: PPO update step (batch 256) + worker inference latency; record the decision in `docs/ai-arena.md` per D4.
- [ ] 4.2 Fleet table in `docs/ai-arena.md` (nodes, labels, roles, measured throughput); update the methodology run profile with the fleet routing.
- [ ] 4.3 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh` on the desktop node (proves the fleet builds the workspace on Windows); both must pass.
