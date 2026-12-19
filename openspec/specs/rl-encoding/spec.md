# rl-encoding Specification

## Purpose

The training data contract's front half: a generated, hash-bound card vocabulary and deterministic tensor encoding of telemetry decision records. One encoder serves the trainer, the eval harness, and later the wasm client; wasm-clean by construction.

## Requirements

### Requirement: Generated, hash-bound card vocabulary
The system SHALL generate a card vocabulary from the registry — definition-ID indices plus effect-op, trigger-kind, keyword, classification, and play-option indices with reserved unknown buckets — as a committed artifact whose canonical content hash is recorded, and SHALL refuse to encode against a mismatched hash.

#### Scenario: The vocabulary regenerates identically
- **WHEN** the vocabulary command runs twice against the same registry
- **THEN** the generated files are byte-identical, hash included

#### Scenario: Unknown types land in buckets
- **WHEN** encoding encounters a keyword or effect kind absent from the vocabulary
- **THEN** the encoding uses the reserved unknown bucket and flags the card low-confidence

#### Scenario: A mismatched vocabulary refuses to encode
- **WHEN** an encoder is constructed against a vocabulary whose hash does not match the recorded one
- **THEN** construction fails loudly naming both hashes

### Requirement: Deterministic decision-record encoding
The system SHALL encode a telemetry decision record — redacted view, legal-action list, chosen index — into tensors deterministically, with a versioned feature schema.

#### Scenario: The same record encodes identically
- **WHEN** the same decision record is encoded twice
- **THEN** the tensors are identical

#### Scenario: The action list encodes positionally
- **WHEN** a decision record's legal-action list is encoded
- **THEN** the encoded action tensors keep the enumeration's order and count, and the chosen index addresses that same order

### Requirement: Wasm-clean encoding
The encoding crate SHALL compile to `wasm32-unknown-unknown` with serde-only dependencies and no filesystem access.

#### Scenario: The crate builds for wasm
- **WHEN** the workspace is checked for the wasm32 target
- **THEN** `lorcana-encoding` compiles without warnings or filesystem dependencies
