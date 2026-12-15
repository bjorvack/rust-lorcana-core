# Proposal

## Why

`cards/anna-heir-to-arendelle.ron` encodes "choose an **opposing** character" with `owner: Any`, so the controller may target their own character. The behavior test (`set_one_behavior::anna_prevents_the_chosen_characters_next_ready`) only picks an opposing target, so it cannot fail on this. The wrong clause came from the generated draft catalog and was pasted in. A second pass found `cards/mickey-mouse-wayward-sorcerer.ron` is missing its entire CEASELESS WORKER ability, a silent no-op that violates design invariant 7, while the matrix lists the card as Authored with a test for the other ability only. The same card's ANIMATE BROOM reduction targets `card_type: Any` instead of characters. Nothing mechanical compares encoded data against printed text, so more mismatches may exist. `scripts/apply-set-one-drafts.py` pasted "high-confidence" drafts directly into card files, which is how the Anna clause landed.

## What Changes

- Fix Anna's selection to `owner: Opponent` and add a negative regression test (own characters are not legal choices).
- Encode Mickey's CEASELESS WORKER with existing primitives (`CharacterBanishedInChallenge` with a `BanishedCardFilter` of owner You and classification Broom) and restrict ANIMATE BROOM to Broom characters, each with a behavior test.
- Add an ability-count check: every named ability header in printed text maps to at least one encoded ability, so a missing ability fails the build.
- Add a card-data fidelity audit that flags candidate mismatches between printed-text wording and typed data (opposing/another/your/each/up to/may/chosen) for human review.
- Record each audit finding as fixed, or accepted with a reason, in the coverage matrix `interpretation` field.
- Review every `owner: Any` selection (53 occurrences) against its printed text.
- Update the display text of Befuddle (official errata: "Return **chosen** character or item…") and Belle – Strange but Special (current wording "you may ink an additional card") to current official text, and record the Befuddle errata in its coverage `interpretation`. A comparison against LorcanaJSON found these as the only 2 of 204 cards whose text differs.
- Add a Befuddle behavior test showing an opposing Ward character is not a legal choice, which is the behavior the errata wording requires.
- Fix the draft template that produced the Anna clause so the draft catalog stops emitting it.

## Capabilities

### New Capabilities

### Modified Capabilities
- `set-one-catalog`: add a requirement that encoded selection ownership matches printed wording, enforced by tests plus an audit.

## Impact

- `cards/anna-heir-to-arendelle.ron`, `cards/mickey-mouse-wayward-sorcerer.ron`, possibly other card files the audit flags.
- `scripts/set_one_templates.py` (opposing-wording template), `cards/sets/set-1-drafts.ron`.
- `crates/lorcana-cards/tests/set_one_behavior.rs`, new audit test in `crates/lorcana-cards/tests/`.
- `docs/set-01-scope.md` (audit workflow).
