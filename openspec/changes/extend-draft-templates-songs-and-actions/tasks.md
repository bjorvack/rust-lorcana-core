# Tasks

## 1. Templates

- [x] 1.1 Add exact-match templates for: the song sing static; deal N damage (chosen / each opposing); remove up to N; return to hand; look at top N with destinations; draw N with riders; opponent reveals and discards.
- [x] 1.2 Composing stays trigger-prefix + clause list with typed holes for numbers, classifications, and names; anything unmatched stays Unencoded.

## 2. Oracle gate

- [x] 2.1 Re-derive the Sets 1 and 2 encodings from the extended template vocabulary and require equality with the committed hand encodings before applying to Sets 3/4.

## 3. Apply

- [ ] 3.1 Run `draft --apply` for Sets 3 and 4; applied output is Encoded, never Verified; unmatched cards stay Unencoded.

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
