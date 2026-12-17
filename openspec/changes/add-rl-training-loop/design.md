# Design

## D1 — burn versions are pinned and aligned

`burn = 0.22.x` with `burn-rl = 0.22.1` (the matching stable line; both
published by burn's author, 0.23 is pre-release). Task 1.1 evaluates
`burn-train`'s `rl` feature: if its loop fits PPO (on-policy, GAE, clipped
objective, entropy), use it; otherwise hand-roll the loop against
`PolicyLearner` + `TransitionBuffer`. The decision is recorded in
`docs/ai-arena.md` before task 5 starts. The fallback is bounded: PPO on
burn tensors is ~300 lines either way.

> **2026-12-17 (task 1.1 outcome).** Decision: use burn-rl's `Environment`
> and `Policy` traits; hand-roll the PPO loop; do **not** depend on
> `burn-train`. Its only RL strategy is off-policy replay (no GAE, clipped
> objective, or entropy), and its `Custom(RLStrategy)` point requires the
> burn-train metric/checkpoint machinery for no algorithmic benefit. The
> on-policy rollout buffer is also hand-rolled (D5 note). Pinned
> `burn = 0.22.1`, `burn-rl = 0.22.1`; burn-rl is edition-2024, so
> `lorcana-nn` needs a ≥1.85 toolchain while the engine MSRV stays 1.81.

## D2 — the policy scores candidates, never a fixed action list

Action sets vary per decision point (enumeration sizes differ). The policy
head is a state-action scorer: the state encoder embeds the position, each
enumerated `LegalAction` embeds through the action encoder (command-kind
embedding + referenced card embeddings + parameter features), and the
policy distribution is a masked softmax over the enumerated candidates'
scores. A fixed output softmax would be wrong the moment enumeration
lengths change. The value and auxiliary heads read only the state
embedding.

## D3 — one encoder, three consumers

`lorcana-encoding` produces the tensors for (a) the PPO buffer, (b) the
eval harness, (c) later the wasm client. It is serde-only with no
filesystem access, compiles to wasm32 (a check task enforces it), and its
feature-schema version rides in weights metadata. Encoding is
deterministic: the same decision record encodes to identical tensors.

## D4 — the vocabulary is generated, committed, and hash-bound

A CLI command walks the registry and writes `fixtures/vocab/card-vocab.ron`
(plus JSON for the wasm client): definition-ID indices, effect-op,
trigger-kind, keyword, classification, and play-option indices, with
reserved unknown buckets. The file's canonical SHA-256 is recorded in it
(same discipline as the legality snapshots) and bound into weights
metadata. A model refuses to load against a mismatched vocabulary hash.
New sets extend additively; unknown types land in buckets with a
confidence flag (the new-set mechanism from the design record).

## D5 — on-policy buffer, shards stay archival

PPO consumes burn-rl's `TransitionBuffer` filled by live workers running
the current policy. Telemetry shards continue to be recorded during
training runs (unchanged arena behavior) for offline analysis and replay
parity, but the optimizer never trains from stale shards in this change.
Training from shard archives is a possible later addition, not here.

> **2026-12-17 (task 1.1 outcome).** Deviation: burn-rl's
> `TransitionBuffer` is a fixed-shape, random-sampling replay buffer — it
> cannot represent variable-length candidate enumerations (D2) and its
> random sampling is off-policy by construction. The PPO loop therefore
> consumes a hand-rolled on-policy rollout buffer in `lorcana-nn`
> (variable-shape, drained each iteration for GAE). The spec requirement
> ("an on-policy transition buffer filled by self-play workers") is met by
> that buffer; the shards-stay-archival rule is unchanged.

## D6 — reward is terminal; shaping is auxiliary, never in the reward

Win/loss ±1 at episode end. Lore tempo, card advantage, and game-end
reason are auxiliary prediction heads (supervised from the same
trajectories), not reward terms — no reward hacking surface. The value
head shares the state encoder; auxiliary losses are weighted sums on the
shared trunk.

## D7 — the MacBook run profile

- Device: CPU-first. Task 1.2's micro-benchmark (toy PPO step, inference
  latency) decides Metal-vs-CPU per role; the expected outcome is CPU
  worker inference + CPU or Metal training steps.
- Throughput budget: measured 330 decisions/s single-threaded; workers
  scale by cores to a 30–60 games/s target. The first gate run
  (~10⁶ games) is an overnight batch.
- Runs are checkpointed (model + optimizer + RNG seeds + buffer cursor)
  so every run is resumable after sleep/shutdown, and every eval is
  reproducible from checkpoints.

## D8 — staged evaluation gates

Recorded in `docs/ai-arena.md` per run:

- **G0 sanity**: losses finite, KL within bounds, entropy declining, no
  episode-error spike.
- **G1 random floor**: ≥ 90% win rate vs `RandomAgent` (seated mirrored).
- **G2 heuristic approach**: ≥ 50% vs `HeuristicAgent`.
- **G3 standing floor** (stretch for this change): ≥ 65% vs heuristic —
  the same margin the heuristic itself gates on.

Gates use mirrored seats over a fixed 200-game seed corpus and run from
the same checkpoint they evaluate.

## D9 — scope boundaries

No deck search (later change), no league/exploiters (snapshot-mix
opponents only), no Elo anchors, no MCTS, no set generalization protocol.
The encoding crate's wasm-cleanliness is verified now because the client
integration is the next change after this one.

## D10 — open questions carried into tasks

- `burn-train` rl feature fitness (T1.1) — use vs hand-roll.
- Metal vs CPU per role (T1.2).
- Hidden-state handling stays view-local in this change (no belief
  module); the opponent-hand auxiliary head is deferred unless G2 stalls
  on information poverty (T6.3 decides with data).

## Implementation deviations (dated)

> **2026-12-17 (tasks 2.x).** The redacted `GameView` carried no player
> lore at all — the win condition was invisible to every agent, so no
> policy could learn questing value. Lore is public information, so
> `GameView` gained a per-player lore map (populated in `view_for`) and
> the telemetry shard schema version bumped to 2 (decision records embed
> views). The rl-encoding spec is unchanged: the encoder still consumes
> the redacted view; the view itself became complete.

> **2026-12-17 (task 4.1).** The proposal's impact note placed the
> `Environment` adapter in `lorcana-arena`; it lives in `lorcana-nn`
> instead, because the dependency direction (burn only inside
> `lorcana-nn`) forbids arena from naming burn-rl traits. The adapter
> consumes only arena's public API (`enumerate`, `apply`,
> `decision_actor`, `DecisionRecord`).

> **2026-12-17 (tasks 4.1/5.1).** Only burn-rl's `Environment` trait is
> implemented. The `Policy` trait is not: its batched
> Observation/Action/ActionContext machinery buys nothing for the
> hand-rolled loop, and the policy driver needs one forward to yield
> action, log-prob, and value together. The trainer drives the concrete
> `PolicyDriver` directly; the recorded task-1.1 decision (Environment
> used, loop hand-rolled) is otherwise unchanged.

> **2026-12-17 (task 5.1).** The on-policy update masks padding
> candidates with a finite −1e9 score instead of −INF: the softmax
> underflows to exact zeros either way, but a finite mask keeps the
> backward pass free of 0 × inf NaNs (observed as NaN losses in the
> first smoke run attempt).
