# Tasks

## 1. Confirm

- [ ] 1.1 Confirm the gap against C1's triage report; discard this change if the vocabulary already exists.

## 2. Vocabulary and resolution

- [ ] 2.1 Add the prevention (permission or replacement, matching the landed permission style); enforce on every removal path before mutation.

## 3. Tests and gate

- [ ] 3.1 Unit and machine-level tests per scenario, then `scripts/docker-run.sh ./scripts/check.sh` green.
