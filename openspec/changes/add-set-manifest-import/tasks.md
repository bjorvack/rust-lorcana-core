# Tasks

## 1. Derivation

- [ ] 1.1 Derive the manifest from snapshot metadata (number, official name, release date) and write it on `--write`; existing manifests are reported, never modified.
- [ ] 1.2 `code: None` by default; the `SET<N>` matrix fallback label stays.

## 2. Reporting

- [ ] 2.1 The dry run reports a missing manifest as a finding.

## 3. Verification

- [ ] 3.1 Tests: writing a set yields a loadable catalog (no `MissingPrinting`/`UnknownSetReference`), re-runs never rewrite the manifest; `scripts/docker-run.sh ./scripts/check.sh` green.
