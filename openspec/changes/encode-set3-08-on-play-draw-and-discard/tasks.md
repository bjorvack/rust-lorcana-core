# Tasks

## 1. Encode

- [x] 1.1 Encode: `friar-tuck-priest-of-nottingham`, `gramma-tala-keeper-of-ancient-stories`, `jafar-lamp-thief`, `kida-protector-of-atlantis`, `magic-broom-dancing-duster`. Template-applied where the triage report marks a hit; typed abilities otherwise. All five wordings are template refusals, so all are hand-encoded. `friar-tuck-priest-of-nottingham` stays `Unencoded` per the batch rule: "the player or players with the most cards in their hand" needs player-ranking vocabulary the engine lacks (`ValueExpr::MaxPlayerCount` requires `owner: Opponent` and yields a count, not a player set; `SelectionExpr::Player` is unwired and has no criterion; `Chooser` has no most-cards variant). See the batch report.
- [x] 1.2 Record interpretation calls in the coverage entries.

## 2. Verify

- [x] 2.1 Add one declarative scenario per card to `cards/sets/set-3-behavior.ron` (nonempty expectations, fail-loud ops only). Three scenarios (Gramma Tala, Kida, Magic Broom); Jafar's top/bottom split cannot be expressed — the closed expect vocabulary asserts zones, never deck positions — so it stands in as the shared Rust test `set_three_behavior::jafar_lamp_thief_puts_the_chosen_card_on_top_and_the_other_on_the_bottom`, which asserts the exact deck order.
- [x] 2.2 Flip each coverage entry to Verified with `scenario::<card-id>` evidence. Four entries flipped (Friar Tuck stays Pending); Jafar's evidence is the shared test above.

## 3. Gate

- [x] 3.1 Regenerate `docs/set-3-status.md` (`python3 scripts/gen-set-status.py`). All four set docs regenerate; only Set 3's content changed (Verified 82→86, Pending 108→104).
- [x] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build). Green except the known pre-existing `lorcana-nn` `trained_agent` stale-artifact VocabHash failures (out of scope; retraining is a separate change). `cargo test` is fail-fast, so the masked remainder was verified separately: `cargo test --workspace --all-features -- --skip trained_agent` and the `-D warnings` rustdoc build both exit 0.