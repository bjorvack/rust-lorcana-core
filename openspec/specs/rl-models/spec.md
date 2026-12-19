# rl-models Specification

## Purpose

The play-policy stack: card/state/action encoders with a masked-softmax policy head over enumerated candidates, value and auxiliary heads on the shared state trunk, and versioned artifacts bound to the vocabulary hash.

## Requirements

### Requirement: Masked policy over enumerated candidates
The system SHALL produce the policy distribution as a masked softmax over scores assigned to the enumerated candidate actions of the current decision point, for any enumeration size, and the value and auxiliary heads SHALL read only the state representation.

#### Scenario: The distribution covers any enumeration size
- **WHEN** forward passes run for decision points whose enumerations differ in length
- **THEN** each policy output has the length of its own enumeration and sums to one

#### Scenario: Auxiliary heads do not touch the action input
- **WHEN** the value and auxiliary heads are evaluated
- **THEN** their outputs depend only on the state representation

### Requirement: Versioned, hash-bound artifacts
The system SHALL save and load model artifacts through `burn-store` with metadata binding the vocabulary hash and the feature-schema version, and SHALL refuse to load against a mismatched binding.

#### Scenario: An artifact round-trips
- **WHEN** a model is saved and loaded against matching vocabulary and schema versions
- **THEN** inference outputs are identical before and after

#### Scenario: A stale artifact refuses to load
- **WHEN** an artifact's recorded vocabulary hash or feature-schema version differs from the runtime's
- **THEN** loading fails loudly naming both sides of the mismatch

### Requirement: Deterministic inference
The system SHALL produce identical inference outputs for identical inputs on the same device, independent of batch composition.

#### Scenario: Batch composition does not change a decision
- **WHEN** the same decision is encoded alone and inside a larger batch
- **THEN** its policy and value outputs match within float tolerance
