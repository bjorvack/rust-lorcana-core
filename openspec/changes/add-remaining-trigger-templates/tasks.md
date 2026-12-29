# Tasks

## 1. Templates

- [ ] 1.1 Challenge templates: declared (challenger or challenged participation), damage dealt in a challenge, location-challenged and banished.
- [ ] 1.2 Banish templates: self-banished, ally/classified banished, item banished, banished-in-challenge (the Sets 1/2-proven wording).
- [ ] 1.3 Play and quest variants: any card, another card, opponent plays (character/song), classified quests, stat-filtered and Shift-conditional plays.
- [ ] 1.4 State-change templates: singer, exert/becomes-exerted, draw, ready, return-to-hand, discard-from-deck, damage dealt by the source.

## 2. Routing

- [ ] 2.1 Extend the triage trigger-prefix list to route these events to this family; the unowned bucket shrinks accordingly.

## 3. Verification

- [ ] 3.1 Sets 1/2 oracle gate: re-derivation equals committed encodings; wordings outside the templates stay Unencoded. Family variants whose only committed precedent is a Set 3/4 encoding (challenge-banish riders, banish-into-inkwell, sing repeats) are pinned against those committed encodings by the catalog-wide parse oracle — land this change after the Set 3 trigger-heavy batches (`encode-set3-06`, `-07`, `-15`, `-16`) commit their precedents and before the Set 4 batches begin, per the 2026-12-29 all-sets ordering.
- [ ] 3.2 `scripts/docker-run.sh ./scripts/check.sh` green.
