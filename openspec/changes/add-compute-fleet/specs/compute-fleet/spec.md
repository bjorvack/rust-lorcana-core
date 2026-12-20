# Spec Delta

## ADDED Requirements

### Requirement: Labeled runner fleet
The repository SHALL support self-hosted runners labeled by role (`desktop`, `nas`), and workflow jobs SHALL route to a role by requesting its label; results and gates SHALL be identical across roles for the same inputs.

#### Scenario: A job routes to its labeled role
- **WHEN** a workflow job requests the `desktop` label
- **THEN** it executes on the desktop runner, and a job requesting `nas` never lands there

#### Scenario: Cross-machine determinism
- **WHEN** the same seeded evaluation runs on two different fleet nodes
- **THEN** the results are identical (determinism per seed is machine-independent)

### Requirement: Parameterized experiments workflow
The system SHALL provide a `workflow_dispatch` experiments workflow with parameterized job types — anchor evaluation, SPRT comparison, decksearch chunk, MCTS budget rows — executing on labeled runners, uploading results as artifacts, and committing result JSONs to a results branch.

#### Scenario: A dispatched job produces its artifact
- **WHEN** a job type is dispatched with valid inputs to a labeled runner
- **THEN** the job completes and its result artifact is uploaded and retrievable

#### Scenario: Result JSONs land on the results branch
- **WHEN** a job completes with results
- **THEN** the workflow commits the result JSONs to the results branch with the inputs recorded

### Requirement: Decksearch warm-start
The deck search SHALL accept `--init-archive <path>` to seed its population from a previous archive's genomes with the generation counter offset persisted, and SHALL behave exactly as today when the file is absent.

#### Scenario: A chunked search continues its counter
- **WHEN** a search is split into two invocations, the second warm-started from the first's archive
- **THEN** the generation counter continues across the boundary

#### Scenario: Warm-start and fresh agree on behavior
- **WHEN** no init archive is given
- **THEN** the search initializes exactly as before the feature

### Requirement: GPU backend decision by measurement
The system SHALL benchmark the wgpu (Vulkan) backend against the Flex CPU baseline on the desktop node for the PPO update step and worker inference latency, and SHALL record the per-role device decision in the run documentation.

#### Scenario: The spike produces the decision
- **WHEN** the update-step and inference benchmarks complete on the desktop
- **THEN** the recorded decision names the per-role device and the measured numbers
