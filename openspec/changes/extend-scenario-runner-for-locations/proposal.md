# Proposal

## Why

19 pending locations and ~12 location-interaction characters need scenario operations the closed format lacks: placing a location in play as a location, moving a character to it, and asserting location membership. Extending the format keeps verification data-shaped instead of reverting to bespoke Rust tests.

## What Changes

- Setup: place a location in play (kind-aware, with its version/willpower/lore).
- Act: move a labelled character to a labelled location (free or paid).
- Expect: a labelled card is at a labelled location; location lore counters.
- Fail-loud rules unchanged: unknown operations refuse; every scenario keeps nonempty expectations.

## Capabilities

### Modified Capabilities

- card-behavior-testing: location operations in the declarative scenario vocabulary.

## Impact

- c
- r
- a
- t
- e
- s
- /
- l
- o
- r
- c
- a
- n
- a
- -
- c
- a
- r
- d
- s
- /
- s
- r
- c
- /
- s
- c
- e
- n
- a
- r
- i
- o
- .
- r
- s
- ,
-  
- c
- r
- a
- t
- e
- s
- /
- l
- o
- r
- c
- a
- n
- a
- -
- c
- a
- r
- d
- s
- /
- t
- e
- s
- t
- s
- /
- b
- e
- h
- a
- v
- i
- o
- r
- _
- s
- c
- e
- n
- a
- r
- i
- o
- s
- .
- r
- s
- ,
-  
- d
- o
- c
- s
- /
- t
- e
- s
- t
- i
- n
- g
- .
- m
- d
- .
