# Spec Delta

## MODIFIED Requirements

### Requirement: Zones and visibility

The system SHALL model the six zones and separate public and private zones
from face-up, face-down, revealed, and privately-known visibility. Inkwell
card identities SHALL follow the knowledge tiers (CR 4.2.1.1 / 4.2.3.2 /
7.5.6), inkwell card exertion SHALL be exposed as public status (CR 7.5.4),
deck faces SHALL be redacted in every view unless a look effect grants the
knowledge (CR 7.2.2), and free inspection of inkwell faces SHALL stay
prevented (CR 7.5.4).

#### Scenario: Inkwell faces remain hidden

- **WHEN any player, including the owner, queries cards in the inkwell
- **THEN** the response exposes nothing beyond the knowledge tiers report —
  tiered identities and exertion — and no query path performs a free look

#### Scenario: Hand-inked cards are public knowledge

- **WHEN the active player inks a card from their hand via the turn action
- **THEN** every viewer's view identifies that inkwell card

#### Scenario: Effect-inked from hand is owner-only knowledge

- **WHEN an effect puts a card from the owner's hand into their inkwell
  without revealing it
- **THEN** the owner's view identifies the card and every other viewer's view
  leaves it anonymous

#### Scenario: Effect-inked from elsewhere stays unknown

- **WHEN an effect puts a card from another zone into an inkwell and no
  viewer saw it in the source zone
- **THEN** every view, including the owner's, leaves the card anonymous

#### Scenario: Inkwell exertion is public status

- **WHEN the active player pays three ink for a card
- **THEN** each payer's inkwell card view reports exerted, identically for
  every viewer

#### Scenario: Deck faces never leak to their owner

- **WHEN a view is produced for the deck's owner
- **THEN** deck card views carry no definition unless a look effect granted
  that player knowledge of them

#### Scenario: A deck-top look grants knowledge for its window

- **WHEN an effect lets a player look at the top cards of their deck
- **THEN** those cards are identified in that player's view while the
  knowledge is granted and redacted again afterwards

#### Scenario: Visibility is independent of zone

- **WHEN a card is face down or revealed in a zone
- **THEN** its visibility state is tracked separately from the zone itself
