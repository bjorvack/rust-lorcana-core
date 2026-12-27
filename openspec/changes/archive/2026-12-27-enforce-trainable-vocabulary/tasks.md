# Tasks

## 1. Gate

- [x] 1.1 Implement `vocab --check` over the generated vocabulary; add it to CI and `scripts/check.sh`.

## 2. Seating

- [x] 2.1 Seat only fully encoded definitions in the trained-agent test; generate the NN catalog from the configured sets.

## 3. Gate

- [x] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
