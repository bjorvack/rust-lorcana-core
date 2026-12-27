# Tasks

## 1. Templates

- [ ] 1.1 Add exact-match templates for: arrival triggers (lore when a character moves here); "whenever a character quests while here"; move-cost reduction; while-here statics.
- [ ] 1.2 Composing stays trigger-prefix + clause list with typed holes for numbers, classifications, and names; anything unmatched stays Unencoded.

## 2. Oracle gate

- [ ] 2.1 Re-derive the Sets 1 and 2 encodings from the extended template vocabulary and require equality with the committed hand encodings before applying to Sets 3/4. Also require the encoded Set 3 locations (agrabah-marketplace family) to re-derive unchanged.

## 3. Apply

- [ ] 3.1 Run `draft --apply` for Sets 3 and 4; applied output is Encoded, never Verified; unmatched cards stay Unencoded.

## 4. Gate

- [ ] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
