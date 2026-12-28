# Tasks

## 1. Vocabulary

- [ ] 1.1 Add the once-per-turn frequency qualifier to triggered abilities; compose with the usage-limit counting from `add-modal-limited-and-floating-effects`; only successful resolutions count.

## 2. Templates

- [ ] 2.1 "Once during your turn, whenever …" trigger template mapping to the qualifier; triage routes the prefix out of the unowned bucket.

## 3. Verification

- [ ] 3.1 Tests per scenario (fires once, resets next turn, failed events do not consume the limit); `scripts/docker-run.sh ./scripts/check.sh` green.
