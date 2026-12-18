# Spec Delta

## ADDED Requirements

### Requirement: Information-set search over the redacted view
The system SHALL provide an MCTS agent that searches from the redacted view of its seat, determinizing hidden zones by sampling from the known decklist minus observed cards, and the agent SHALL never read hidden card identities or the underlying game state.

#### Scenario: Determinizations stay honest
- **WHEN** determinization samples are recorded across a search
- **THEN** no sampled hidden card identity originates outside the opponent's known decklist minus observed cards

#### Scenario: The agent plugs into the existing boundary
- **WHEN** the MCTS agent runs as an evaluation opponent
- **THEN** it decides from the enumerated legal actions and its redacted view alone

### Requirement: Budgeted, deterministic search
The search SHALL enforce its simulation and wall-clock budget loudly, expand only enumerated legal actions, and produce identical root decisions for identical seeds, views, and budgets.

#### Scenario: Exhausted budget is loud
- **WHEN** the search exceeds its simulation or wall-clock budget without returning a decision
- **THEN** it aborts with a diagnostic naming the budget and the decision point

#### Scenario: The same seed searches identically
- **WHEN** the same root decision is searched twice with the same seed and budget
- **THEN** the chosen action and the visited-action statistics are identical

### Requirement: Search strength is measured and recorded
The system SHALL measure the MCTS agent's win rate against the reference heuristic at documented simulation budgets and record the budget–strength table in the run documentation.

#### Scenario: The budget table exists
- **WHEN** the strength measurements at the documented budgets complete
- **THEN** each budget's win rate against the heuristic is recorded with its corpus identifier
