# Proposal

## Why

Card files serialise whole abilities on single lines (Anna's ability is about 900 characters). Review diffs are unreadable, which let the Anna ownership error through, and any structural edit rewrites a whole line.

## What Changes

- Define one canonical pretty-printed RON layout for card files (one field per line, nested structs indented, short leaf values kept inline).
- Add a `lorcana-cli fmt` command that rewrites card files into that layout and a `--check` mode for CI.
- Reformat all card files and set manifests once, in a commit with no semantic change.
- Add the format check to `./scripts/check.sh`.

## Capabilities

### New Capabilities

### Modified Capabilities

## Impact

- All files under `cards/`; `crates/lorcana-cli/src/main.rs`, `scripts/check.sh`, `scripts/*.py` writers.
- `docs/testing.md` and `docs/set-01-scope.md` (formatting rule).
- Tracked in `.openspec.yaml` as `skip_specs`: no behavior contract changes, the loaded registry must be identical.
