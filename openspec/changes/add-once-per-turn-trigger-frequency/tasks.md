# Tasks

## 1. Probe

- [x] 1.1 Probe the composition: `UsagePolicy::OncePerTurn` already gates a second resolution (receipt spent at successful resolution), but the occurrence still QUEUED to the bag and died there as `UsageExhausted` — the missing half was queue-time. The limit primitive itself is owned by `add-modal-limited-and-floating-effects`; no new vocabulary needed.

## 2. Trigger-side

- [x] 2.1 The trigger queue consults the same receipt: after a successful resolution this turn, further occurrences of the ability are skipped at queue time (the bag never holds a spent-receipt entry; skipping is not a failure). Failed resolutions leave the receipt unspent.
- [x] 2.2 Machine test: resolve once, commit a second play event for the same card, a fresh full-log scan queues nothing and records no failure; after the turn advance the same scan queues per event for the resolution-time gate to arbitrate.

## 3. Templates and routing

- [ ] 3.1 The "Once during your turn, whenever …" prefix template and triage routing — the remaining-trigger-templates scope (the prefix composes the documented usage policy).

## 4. Gate

- [x] 4.1 `scripts/docker-run.sh ./scripts/check.sh` green except the known pre-existing lorcana-nn trained_agent stale-artifact failures.
