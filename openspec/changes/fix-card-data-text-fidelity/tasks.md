# Tasks

## 1. Fix Anna

- [x] 1.1 Add a failing regression test that the controller's own character is not an offered choice for Anna – Heir to Arendelle, and verify it fails before the fix.
- [x] 1.2 Change Anna's selection to `owner: Opponent` and verify the new test and the existing Anna test pass.
- [x] 1.3 Stop `scripts/apply-set-one-drafts.py` from writing card files without review (or remove it), and fix the `scripts/set_one_templates.py` opposing-wording template and regenerate `set-1-drafts.ron`, and verify the draft no longer emits `owner: Any` for "opposing".

## 1b. Current official text

- [x] 1b.1 Update Befuddle and Belle – Strange but Special display text to current official wording and record the Befuddle errata in the coverage matrix.
- [x] 1b.2 Add a Befuddle test that an opposing Ward character is not offered and an own Ward character is.

## 2. Fix Mickey Mouse – Wayward Sorcerer

- [x] 2.1 Add a failing behavior test for CEASELESS WORKER (a Broom banished in a challenge may return to hand, and a non-Broom does not trigger it), and verify it fails before the fix.
- [x] 2.2 Encode CEASELESS WORKER and restrict ANIMATE BROOM to characters, and verify both tests and the existing discount test pass.
- [x] 2.3 Update the coverage matrix test list for the card.

## 3. Audit

- [x] 3.0 Add the ability-count check, and verify it fails on Mickey's pre-fix data and passes after.
- [x] 3.1 Add the word-to-field audit test with reminder-text stripping, and verify it flags Anna's pre-fix data.
- [x] 3.2 Review every audit hit and every `owner: Any` selection against current official text; fix or record an `interpretation`, and verify the audit passes.
- [x] 3.3 Add a negative legality test for each additional card fixed.

## 4. Documentation and gate

- [x] 4.1 Document the audit workflow and allowlist convention in `docs/set-01-scope.md`.
- [x] 4.2 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.
