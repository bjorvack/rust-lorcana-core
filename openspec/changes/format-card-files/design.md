# Design

## Context

The CLI already uses `ron::ser::to_string_pretty` with `PrettyConfig::default()` for `show` output (`crates/lorcana-cli/src/main.rs:149`), but committed card files are compact. Comments in set files (`set-1-coverage.ron`) would be lost by a re-serialise round trip.

## Goals / Non-Goals

**Goals:**
- Deterministic, idempotent formatting; reformatting changes no loaded value.
- A CI check that fails on unformatted card files.

**Non-Goals:**
- Changing schema or data. Preserving hand-written comments in card files (cards carry none today; the formatter refuses files that contain comments rather than dropping them).

## Decisions

1. **Format by deserialise then serialise through the real types.** This guarantees valid output and reuses the schema. Alternative: a text-level RON formatter; rejected as a second grammar to maintain.
2. **Configure `PrettyConfig` explicitly** (depth limit, indent, no struct names suppressed) and pin it in one function used by `fmt`, `show` and the Python writers' follow-up pass.
3. **Equality gate.** `fmt` verifies the registry before and after is equal, and aborts otherwise.
4. **One-time mechanical commit.** The reformat is a separate commit so reviews of later changes stay readable.

5. **Test fixtures are excluded.** `crates/lorcana-cards/tests/fixtures/` holds intentionally malformed or invalid files (`parse-malformed.ron`, `parse-unknown-field.ron`, `invalid-*.ron`). `fmt` only walks `cards/`.

## Risks / Trade-offs

- Large one-time diff (205 files). Mitigated by the equality gate and a separate commit.
- `ron` output formatting may change between versions. The pinned config plus the `--check` gate makes upgrades a visible reformat.
