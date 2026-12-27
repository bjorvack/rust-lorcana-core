# Spec Delta

## ADDED Requirements

### Requirement: Conditional payment reductions
The system SHALL let a created payment reduction carry a condition, and the reduction SHALL apply only while the condition holds, expiring without effect otherwise.

#### Scenario: The reduction applies under its condition
- **WHEN** a player would pay for a matching card and the reduction's condition holds
- **THEN** the payment plan applies the reduction

#### Scenario: The condition stops holding
- **WHEN** the reduction's condition no longer holds
- **THEN** the reduction applies no discount and expires per its duration
