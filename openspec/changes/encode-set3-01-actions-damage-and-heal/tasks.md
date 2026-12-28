# Tasks

## 1. Encode

- [x] 1.1 Encode: `ba-boom`, `quick-patch`, `repair`, `rise-of-the-titans`, `bestow-a-gift`. Template-applied where the triage report marks a hit; typed abilities otherwise. (No template hits for these five in `draft --set 3`; all hand-encoded.)
- [x] 1.2 Record interpretation calls in the coverage entries.

## 2. Extras

- [x] 2.1 `bestow-a-gift` moves 1 damage counter between characters (MoveDamage vocabulary).

## 3. Verify

- [x] 3.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only). (5 of 5 added and passing: `ba-boom`, `quick-patch`, `repair`, `bestow-a-gift`, and `rise-of-the-titans`. The last was unblocked by `fix-not-card-type-round-trip`: the card is re-encoded from ChooseOne to the faithful single-pool `Banish` over `card_type: Any` + `not_card_type: Some(Character)` on Play, so the scenario scripts a plain `Cards` choice — the Mode choice no longer exists.)
- [x] 3.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence. (5 of 5 flipped: `ba-boom`, `quick-patch`, `repair`, `bestow-a-gift`, and `rise-of-the-titans` with `scenario::rise-of-the-titans`.)

## 4. Gate

- [x] 4.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`).
- [x] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build). (Green through every step except the pre-existing known-red `lorcana-nn` `trained_agent` VocabHash pair (stale committed artifact); the wasm parity test `the_trained_agent_matches_the_native_runner` fails for the same stale-artifact root cause and is masked in the gate by cargo fail-fast — all other 8 parity tests pass. Rustdoc was reached only standalone (`cargo doc --workspace --no-deps --document-private-items` with `-D warnings`, green) because `set -e` aborts the gate at the known-red test step; the cards-only diff cannot affect rustdoc output.)
