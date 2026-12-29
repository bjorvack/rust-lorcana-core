# Proposal

## Why

Training seats encoded definitions from every declared set
(`crates/lorcana-nn/src/catalog.rs` loads all discovered manifests), so the
partially encoded Sets 3–4 skew the policy toward whichever of their cards
encoded first — vanillas before mechanics. Decision (2026-12-29, recorded
in the `train-and-promote-model` skill and project memory): **train only on
fully verified sets** — a set's definitions seat only once its coverage
matrix is entirely `Verified` with test evidence. Sets 1–2 qualify today;
Set 3 (111/204) and Set 4 (102/204) stay out until complete.

## What Changes

- Filter the training catalog's seated definitions to definitions of fully
  verified sets only; the seated-set list is printed at trainer startup so
  the operator (and the skill's pre-flight check) can confirm it.
- Reuse the shared evidence evaluation from `enforce-per-set-verification`:
  a matrix that merely declares every card `Verified` does not qualify when
  current card data or behavior evidence derives `Pending` or `Encoded`.
- The vocabulary fixtures follow the seated catalog (they are derived from
  it), so promoting an artifact trained on sets 1–2 changes the vocabulary
  hash only if the seated composition changed.
- A set whose matrix is fully Verified seats automatically on its next
  training run — no config edit; "extending the seated set list" stops
  being a deliberate code change and becomes a consequence of finishing
  the set.

## Capabilities

- `rl-training`: ADDED requirement — the training catalog seats only fully
  verified sets, and names them at startup.

## Impact

- `crates/lorcana-nn/src/catalog.rs` (set-level Verified filter +
  seated-set report), `bin/train.rs` (startup printout), their tests.
- The committed artifact stays valid (same vocabulary sha) unless the
  seated composition changes — Sets 1–2 were already the only fully
  verified sets, so the seated set of encoded definitions is unchanged
  until Set 3 completes… pending verification that Sets 3–4's partial
  encodings did not shift the vocabulary: the 2026-12-28 stale-artifact
  incident (vocab 5a75af6f → 136653df during Sets 3–4 encoding) suggests
  they did; if so, the filter changes the vocabulary again and the next
  promotion retrains — acceptable and expected.
- `docs/ai-arena.md` training-profile note.
