# Tasks

## 1. Evidence synthesis

- [x] 1.1 Synthesize one evidence body per scenario, keyed `scenario::<card-id>`, quoting only the card under test.
- [x] 1.2 Reject duplicate scenario keys and empty expectation lists during synthesis.

## 2. Reporting

- [x] 2.1 Wire scenario evidence into the CLI gap report and the catalog status checks.
- [x] 2.2 Exclude `set-N-behavior.ron` files from set-manifest scans; regenerate the status pages.

## 3. Gate

- [x] 3.1 `scripts/docker-run.sh ./scripts/check.sh` green (fmt, clippy `-D warnings`, tests, strict openspec validate, vocab check, doc build).
