# Tasks

## 1. Fleet setup

- [ ] 1.1 Install a self-hosted runner on the Windows desktop (label `desktop`), document the setup in `docs/ai-arena.md` (service vs manual start per D6).
      The setup runbook is written (docs/ai-arena.md, compute fleet → Setup runbook — Windows desktop, incl. the service-vs-manual D6 note); the install itself needs the human at the machine (registration token minting, service-vs-manual choice).
- [ ] 1.2 Install a Docker-based self-hosted runner on the NAS (label `nas`, CPU-capped container), documented likewise.
      The setup runbook is written (docs/ai-arena.md, compute fleet → Setup runbook — NAS; runner image, CPU cap, registration); the install itself needs the human (token minting, cap sizes).
- [ ] 1.3 Verify both runners pick up a trivial dispatch job and that a run on each produces byte-identical gate outputs for the same seed (cross-machine determinism sanity).

## 2. Experiments workflow

- [x] 2.1 Implement `.github/workflows/experiments.yml`: `workflow_dispatch` with inputs (job type, runner label, seed, budget, generations/population, agent specs); routes to labeled runners; uploads results as artifacts; commits result JSONs to the results branch.
- [x] 2.2 Implement the job types: `anchor-eval` (best checkpoint vs the anchor corpus — checkpoint passed via workflow artifact per D6), `sprt-compare` (two agent specs, SPRT bounds as inputs), `decksearch` (chunked: warm-start artifact in, archive out), `mcts-rows` (budget list).
      anchor-eval also accepts a runner-host `checkpoint_path` (the day-one path — a previous run's artifact needs something that uploaded it); decksearch's warm-start download is wired to the `results-decksearch-run<id>` artifact and passes `--init-archive`, which requires the flag from task 3.1 to land (until then a warm-start dispatch fails loudly, plain dispatches unchanged).
- [ ] 2.3 Tests: workflow syntax (actionlint), a dry-dispatch of each job type on the self-hosted runners, artifact round-trip.
      Workflow YAML validated by parse + structure check in the workflow commit (actionlint not installed locally — run it once available). The dry-dispatch of each job type and the artifact round-trip require the registered runners from tasks 1.1/1.2 (pending; registration tokens are minted by the human) — live-dispatch verification is still open.

## 3. Decksearch warm-start

- [x] 3.1 Implement `--init-archive <path>`: seed the population from a previous archive's genomes (fitness re-evaluated at the current budget), generation counter offset persisted in the output; absent file = fresh init unchanged.
- [x] 3.2 Tests: warm-start from a fixture archive continues the generation counter; a chunked search (two invocations) reaches the same archive as an unchunked equivalent within tolerance; absent-file default is byte-identical to today.

## 4. Vulkan spike + close-out

- [ ] 4.1 Benchmark burn wgpu (Vulkan) vs Flex CPU on the desktop: PPO update step (batch 256) + worker inference latency; record the decision in `docs/ai-arena.md` per D4.
- [ ] 4.2 Fleet table in `docs/ai-arena.md` (nodes, labels, roles, measured throughput); update the methodology run profile with the fleet routing.
      The fleet table and the run-profile fleet-routing bullet are written (docs/ai-arena.md, compute fleet section); the measured-throughput column fills after the first fleet runs (task 4.1's spike and the first dispatched jobs) — still open.
- [ ] 4.3 Run `openspec validate --all --strict --no-interactive`, then `./scripts/check.sh` on the desktop node (proves the fleet builds the workspace on Windows); both must pass.
