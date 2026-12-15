"""Generate the Set 1 (The First Chapter) card catalog from research data.

Writes `cards/*.ron` (one file per base gameplay definition, mechanics
only), the `cards/sets/set-1-printings.ron` printings file (one
`PrintingEntry` per physical printing, sorted by collector number), the
`cards/sets/set-1.ron` manifest, and the machine-checked
`cards/sets/set-1-coverage.ron` matrix. The committed RON files are the
source of truth afterwards; rerunning regenerates them and is useful for
auditing the derivation. Manual-encoding worklists are computed on demand
by `lorcana-cli triage` and `lorcana-cli gaps`, not committed as artifacts.

Sources:
- Lorcast Set 1 API (`--snapshot`): statistics, printings, display text.
- LorcanaJSON set data (`--abilities`): structured keyword instances with
  values, typed abilities, clarifications, and errata; also the triage
  worklist input. Both are research sources, not authorities — every
  non-vanilla card must still be reviewed against current official English
  card text (add-set-one-content task 5.2) before behavior encoding.

Keyword instances are the only mechanics the script emits: they are typed,
unambiguous data (the nine Set 1 keywords with their printed values).
Abilities, effects, and play options are never generated; they are encoded
and tested by hand in behavior-family batches.

Usage: scripts/generate-set-one-catalog.py [--snapshot PATH] [--abilities PATH]
"""
import argparse
import json
import re
import sys

sys.dont_write_bytecode = True
import urllib.request
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import set_one_templates as templates

API_URL = "https://api.lorcast.com/v0/sets/1/cards"
ABILITIES_URL = "https://lorcanajson.org/files/current/en/sets/setdata.1.json"
REPO_ROOT = Path(__file__).resolve().parent.parent
CARDS_DIR = REPO_ROOT / "cards"
EXPECTED_DEFINITIONS = 204
EXPECTED_PRINTINGS = 216

# Official capitalization per the card gallery and app data; the Lorcast
# research source lowercases "it's" (slug is unaffected).
NAME_OVERRIDES = {("If it's Not Baroque", None): "If It's Not Baroque"}

# Keyword name to typed RON template. `N` is replaced with the printed
# keyword value; unit keywords carry none. Set 1 Shift always targets a
# character of the same name, verified per card against the reminder text.
KEYWORD_TEMPLATES = {
    "Bodyguard": "Bodyguard",
    "Challenger": "Challenger({N})",
    "Evasive": "Evasive",
    "Reckless": "Reckless",
    "Rush": "Rush",
    "Shift": "Shift(cost: Ink(Fixed({N})), target_requirement: SameName)",
    "Singer": "Singer({N})",
    "Support": "Support",
    "Ward": "Ward",
}


def fetch_json(url: str) -> dict:
    with urllib.request.urlopen(url, timeout=30) as response:
        return json.loads(response.read().decode())


_LIGATURE_SPELLING = {
    "\u00c6": "ae",
    "\u00e6": "ae",
    "\u0132": "ij",
    "\u0133": "ij",
    "\u0152": "oe",
    "\u0153": "oe",
    "\u00df": "ss",
    "\u00de": "th",
    "\u00fe": "th",
}

# Latin-1 Supplement and Latin Extended-A base letters, mirroring the
# transliteration table in `slug_from_full_name` (schema.rs).
_BASE_LETTER_RANGES = [
    (0x00C0, 0x00C5, "a"), (0x00E0, 0x00E5, "a"), (0x0100, 0x0105, "a"),
    (0x00C7, 0x00C7, "c"), (0x00E7, 0x00E7, "c"), (0x0106, 0x010D, "c"),
    (0x00D0, 0x00D0, "d"), (0x00F0, 0x00F0, "d"), (0x010E, 0x0111, "d"),
    (0x00C8, 0x00CB, "e"), (0x00E8, 0x00EB, "e"), (0x0112, 0x011B, "e"),
    (0x011C, 0x0123, "g"),
    (0x0124, 0x0127, "h"),
    (0x00CC, 0x00CF, "i"), (0x00EC, 0x00EF, "i"), (0x0128, 0x0131, "i"),
    (0x0134, 0x0135, "j"),
    (0x0136, 0x0138, "k"),
    (0x0139, 0x0142, "l"),
    (0x00D1, 0x00D1, "n"), (0x00F1, 0x00F1, "n"), (0x0143, 0x014B, "n"),
    (0x00D2, 0x00D6, "o"), (0x00D8, 0x00D8, "o"), (0x00F2, 0x00F6, "o"),
    (0x00F8, 0x00F8, "o"), (0x014C, 0x0151, "o"),
    (0x0154, 0x0159, "r"),
    (0x015A, 0x0161, "s"), (0x017F, 0x017F, "s"),
    (0x0162, 0x0167, "t"),
    (0x00D9, 0x00DC, "u"), (0x00F9, 0x00FC, "u"), (0x0168, 0x0173, "u"),
    (0x0174, 0x0175, "w"),
    (0x00DD, 0x00DD, "y"), (0x00FD, 0x00FD, "y"), (0x00FF, 0x00FF, "y"),
    (0x0176, 0x0178, "y"),
    (0x0179, 0x017E, "z"),
]


def _base_letter(ch: str) -> str | None:
    code = ord(ch)
    for lo, hi, base in _BASE_LETTER_RANGES:
        if lo <= code <= hi:
            return base
    return None


def slug(full_name: str) -> str:
    """Mirror `slug_from_full_name` in crates/lorcana-core/src/schema.rs.

    Accented and ligature Latin letters map to their base spelling; an
    unmapped alphabetic character raises instead of being dropped, so a
    missing mapping can never silently change a definition ID.
    """
    out = []
    last_hyphen = False
    for ch in full_name:
        if ch in _LIGATURE_SPELLING:
            mapped = _LIGATURE_SPELLING[ch]
        elif "a" <= ch <= "z" or ch in "0123456789":
            mapped = ch
        elif "A" <= ch <= "Z":
            mapped = ch.lower()
        elif ch in ("'", "\u2019", "&"):
            continue
        elif ch in ("-", "\u2013", "\u2014"):
            mapped = "-"
        elif ch.isspace():
            mapped = "-"
        elif ch.isalpha():
            base = _base_letter(ch)
            if base is None:
                raise ValueError(f"no slug mapping for {ch!r} in {full_name!r}")
            mapped = base
        else:
            continue
        for part in mapped:
            if part == "-" and last_hyphen:
                continue
            last_hyphen = part == "-"
            out.append(part)
    return "".join(out).lstrip("-").rstrip("-")


def ron_str(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def ron_rarity(rarity: str) -> str:
    return {"Super_rare": "SuperRare"}.get(rarity, rarity)


def pad(collector_number: str) -> str:
    return collector_number.zfill(3)


def definition_file_body(
    card_id: str,
    name: str,
    ink: str,
    base: dict,
    kind: str,
    classifications_str: str,
    text_line: str,
    keywords_line: str,
    abilities_line: str,
) -> str:
    """One definition file: mechanics only. Printings live in the set's
    printings file and reference the definition by ID, so a reprint never
    rewrites this file."""
    return f"""CardFile(
    schema_version: 2,
    definition: CardDefinition(
        id: {ron_str(card_id)},
        name: CardName(name: {ron_str(name)}, also_named: []),
        inks: [{ink}],
        cost: {base["cost"]},
        inkable: {str(base["inkwell"]).lower()},
        kind: {kind},
        classifications: [{classifications_str}],
{text_line}{keywords_line}{abilities_line}    ),
)
"""


def printings_file_body(entries: list[tuple[str, str, str]]) -> str:
    """The set's printings file: one PrintingEntry per physical printing,
    sorted by collector number. The set number comes from the file's set
    manifest, so entries carry no set field."""
    rendered = ",\n".join(
        f"        PrintingEntry(definition: {ron_str(definition)}, "
        f'collector_number: "{number}", rarity: {rarity}, language: "en")'
        for definition, number, rarity in entries
    )
    return f"""PrintingsFile(
    schema_version: 2,
    printings: [
{rendered},
    ],
)
"""



def behavior_family(source: dict, text: str) -> str:
    """Broad behavior-family label for matrix triage, not a rules identity."""
    mechanics = "\n".join(
        [*(source.get("effects") or []), *((a.get("effect") or a.get("fullText") or "") for a in source.get("abilities") or [])]
    ).lower()
    labels = []
    for label, needles in [
        ("Damage", ["deal ", "damage to"]),
        ("Healing", ["remove up to", "remove 1 damage", "remove 2 damage", "remove 3 damage"]),
        ("Draw/discard", ["draw ", "discard"]),
        ("Banish", ["banish"]),
        ("Movement", ["return ", "move ", "put "] ),
        ("Stats", ["gets +", "gets -"]),
        ("Keyword grant", ["gains rush", "gains evasive", "gains reckless", "gains support", "gains ward", "gains bodyguard"]),
        ("Ready/exert", ["ready ", "exert "] ),
        ("Lore", ["lore"]),
    ]:
        if any(needle in mechanics for needle in needles) and label not in labels:
            labels.append(label)
    return " + ".join(labels) if labels else "Unclassified"

def mechanics_projection(card: dict) -> tuple:
    """The mechanics-relevant fields of a LorcanaJSON card, ignoring OCR
    line-wrap noise in fullText that differs between printings."""
    abilities = tuple(
        (
            ability.get("type"),
            ability.get("keyword"),
            ability.get("keywordValueNumber"),
            ability.get("name"),
            ability.get("effect"),
        )
        for ability in card.get("abilities") or []
    )
    return abilities, tuple(card.get("effects") or [])


def load_abilities(path: str | None) -> dict[str, dict]:
    """LorcanaJSON cards indexed by gameplay slug, base printing only."""
    payload = json.loads(Path(path).read_text()) if path else fetch_json(ABILITIES_URL)
    by_slug: dict[str, dict] = {}
    for card in payload["cards"]:
        if card["rarity"] == "Special":
            continue
        key = slug(card["fullName"])
        existing = by_slug.get(key)
        if existing is None:
            by_slug[key] = card
        else:
            # Base and Enchanted printings are one gameplay card; the
            # enchanted entry must not carry different mechanics.
            assert mechanics_projection(existing) == mechanics_projection(card), key
    return by_slug


def keyword_ron(card: dict) -> str:
    names = [a["keyword"] for a in card.get("abilities") or [] if a["type"] == "keyword"]
    listed = set(card.get("keywordAbilities") or [])
    assert listed == set(names), (card["fullName"], names, listed)
    instances = []
    for ability in card.get("abilities") or []:
        if ability["type"] != "keyword":
            continue
        template = KEYWORD_TEMPLATES[ability["keyword"]]
        if "{N}" in template:
            value = ability.get("keywordValueNumber")
            assert value is not None, (card["fullName"], ability)
            if ability["keyword"] == "Shift":
                # Set 1 Shift targets a character sharing the card's name.
                assert "named" in (ability.get("reminderText") or ""), card["fullName"]
            instances.append(template.replace("{N}", str(value)))
        else:
            instances.append(template)
    return ", ".join(instances)


def keyword_names(card: dict) -> list[str]:
    return [a["keyword"] for a in card.get("abilities") or [] if a["type"] == "keyword"]



def mechanics_fully_templated(card: dict) -> bool:
    """Whether every non-keyword mechanic in the research projection has a
    draftable encoding. Song static text is the sing play option, not a
    continuous ability."""
    for effect in card.get("effects") or []:
        if templates.draft_effect(effect) is None:
            return False
    for ability in card.get("abilities") or []:
        ability_type = ability["type"]
        if ability_type == "keyword":
            continue
        if ability_type == "static" and "sing this song" in (ability.get("effect") or ""):
            continue
        if ability_type == "triggered":
            text = ability.get("effect") or ability.get("fullText") or ""
            if not templates.draft_ability_clauses(text):
                return False
        elif ability_type == "activated":
            if templates.draft_activated(ability) is None:
                return False
        elif ability_type == "static":
            if templates.draft_static(ability) is None:
                return False
        else:
            return False
    return True

def has_non_keyword_mechanics(card: dict) -> bool:
    abilities = card.get("abilities") or []
    return bool(card.get("effects")) or any(a["type"] != "keyword" for a in abilities)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", help="Path to a cached lorcast set-1 JSON dump")
    parser.add_argument("--abilities", help="Path to a cached lorcanajson setdata.1.json")
    parser.add_argument(
        "--no-abilities",
        action="store_true",
        help="Skip keyword extraction and triage (statistics-only regeneration)",
    )
    args = parser.parse_args()

    templates.selftest()
    CARDS_DIR.mkdir(parents=True, exist_ok=True)

    data = fetch_json(API_URL) if args.snapshot is None else json.loads(Path(args.snapshot).read_text())
    assert len(data) == EXPECTED_PRINTINGS, f"expected {EXPECTED_PRINTINGS} printings, got {len(data)}"

    abilities_index = {} if args.no_abilities else load_abilities(args.abilities)

    groups: dict[tuple[str, str | None], list[dict]] = {}
    for entry in data:
        groups.setdefault((entry["name"], entry.get("version")), []).append(entry)
    assert len(groups) == EXPECTED_DEFINITIONS, f"expected {EXPECTED_DEFINITIONS} definitions, got {len(groups)}"

    kind_counts: Counter[str] = Counter()
    status_counts: Counter[str] = Counter()
    entries: list[str] = []
    printings_entries: list[tuple[str, str, str]] = []
    triage: list[str] = []
    draft_sections: list[str] = []
    draft_stats: Counter[str] = Counter()

    for (name, version), printings in sorted(groups.items()):
        name = NAME_OVERRIDES.get((name, version), name)
        base = printings[0]
        types = set(base["type"])
        if "Character" in types:
            assert version, name
            full_name = f"{name} \u2013 {version}"
            kind = (
                f"Character(version: {ron_str(version)}, strength: {base['strength']}, "
                f"willpower: {base['willpower']}, lore: {base['lore']})"
            )
            kind_counts["character"] += 1
        elif "Action" in types:
            song = "Song" in types
            full_name = name
            kind = f"Action(song: {str(song).lower()})"
            kind_counts["song" if song else "action"] += 1
        else:
            assert types == {"Item"}, types
            full_name = name
            kind = "Item"
            kind_counts["item"] += 1

        card_id = slug(full_name)
        assert card_id, full_name
        inks = [base["ink"]] if base.get("ink") else (base.get("inks") or [])
        assert len(inks) == 1, (name, inks)
        classifications = base.get("classifications") or []
        text = base.get("text") or ""

        source = abilities_index.get(card_id)
        if text.strip():
            assert source is not None, f"no LorcanaJSON entry for {card_id}"
            # The two research sources must agree on which keywords exist.
            lorcast_keywords = set(base.get("keywords") or [])
            assert lorcast_keywords == set(keyword_names(source)), card_id

        keywords_line = ""
        if source is not None and keyword_names(source):
            keywords_line = f"        keywords: [{keyword_ron(source)}],\n"

        # Schema version 2: songs are singable by kind and their reminder
        # text is generated, keyword reminders are generated, and printed
        # abilities start as named placeholders carrying their own text.
        # Only an action stores rules text on the definition.
        text_line = ""
        if kind.startswith("Action("):
            effect_lines = [line for line in text.split("\n") if not line.startswith("(A character with cost")]
            if any(line.strip() for line in effect_lines):
                text_line = f"        text: {ron_str(chr(10).join(effect_lines))},\n"
        abilities_line = ""
        placeholders = []
        for ability in (source or {}).get("abilities") or []:
            if ability["type"] == "keyword" or "sing this song" in (ability.get("effect") or ""):
                continue
            placeholders.append(
                f"            Unencoded(name: {ron_str(ability.get('name') or '')}, "
                f"kind: {ability['type'].capitalize()}, "
                f"text: {ron_str(ability.get('effect') or ability.get('fullText') or '')}),\n"
            )
        if placeholders and not kind.startswith("Action("):
            abilities_line = "        abilities: [\n" + "".join(placeholders) + "        ],\n"

        printings_sorted = sorted(printings, key=lambda p: int(p["collector_number"]))
        for p in printings_sorted:
            printings_entries.append(
                (card_id, pad(p["collector_number"]), ron_rarity(p["rarity"]))
            )
        classifications_str = ", ".join(ron_str(c) for c in classifications)

        body = definition_file_body(
            card_id,
            name,
            inks[0],
            base,
            kind,
            classifications_str,
            text_line,
            keywords_line,
            abilities_line,
        )
        card_path = CARDS_DIR / f"{card_id}.ron"
        if not card_path.exists():
            card_path.write_text(body)

        if not text.strip():
            family = "Vanilla"
        elif source is not None and not has_non_keyword_mechanics(source) and keyword_names(source):
            family = "Keywords: " + ", ".join(keyword_names(source))
        elif source is not None:
            family = behavior_family(source, text)
        else:
            family = "Unclassified"

        existing_text = card_path.read_text() if card_path.exists() else body
        has_encoded_mechanics = re.search(
            r"^        (?:abilities|effects): \[", existing_text, re.MULTILINE
        ) is not None
        if not text.strip():
            status = "Encoded"
        elif (has_encoded_mechanics and source is not None and mechanics_fully_templated(source)) or (
            source is not None and not has_non_keyword_mechanics(source)
        ):
            status = "Authored"
        else:
            status = "Pending"
        status_counts[status] += 1

        numbers = ", ".join(pad(p["collector_number"]) for p in printings_sorted)
        entries.append(
            "        CoverageEntry(\n"
            f"            id: {ron_str(card_id)},\n"
            f"            family: {ron_str(family)},\n"
            f"            status: {ron_str(status)},\n"
            f'            reference: {ron_str("TFC " + numbers)},\n'
            "            interpretation: None,\n"
            "            tests: [],\n"
            "        )"
        )

        if status != "Encoded" and source is not None:
            clauses = draft_clauses(source)
            triage.append(triage_section(card_id, full_name, status, source, clauses))
            if clauses:
                draft_stats["cards_with_drafts"] += 1
                draft_stats["clauses"] += len(clauses)
                draft_sections.append(draft_section(card_id, full_name, clauses))
            else:
                draft_stats["cards_without_drafts"] += 1
        elif status == "Encoded":
            draft_stats["vanilla"] += 1
        else:
            draft_stats["cards_without_drafts"] += 1

    cards_sets = CARDS_DIR / "sets"
    cards_sets.mkdir(parents=True, exist_ok=True)

    # Printings are one machine-owned file, ordered by collector number;
    # the set number joins from the manifest the file is named after.
    (cards_sets / "set-1-printings.ron").write_text(printings_file_body(printings_entries))

    manifest = """SetDef(
    schema_version: 2,
    number: 1,
    code: Some("tfc"),
    name: "The First Chapter",
    release_date: "2023-08-18",
    expected_gameplay_cards: Some(204),
)
"""
    (cards_sets / "set-1.ron").write_text(manifest)

    matrix = f"""// Set 1 card-coverage matrix. Machine-checked by
// crates/lorcana-cards/tests/set_one_catalog.rs: entry IDs must exactly match
// the configured card files, and every entry needs a behavior family, an
// official reference, and test locations before Set 1 completion. Data
// derived from the Lorcast Set 1 API and LorcanaJSON (official app data) as
// research sources (see scripts/generate-set-one-catalog.py); neither is
// authoritative, so every non-vanilla card needs official-text review
// (task 5.2) before its behavior batch. `status`: Encoded = mechanics data
// complete and covered; Authored = keyword data complete, behavior tests
// still outstanding; Pending = abilities or effects not yet encoded. The
// set_one_completeness_reports_outstanding_gaps test reports the remaining
// gaps and is enforced (un-ignored) at the Set 1 completion gate.
CoverageMatrix(
    entries: [
{',\n'.join(entries)},
    ],
)
"""
    (cards_sets / "set-1-coverage.ron").write_text(matrix)

    print("definitions:", len(groups), "kinds:", dict(kind_counts))
    print("printings:", len(printings_entries))
    print("statuses:", dict(status_counts))
    print("drafts:", dict(draft_stats))


def draft_clauses(source: dict) -> list[dict]:
    """Every templatable clause of one card: action effects, triggered
    abilities, and activated abilities whose costs use supported atoms."""
    clauses = []
    for effect in source.get("effects") or []:
        ron = templates.draft_effect(effect)
        if ron is not None:
            clauses.append({"text": effect, "target": "Effects", "ron": ron})
    for ability in source.get("abilities") or []:
        effect_text = ability.get("effect") or ability.get("fullText") or ""
        ron = None
        rendered = []
        if ability["type"] == "triggered":
            rendered = templates.draft_ability_clauses(effect_text)
        elif ability["type"] == "activated":
            activated = templates.draft_activated(ability)
            rendered = [activated] if activated is not None else []
        elif ability["type"] == "static":
            static = templates.draft_static(ability)
            rendered = [static] if static is not None else []
        for ron in rendered:
            ron = templates.with_ability_name(ron, ability.get("name"))
            clauses.append({"text": effect_text, "target": "Abilities", "ron": ron})
    return clauses


def draft_section(card_id: str, full_name: str, clauses: list[dict]) -> str:
    rendered = ",\n".join(
        "            DraftClause(\n"
        f"                text: {templates.ron(c['text'])},\n"
        f"                target: {c['target']},\n"
        f"                ron: {templates.ron(c['ron'])},\n"
        "            )"
        for c in clauses
    )
    return (
        "        CardDraft(\n"
        f"            id: {templates.ron(card_id)},\n"
        "            clauses: [\n"
        f"{rendered},\n"
        "            ],\n"
        "        )"
    )


def triage_section(card_id: str, full_name: str, status: str, source: dict, clauses: list[dict]) -> str:
    lines = [f"## {full_name}", "", f"- id: `{card_id}`", f"- status: {status}"]
    keywords = keyword_names(source)
    if keywords:
        lines.append(f"- keywords: {', '.join(keywords)} (authored)")
    for clause in clauses:
        lines.append(f"- draft ({clause['target']}): `{clause['ron']}`")
    for ability in source.get("abilities") or []:
        if ability["type"] == "keyword":
            continue
        label = ability.get("name") or ability["type"]
        body = ability.get("effect") or ability.get("fullText") or ""
        lines.append(f"- ability ({ability['type']}): {label} — {body}")
    if source.get("abilities") and source.get("effects"):
        lines.append("- note: character carries both abilities and effects")
    for effect in source.get("effects") or []:
        lines.append(f"- effect: {effect}")
    for clarification in source.get("clarifications") or []:
        lines.append(f"- official clarification: {clarification}")
    for erratum in source.get("errata") or []:
        lines.append(f"- errata history: {erratum}")
    lines.append("")
    return "\n".join(lines)


if __name__ == "__main__":
    main()
