# Design

## D1 — self-hosted runners, labeled by role

GitHub self-hosted runners installed on the desktop (Windows, label
`desktop`) and the NAS (Docker-based runner image, label `nas`, CPU-capped
via container limits). Jobs request runners by label; the experiments
workflow routes by role:

- `desktop`: decksearch production runs, training chunks, MCTS budget
  rows, the Vulkan spike — sustained work, dispatched overnight or
  whenever the machine is idle
- `nas`: patient queue — synergy re-mining as the sibling cache grows,
  small sweeps, nightly anchor-eval refresh

Security note (accepted for a personal single-user repo): a self-hosted
runner executes workflow code on the host; on a private repo where the
only committer is the owner, this is the standard personal-fleet setup.

## D2 — the experiments workflow is parameterized, not hand-written per job

One `workflow_dispatch` workflow with inputs (job type, runner label,
seed, budget, generations/population, agent specs) dispatching to the
committed CLI binaries. Every job is reproducible from its inputs: same
inputs + same commit = same results (determinism per seed, established
by the existing specs). Results upload as workflow artifacts AND commit
to a `runs/`-branch (bot commit) so the archive history lives in git.

## D3 — decksearch warm-start enables chunking

`lorcana-decksearch` gains `--init-archive <path>`: load a previous
archive's genomes as the initial population (fitness re-evaluated at the
current budget, generation counter offset persisted in the output). This
makes long searches chunkable across the 6-hour GitHub job limit and
resumable after interruption — the same discipline the PPO checkpoint
loop uses. No warm-start file = fresh init from anchors/random, exactly
as today.

## D4 — the Vulkan spike is a measurement, not a commitment

The 6800XT runs burn's wgpu (Vulkan) backend. The spike benchmarks the
PPO update step (batch 256, the profile that made Metal win 2.6× on the
training-stack spike) and worker inference latency on Windows, vs the
Flex CPU baseline on the same machine. Outcome: the desktop's
training-step device is set by the measurement — wgpu only if it wins
where updates matter. RDNA2 via Vulkan is burn-supported (per burn's
backend matrix); the risk is kernel-launch overhead at small batch, not
capability.

## D5 — SPRT-gated fleet promotion

Any fleet-produced claim ("the desktop run beat the last checkpoint")
promotes through the existing SPRT comparison — cross-machine results
are valid because fitness and evaluation are deterministic per seed and
the runner commits its full result sequence. No trust in wall-clock
anecdotes.

## D6 — open questions carried into tasks

- Windows runner as a service (auto-start on boot) vs manually started
  (T1.2).
- NAS runner in Docker vs bare (the NAS already runs a Docker stack;
  the runner image is the lower-friction path, T1.3).
- The anchor-eval job needs the anchor fixtures (committed ✓) and the
  best checkpoint — checkpoints are gitignored, so checkpoint-bearing
  jobs upload/download them as workflow artifacts (T2 note).
