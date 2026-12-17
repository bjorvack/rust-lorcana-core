# Spec Delta

## ADDED Requirements

### Requirement: On-policy PPO training loop
The system SHALL train the policy and value heads with PPO from an on-policy transition buffer filled by self-play workers running the current policy, using generalized advantage estimation, a clipped surrogate objective, an entropy bonus, and gradient clipping.

#### Scenario: Training reduces the evaluation loss
- **WHEN** the loop trains over a fixed corpus with the pinned hyperparameters
- **THEN** the clipped-objective and value losses decrease and the KL penalty stays within its bound

#### Scenario: Variable action counts batch correctly
- **WHEN** the buffer holds transitions whose action enumerations differ in length
- **THEN** minibatching is shape-correct and no transition is silently dropped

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

### Requirement: Staged evaluation gates
The system SHALL evaluate checkpoints on a fixed mirrored-seat corpus against the reference agents and SHALL enforce staged gates: sanity (G0), ≥90% vs random (G1), ≥50% vs heuristic (G2), with results recorded per run.

#### Scenario: A gate report is produced per evaluation
- **WHEN** the harness evaluates a checkpoint
- **THEN** the report carries the win rates, the gate pass/fail states, the corpus identifier, and the checkpoint identity

#### Scenario: A gate failure blocks promotion
- **WHEN** a gate fails
- **THEN** the report marks the checkpoint as not promoted and the failure is visible in the run record
