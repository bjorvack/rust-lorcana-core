# rl-training Specification

## Purpose

The on-policy PPO training loop with checkpoint/resume, worker weight sync, best-checkpoint retention, a snapshot opponent pool, KL-bounded updates, and staged evaluation gates (sanity, random floor, heuristic bar).

## Requirements

### Requirement: On-policy PPO training loop
The system SHALL train the policy and value heads with PPO from an on-policy transition buffer filled by self-play workers running the current policy, using generalized advantage estimation, a clipped surrogate objective, an entropy bonus, and gradient clipping.

#### Scenario: Training reduces the evaluation loss
- **WHEN** the loop trains over a fixed corpus with the pinned hyperparameters
- **THEN** the clipped-objective and value losses decrease and the KL penalty stays within its bound

#### Scenario: Variable action counts batch correctly
- **WHEN** the buffer holds transitions whose action enumerations differ in length
- **THEN** minibatching is shape-correct and no transition is silently dropped

### Requirement: KL-bounded updates
The system SHALL abort the remaining minibatches of the current epoch and all remaining epochs of a PPO update once the estimated policy KL divergence of an applied minibatch exceeds the configured target, and SHALL record how many minibatches were applied.

#### Scenario: An update aborts at its KL target
- **WHEN** the KL estimate after an applied minibatch exceeds the configured target
- **THEN** the remaining minibatch and epoch work of that update is skipped and the update metrics carry the applied-minibatch count

#### Scenario: The guardrail is disabled
- **WHEN** the KL target is not configured
- **THEN** every planned minibatch of every epoch is applied

### Requirement: Checkpoint and resume
The system SHALL checkpoint the model, optimizer, RNG seeds, and buffer cursor, and SHALL resume a run from its checkpoint with the training trajectory continuing deterministically.

#### Scenario: A resumed run continues its trajectory
- **WHEN** a run is stopped at a checkpoint and resumed
- **THEN** the post-resume trajectory matches an uninterrupted run from that checkpoint

### Requirement: Worker weight sync
Self-play workers SHALL reload the latest policy on the sync cadence, deterministically per seed, and SHALL continue recording telemetry shards during training.

#### Scenario: Synced workers change behavior together
- **WHEN** a sync cadence fires
- **THEN** all workers run the same new policy and subsequent episodes are reproducible per seed

### Requirement: Best-checkpoint promotion
The system SHALL retain the best checkpoint seen so far under the run's `best/` directory: a checkpoint evaluation that improves the vs-heuristic win rate (ties broken by vs-random) is written there together with a report naming the iteration, and a resumed run continues promoting against the recorded best.

#### Scenario: An improving evaluation is promoted
- **WHEN** a checkpoint evaluation improves on the best recorded vs-heuristic rate
- **THEN** a second checkpoint and its `best.json` report are written under `best/`

#### Scenario: A non-improving evaluation leaves the best checkpoint untouched
- **WHEN** a checkpoint evaluation does not improve on the best recorded rate
- **THEN** the `best/` directory keeps the previously promoted checkpoint and report

### Requirement: Snapshot opponent pool
The system SHALL seat worker episodes' non-learner seat with a policy loaded from a random snapshot of the configured pool directory with the configured per-episode probability, SHALL record only learner-seat transitions in the rollout buffer, and SHALL degrade to mirror self-play when the pool is empty, missing, or malformed.

#### Scenario: A pool snapshot plays the non-learner seat
- **WHEN** the pool directory contains snapshots and the per-episode probability draw selects one
- **THEN** the non-learner seat acts on the loaded snapshot policy while the learner seat keeps the current policy, and only learner-seat transitions enter the buffer

#### Scenario: An empty or malformed pool degrades to mirror
- **WHEN** the pool directory is missing or empty, or a drawn snapshot fails to load
- **THEN** the episode falls back to mirror self-play with a logged warning and the run continues

### Requirement: Staged evaluation gates
The system SHALL evaluate checkpoints on a fixed mirrored-seat corpus against the reference agents and SHALL enforce staged gates: sanity (G0), ≥90% vs random (G1), ≥50% vs heuristic (G2), with results recorded per run.

#### Scenario: A gate report is produced per evaluation
- **WHEN** the harness evaluates a checkpoint
- **THEN** the report carries the win rates, the gate pass/fail states, the corpus identifier, and the checkpoint identity

#### Scenario: A gate failure blocks promotion
- **WHEN** a gate fails
- **THEN** the report marks the checkpoint as not promoted and the failure is visible in the run record
