# Proposal

## Why

99 Puppies and Dalmatian Puppy - Tail Wagger ("You may have up to 99 copies of this card in your deck") are deck-construction rules, not runtime behavior; the default 4-copy limit and legality checks live in `deck-legality`. Proceed only if C1's triage confirms the gap.

## What Changes

- A per-definition copy-limit override ("up to N copies in your deck") read by deck legality.
- The default limit stays 4; the override is data on the definition, validated with the other card fields.
- Verification is a deck-legality test, not a behavior scenario; the cards still get behavior scenarios for their non-deck-limit abilities (99 Puppies' lore trigger).

## Capabilities

### Modified Capabilities

- deck-legality: per-definition copy limits override the default deck limit.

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
-  
- (
- d
- e
- f
- i
- n
- i
- t
- i
- o
- n
-  
- f
- i
- e
- l
- d
- )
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
- s
- r
- c
- /
- l
- e
- g
- a
- l
- i
- t
- y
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
- c
- a
- r
- d
- -
- s
- c
- h
- e
- m
- a
- .
- m
- d
- .
