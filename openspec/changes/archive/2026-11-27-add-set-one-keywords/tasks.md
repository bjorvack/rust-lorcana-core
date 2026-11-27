# Tasks

## 1. Keyword infrastructure

- [x] 1.1 Implement typed keyword instances with parameters, source, duration, and validation, and verify invalid or unknown keywords fail before runtime use.
- [x] 1.2 Implement keyword grant and removal through rule modifiers, and verify duplicate non-numeric grants do not stack and the longer duration controls expiry.
- [x] 1.3 Add keyword hooks only where needed for challenge legality, damage, readying, target choice, singing, play permission, and duration expiry, and verify unsupported hooks fail clearly.

## 2. Challenge-related keywords

- [x] 2.1 Implement Bodyguard eligibility and verify an exerted Bodyguard can be challenged under the keyword rule while eligibility ends when it leaves play.
- [x] 2.2 Implement Challenger(n) as challenge-scoped strength and verify the bonus applies during damage calculation and ends after the challenge.
- [x] 2.3 Implement Evasive challenge restriction and verify non-Evasive challengers are rejected while Evasive challengers proceed.
- [x] 2.4 Implement Reckless quest prevention and its challenge requirement at the applicable checkpoint.
- [x] 2.5 Implement Rush same-turn challenge permission while retaining normal legality restrictions.

## 3. Shift and Singer

- [x] 3.1 Implement Set 1 Shift as a complete play option with ink cost and same-name target requirements, and verify legal and invalid target behavior.
- [x] 3.2 Verify shifting onto exerted and drying targets inherits stack state and the resulting stack moves atomically.
- [x] 3.3 Implement Singer(n) as an effective singing-cost modifier and singing as an alternate play cost, and verify ineligible singers are rejected.
- [x] 3.4 Verify the exerted singer appears in payment context for later effects.

## 4. Support and Ward

- [x] 4.1 Implement Support as a resolved-once effect using current eligible strength, and verify target eligibility, stored amount, later source changes, and duration expiry.
- [x] 4.2 Implement Ward target-choice restriction and verify opponents are blocked while the controller is not blocked by Ward itself.

## 5. Interaction coverage and quality gate

- [x] 5.1 Add behavior and interaction tests for all nine keywords, including at least one cross-keyword or turn-action interaction per keyword.
- [x] 5.2 Update `docs/expression-semantics.md` and `docs/set-01-scope.md` if keyword implementation decisions refine them, and verify documented keyword behavior matches tests.
- [x] 5.3 Run `openspec validate --all --strict --no-interactive` and `./scripts/check.sh`, and resolve all failures.

## Workflow follow-up

- Archive the change after all nine keywords are reviewed and implemented.
- Encode Set 1 card content using these keyword primitives.
