# Tasks

## 1. Challenge-defender gate on replacements

- [x] 1.1 Add `ProposedEventChallenge { challenger, defender }` and `ProposedEventFacts.challenge`; the challenge-damage seam fills it, effect-clause proposals carry `None`; re-export from `state`.
- [x] 1.2 Add `Predicate::ProposedEventChallenge { role, other }`; evaluate the role gate against the facts' context (source-pinned, vacuously false without a source or context) and the `other` query like a proposed victim; share the owner-scope matching with `ProposedEvent`. Proposals evaluate against the pre-damage state so neither side's placed damage changes the other side's applicability (CR 4.6.6.2).
- [x] 1.3 Validate: reject the predicate outside a replacement's `applies_to` (reuse `proposed-event-outside-replacement`); read the `other` query.
- [x] 1.4 Tests: a replacement gated on a damaged defender rewrites only its challenger's incoming damage (defender still takes its damage); an undamaged defender does not trigger it; a non-participant's gate rewrites neither the challenge damage nor effect damage dealt during the challenge; validation accepts it in `applies_to` and rejects it elsewhere.

## 2. Enter-play-exerted for a card's own play

- [x] 2.1 Add `StaticModifier::EntersPlayExerted` and `CardDefinition::enters_play_exerted()` honoring only the canonical shape (unconditional, while-source-in-play).
- [x] 2.2 Honor the marker in `commit_play` (hand plays and Shift entries, after Shift inheritance, where Bodyguard's optional entry is applied) and in the resolver's effect play path.
- [x] 2.3 Validate: character-only (reuse `character-only-operation`); conditional or finite-duration markers rejected with the new `invalid-entry-marker` code.
- [x] 2.4 Tests: a hand play enters exerted and drying with no exert event and readies at the controller's next ready step; a shift entry exerts a ready stack; an effect play honors the marker; a plain character still enters ready; validation rejects non-character, conditional, and finite-duration markers.

## 3. Documentation

- [x] 3.1 `docs/expression-semantics.md`: the challenge-defender predicate and the entry marker.
- [x] 3.2 `docs/card-schema.md`: both encodings with the paired-challenge-damage caveat and the marker's shape rules.
- [x] 3.3 `docs/engine-model.md`: the challenge context on proposed facts and the entry-marker step in the enter-play pipeline.

## 4. Gate

- [x] 4.1 `cargo fmt --all`, then `./scripts/check.sh` green.
