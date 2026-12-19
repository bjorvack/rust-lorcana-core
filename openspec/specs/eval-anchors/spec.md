# eval-anchors Specification

## Purpose

Real human tournament decks are the evaluation bar: a one-way importer converts the sibling cache into validated, deduplicated anchor decks, and the eval harness measures the policy against them with per-anchor breakdowns under the 55% success-bar gate. Anchors are evaluation-only — never training data.

## Requirements

### Requirement: Cache-to-anchor import with classified rejections
The system SHALL import deck JSON files from a cache directory, match card names against the registry by normalized full printed name, and write each deck that passes legality validation as an anchor; every rejected deck SHALL be recorded with its reason class and source metadata.

#### Scenario: A Set-1-era tournament deck imports
- **WHEN** the importer runs over a cache containing a 60-card deck whose every card matches a registered definition
- **THEN** an anchor file is written with identity-level definition-ID counts, the deck's inks, and its source metadata

#### Scenario: An unmatched card rejects the deck
- **WHEN** a candidate deck names a card absent from the registry (for example a later-set card)
- **THEN** the deck is rejected and the rejection log names the unmatched cards

#### Scenario: A legality failure rejects the deck
- **WHEN** a candidate deck fails `FormatRules` validation (for example five copies of one card)
- **THEN** the deck is rejected and the rejection log carries the deck-legality diagnostic

### Requirement: Deduplication by deck content
The system SHALL identify anchors by the SHA-256 of their sorted definition-ID/count list, collapsing identical decks from different sources into one anchor whose metadata records every source.

#### Scenario: The same deck in two tournaments is one anchor
- **WHEN** the cache contains two byte-different deck files with identical card lists
- **THEN** one anchor is written whose sources record both tournaments

#### Scenario: Re-import is idempotent
- **WHEN** the importer runs twice over an unchanged cache
- **THEN** the anchor files and index are byte-identical

### Requirement: Anchors as evaluation opponents with per-seat decks
The evaluation harness SHALL support the policy and its opponent playing different decks: the policy plays its own deck while the opponent seat plays an anchor deck piloted by the heuristic agent, in both seat orderings.

#### Scenario: The anchor opponent plays its own decklist
- **WHEN** an evaluation game runs against an anchor opponent
- **THEN** the opponent seat's played definitions are exactly the anchor's decklist

#### Scenario: Anchor evaluation mirrors the turn order, not the decks
- **WHEN** the anchor corpus is evaluated
- **THEN** each matchup plays twice — policy moving first, then anchor moving first — with deck-to-pilot assignments fixed: the policy always plays its own deck and the heuristic always pilots the anchor deck

#### Scenario: Absent anchors preserve current behavior
- **WHEN** no anchors are configured
- **THEN** the evaluation runs exactly as before the anchor feature

### Requirement: The success-bar gate
The evaluation report SHALL carry per-anchor win rates and a `vs_anchors` gate — the fraction of anchor games won by the policy at or above 55% — computed whenever anchors are present, and marked provisional when the anchor corpus holds fewer than three decks.

#### Scenario: The gate passes above the bar
- **WHEN** the policy wins at least 55% of anchor-corpus games
- **THEN** the `vs_anchors` gate state is pass

#### Scenario: A small corpus is provisional
- **WHEN** the anchor corpus holds fewer than three anchors
- **THEN** the gate state carries a provisional marker regardless of the rate

### Requirement: Anchors never touch training
Anchor decks SHALL be excluded from the training buffer, the opponent snapshot pool, and all rollout sampling; they exist only in the evaluation harness.

#### Scenario: The pool never contains an anchor deck
- **WHEN** the opponent snapshot pool is populated during training
- **THEN** no anchor-derived decklist enters it, and no anchor game's transitions enter the rollout buffer
