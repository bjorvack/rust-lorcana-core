# Proposal

## Why

The all-sets probe (sets 5–14, `all-sets-probe-archive:probe/report.md`) measures 74 triggered
abilities whose events `TriggerExpr` already supports but no template
family owns, so they all land in the triage's unowned bucket: challenge
events declared/against/damage-dealt/location-challenged (20), banish
events on self, ally-classified, and items (16), play/quest variants
(any card, another, opponent plays, classified quests,
Shift-conditional play) (13), singer and song-play (8), exert and
becomes-exerted (6), the Sets 1/2-proven challenge-banish wording (6),
and draw, ready, return-to-hand, discard-from-deck, and source-damage
(1 each). The runtime vocabulary is not the gap — template coverage and
triage routing are.

## What Changes

- Trigger templates for the engine-proven events: `ChallengeDeclared`
  (either participation), `ChallengeDamageDealt`, `CharacterBanished`
  (self/ally-classified/item filters), `CharacterSangSong`,
  `CardDrawn`, `ObjectReadied`, `ObjectExerted`, `DamageRemoved`,
  `CardDiscarded`, `CardLeftPlay`, and the `CardPlayed`/
  `CharacterQuested` variants (any card, another, opponent plays,
  classified, stat-filtered, Shift-conditional).
- Triage routing: the trigger-prefix list extends to these events so
  the classifier routes them to this family instead of the unowned
  bucket.
- The Sets 1/2 oracle gate (re-derive committed encodings, require
  equality) before any application; wordings no template synthesizes
  stay placeholders.

## Capabilities

### Modified Capabilities

- `card-import`: the template catalog covers the remaining trigger
  events; see the spec delta.

## Impact

- `crates/lorcana-cli/src/draft_templates.rs` and
  `triage_abilities.rs`, `docs/set-expansion-plan.md`. Depends on the
  clause families from the queued `extend-draft-templates-*` changes.

Measured: 74 unowned findings across sets 5, 6, 8, 9, 12, 14
(challenge 20, banish 16, play/quest variants 13, singer/song 8, exert
6, challenge-banish 6, draw/ready/return/discard/damage 5).
