# Spec Delta

## ADDED Requirements

### Requirement: SPRT-gated checkpoint promotion
The trainer SHALL promote a checkpoint only when the sequential probability ratio test decides H1 for the challenger against the incumbent at the configured error rates, accumulating each checkpoint evaluation's vs-heuristic outcome sequence into the test; the first evaluation in a run SHALL always promote.

#### Scenario: A decisively better challenger promotes
- **WHEN** an evaluation's outcome sequence drives the SPRT to H1 against the incumbent
- **THEN** the challenger is promoted and becomes the new best

#### Scenario: A flat challenger never promotes
- **WHEN** repeated checkpoint evaluations measure at or below the incumbent's rate
- **THEN** the SPRT stays undecided or decides H0, and the incumbent remains the best checkpoint

#### Scenario: The promotion window survives a resume
- **WHEN** a run is stopped and resumed mid-promotion-window
- **THEN** the accumulator continues from the checkpoint and the window's decision is unaffected

### Requirement: Entropy-band halt
The trainer SHALL halt loudly when a per-iteration entropy falls below the configured entropy floor, naming the iteration and the observed entropy, with the pre-halt checkpoint preserved.

#### Scenario: A sub-floor entropy halts the run
- **WHEN** an iteration's entropy falls below the configured floor
- **THEN** the trainer halts with a diagnostic naming the iteration and value, and the last checkpoint is the pre-halt state

#### Scenario: A healthy run never trips
- **WHEN** entropy stays within its observed healthy band for a full run
- **THEN** the floor is never reported

### Requirement: Anchor-free evaluation option
The training runner SHALL support skipping the anchor corpus during checkpoint evaluations via a flag, with the default remaining anchors-on, and anchor-free reports SHALL omit anchor fields entirely.

#### Scenario: Fast-cadence evaluations skip anchors
- **WHEN** the runner runs with anchors disabled
- **THEN** checkpoint evaluations carry no anchor games and the report omits anchor fields

### Requirement: True resumed-run progress reporting
The trainer's progress reporting SHALL continue from the resumed cursor's iteration so logs reflect the true position in a run.

#### Scenario: A resumed run reports its true position
- **WHEN** a run resumes from a cursor at iteration N
- **THEN** the first progress report names an iteration greater than N
