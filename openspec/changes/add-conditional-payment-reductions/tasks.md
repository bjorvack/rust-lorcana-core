# Tasks

## 1. Vocabulary

- [ ] 1.1 Add the condition field to `CreatePaymentReduction`; the reduction applies only while the condition holds.

## 2. Verification

- [ ] 2.1 Machine tests: the reduction applies under the condition and expires when it stops holding; validation rejects unresolvable scopes.

## 3. Gate

- [ ] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green.
