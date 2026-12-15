# Design

## Context

The matrix is deserialised by a test-local struct (`CoverageEntry`, `set_one_catalog.rs`) and by the CLI, with `status: String` and `family: String`. Tests are referenced as `module::function` strings. The drafts file is validated against the real serde types by `set_one_drafts.rs`, but its content is suggestion data that is already pasted into cards.

## Goals / Non-Goals

**Goals:**
- One place for card status; computed views instead of committed copies.
- Test references that cannot rot.
- A gate that fails when Set 1 is incomplete.

**Non-Goals:**
- Changing which cards are complete; this is bookkeeping and enforcement.
- Set generation tooling; that is `add-set-import-command`.

## Decisions

1. **Move the matrix types into `lorcana-cards`** (not test-local) so the CLI and tests share them. `Status` enum: `Pending | Encoded | Verified`; `Family` enum with a closed tag set, entries hold `Vec<Family>`.
2. **Resolve test references by scanning test sources.** A test collects `fn` names in `crates/*/tests/*.rs` (module = file stem) and asserts each `tests:` entry exists. Alternative: run `cargo test -- --list` in-test; rejected as slow and recursive. Source scan is deterministic and cheap.
3. **Redefine statuses before enforcing them.** `Pending` = mechanics not encoded; `Encoded` = no unencoded placeholder remains, but no referenced test body exercises the card; `Verified` = no placeholder remains and at least one referenced test body exercises the card. Set 1 completion requires every card `Verified`. The old `Authored` meaning is retired because it contradicts the archived completion claim.
3a. **Placeholders decide `Pending`.** A card with any `Unencoded` placeholder is `Pending` regardless of what the matrix says; a matrix entry claiming `Encoded` or `Verified` for such a card is a validation error. The matrix can't claim completeness the card data contradicts.
4. **Un-ignore the completeness test only when current data passes.** While any card is not `Verified`, keep it ignored as an explicit report; the ordinary matrix test still rejects dangling test references and statuses that contradict placeholder or test-body evidence. Once every card is `Verified`, un-ignore it so `Pending` and unexercised cards block `./scripts/check.sh`.
5. **Delete generated markdown and drafts**; `lorcana-cli triage` regenerates the worklist from card data when needed. Remove `set_one_drafts.rs` with its fixtures.


## Risks / Trade-offs

- Source-scanning test names can miss macro-generated tests. Mitigated by failing loudly (unresolved reference), so a miss is visible and fixable.
- Re-classifying 164 `Authored` cards may show real gaps, and Set 1 completion may have to be reopened. That is the intended outcome rather than a risk to hide.
