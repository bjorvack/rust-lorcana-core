# mcts-search Specification

## Purpose

Information-set MCTS over the cheap-clone engine: decklist-fair determinization, UCT over the redacted enumeration, loud budgets — the strongest eval opponent, a distillation teacher, and an analysis tool.

## Requirements

### Requirement: Information-set search with redaction discipline
The system SHALL provide an MCTS search agent that operates on a machine clone handed to it at the current decision point, determinizing hidden zones by sampling from the known decklist minus observed cards, expanding only the root decision point's redacted enumeration, and returning a chosen action from that enumeration. The search SHALL never read hidden card identities outside its sampled determinizations, and the view-only `Agent` boundary for ordinary agents SHALL remain unchanged.

#### Scenario: Determinizations stay honest
- **WHEN** determinization samples are recorded across a search
- **THEN** no sampled hidden card identity originates outside the opponent's known decklist minus observed cards

#### Scenario: The chosen action is root-legal
- **WHEN** the search returns a decision
- **THEN** the chosen action is a member of the root decision point's redacted enumeration

#### Scenario: Machine access does not elevate the boundary
- **WHEN** the runner hands the MCTS agent a machine clone and the redacted root view
- **THEN** ordinary view-only agents keep the unchanged `Agent` boundary, and the search's hidden-zone access is limited to decklist-fair sampling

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
