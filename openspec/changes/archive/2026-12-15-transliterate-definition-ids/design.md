# Design

## Context

Set 1 has one affected name, "Te Kā". Curly apostrophes in names such as "Ariel’s Grotto" are already dropped on purpose and are not letters. Definition IDs are stable identity (`docs/card-schema.md`), and nothing outside this repository depends on them yet, so renaming now is cheap. After later sets ship, a rename would need a migration.

## Goals / Non-Goals

**Goals:**
- Readable IDs that keep every letter of the printed name.
- No silent loss: an unmapped letter is an error, not a dropped character.

**Non-Goals:**
- General Unicode transliteration of non-Latin scripts. Official English card names use Latin letters; a non-Latin letter is a loud error until a set needs it.
- Changing how apostrophes, `&`, punctuation or separators are handled.

## Decisions

1. **Explicit mapping table, no new dependency.** A `match` over Latin-1 Supplement and Latin Extended-A letters maps each to its base letter or ligature (`ā á à â ä ã å` → `a`, `æ` → `ae`, `ß` → `ss`, `ø` → `o`, `ł` → `l`, and so on; uppercase forms lowercased). Alternative: `unicode-normalization` with NFKD plus stripping combining marks. Rejected because it adds a dependency (rust-guidelines asks for minimal dependencies) and still can't handle `ø`, `ł`, `æ` or `ß`, which have no decomposition.
2. **Unmapped letters fail.** `slug_from_full_name` returns an error for an alphabetic character outside ASCII and the table, and `CardDefinitionId::from_full_name` reports it as `InvalidDefinitionId` with the character. Non-alphabetic symbols (`!`, `.`, `?`, `’`) keep today's behaviour and are dropped. This follows design invariant 7.
3. **Display names are untouched.** `CardName.name` stays "Te Kā"; only the ID changes. Name matching (`PrintedName`, `AnyNameOf`) compares names, not IDs, so behaviour is unchanged.
4. **One-commit rename.** Rename the files with `git mv` and update every reference in the same commit. The existing filename-mismatch and ID-mismatch diagnostics then prove nothing was missed.

## Risks / Trade-offs

- Two names could transliterate to the same ID (for example "Kā" and "Ka"). The duplicate-definition-ID diagnostic already rejects that, and the collision would show up at import.
- The mapping table needs to grow when a set adds a new letter. The loud failure makes that a visible, one-line change.
