# rl-environment Specification

## Purpose

The burn-rl Environment adapter over the deterministic arena: one step = one enumerated action, terminal ±1 reward only, loud failures — the seam between the rules engine and any RL trainer.

## Requirements

### Requirement: Burn-rl environment adapter over the arena
The system SHALL implement the burn-rl `Environment` trait over the arena such that one step applies one enumerated action, the observation is the encoded redacted view, the action mask is the enumeration, and the reward is the terminal win/loss.

#### Scenario: The adapter agrees with the arena runner
- **WHEN** the same seed drives an episode through the adapter and through `lorcana_arena::run` with equivalent decisions
- **THEN** the results and step counts are identical

#### Scenario: Every decision kind flows through one interface
- **WHEN** an episode reaches mulligan, main-phase, and resolution decisions
- **THEN** the adapter steps through all of them with the same observation/mask/reward shape

#### Scenario: A stuck episode fails loudly
- **WHEN** the machine offers no accepted action or the step budget is exhausted
- **THEN** the adapter returns a loud environment error naming the seed and step, never a hang

### Requirement: Terminal reward only
The adapter SHALL emit zero reward for every non-terminal step and ±1 at the episode's end; no intermediate shaping enters the reward.

#### Scenario: A losing game rewards −1 exactly once
- **WHEN** an episode ends with the agent's loss
- **THEN** exactly one reward of −1 is emitted and all prior steps emitted zero
