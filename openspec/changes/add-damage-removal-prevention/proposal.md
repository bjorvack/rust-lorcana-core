# Proposal

## Why

Vision Slab ("Damage counters can't be removed from your characters") prevents damage removal, which is the dual of the landed RemoveDamage permission and needs a replacement or prevention on removal events. Proceed only if C1's triage confirms the gap.

## What Changes

- A prevention/replacement that refuses proposed damage removal against protected objects while the condition holds.
- Enforced before state mutation in every removal path (effects, heal-activated abilities, turn-boundary cleanup where applicable).
- Provenance: a refused removal is observable (no event recorded, or a declined event) so tests can distinguish refusal from no-op.

## Capabilities

### Modified Capabilities

- effect-resolution: damage-removal prevention is enforced on every removal path.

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
- o
- r
- e
- /
- s
- r
- c
- /
- r
- e
- s
- o
- l
- u
- t
- i
- o
- n
- /
- m
- a
- c
- h
- i
- n
- e
- /
- e
- f
- f
- e
- c
- t
- s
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
- o
- r
- e
- /
- s
- r
- c
- /
- t
- u
- r
- n
- /
- m
- a
- c
- h
- i
- n
- e
- /
- a
- c
- t
- i
- o
- n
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
- e
- n
- g
- i
- n
- e
- -
- m
- o
- d
- e
- l
- .
- m
- d
- .
