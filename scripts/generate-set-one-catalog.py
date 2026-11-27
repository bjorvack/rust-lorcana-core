"""Generate the Set 1 (The First Chapter) card catalog from the Lorcast API.

Writes `cards/*.ron` (one file per base gameplay definition, printings
included), the `cards/sets/set-1.ron` manifest, and the
`cards/sets/set-1-coverage.ron` matrix. The committed RON files are the
source of truth afterwards; rerunning regenerates them and is useful for
auditing the derivation. Mechanics (keywords, abilities, effects, play
options) are intentionally not generated: they are encoded and tested in
behavior-family batches. Lorcast is the research source, not the authority —
every non-vanilla card must still be reviewed against current official
English card text (add-set-one-content task 5.2) before behavior encoding.

Usage: scripts/generate-set-one-catalog.py [--snapshot PATH]
"""
import argparse
import json
import os
import urllib.request
from collections import Counter
from pathlib import Path

API_URL = "https://api.lorcast.com/v0/sets/1/cards"
REPO_ROOT = Path(__file__).resolve().parent.parent
CARDS_DIR = REPO_ROOT / "cards"
EXPECTED_DEFINITIONS = 204
EXPECTED_PRINTINGS = 216


def load_snapshot(snapshot: str | None) -> list[dict]:
    if snapshot:
        return json.loads(Path(snapshot).read_text())
    with urllib.request.urlopen(API_URL, timeout=30) as response:
        return json.loads(response.read().decode())


def slug(full_name: str) -> str:
    """Mirror `slug_from_full_name` in crates/lorcana-core/src/schema.rs."""
    out = []
    last_hyphen = False
    for ch in full_name:
        if "a" <= ch <= "z" or ch in "0123456789":
            mapped = ch
        elif "A" <= ch <= "Z":
            mapped = ch.lower()
        elif ch in ("'", "\u2019", "&"):
            continue
        elif ch in ("-", "\u2013", "\u2014"):
            mapped = "-"
        elif ch.isspace():
            mapped = "-"
        else:
            continue
        if mapped == "-" and last_hyphen:
            continue
        last_hyphen = mapped == "-"
        out.append(mapped)
    return "".join(out).lstrip("-").rstrip("-")


def ron_str(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


def ron_rarity(rarity: str) -> str:
    return {"Super_rare": "SuperRare"}.get(rarity, rarity)


def pad(collector_number: str) -> str:
    return collector_number.zfill(3)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--snapshot", help="Path to a cached lorcast set-1 JSON dump")
    args = parser.parse_args()

    CARDS_DIR.mkdir(parents=True, exist_ok=True)

    data = load_snapshot(args.snapshot)
    assert len(data) == EXPECTED_PRINTINGS, f"expected {EXPECTED_PRINTINGS} printings, got {len(data)}"

    groups: dict[tuple[str, str | None], list[dict]] = {}
    for entry in data:
        groups.setdefault((entry["name"], entry.get("version")), []).append(entry)
    assert len(groups) == EXPECTED_DEFINITIONS, f"expected {EXPECTED_DEFINITIONS} definitions, got {len(groups)}"

    kind_counts: Counter[str] = Counter()
    entries: list[str] = []

    for (name, version), printings in sorted(groups.items()):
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

        printings_sorted = sorted(printings, key=lambda p: int(p["collector_number"]))
        printing_lines = ",\n".join(
            f'        Printing(set: 1, collector_number: "{pad(p["collector_number"])}", '
            f'rarity: {ron_rarity(p["rarity"])}, language: "en")'
            for p in printings_sorted
        )
        classifications_str = ", ".join(ron_str(c) for c in classifications)

        body = f"""CardFile(
    schema_version: 1,
    definition: CardDefinition(
        id: {ron_str(card_id)},
        name: CardName(name: {ron_str(name)}, also_named: []),
        inks: [{inks[0]}],
        cost: {base["cost"]},
        inkable: {str(base["inkwell"]).lower()},
        kind: {kind},
        classifications: [{classifications_str}],
        text: {ron_str(text)},
    ),
    printings: [
{printing_lines},
    ],
)
"""
        (CARDS_DIR / f"{card_id}.ron").write_text(body)

        keywords = base.get("keywords") or []
        family = (
            "Vanilla"
            if not text.strip()
            else ("Keywords: " + ", ".join(keywords) if keywords else "Unclassified")
        )
        status = "Encoded" if not text.strip() else "Pending"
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

    cards_sets = CARDS_DIR / "sets"
    cards_sets.mkdir(parents=True, exist_ok=True)

    manifest = """SetDef(
    schema_version: 1,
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
// derived from the Lorcast Set 1 API as the research source (see
// scripts/generate-set-one-catalog.py); Lorcast is not authoritative, so
// every non-vanilla card needs official-text review (task 5.2) before its
// behavior batch. `status`: Encoded = mechanics data complete and covered,
// Pending = text present but mechanics not yet encoded. The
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
    print("vanilla:", sum(1 for e in entries if '"Vanilla"' in e))
    print("keyword cards:", sum(1 for e in entries if '"Keywords:' in e))
    print("unclassified:", sum(1 for e in entries if '"Unclassified"' in e))


if __name__ == "__main__":
    main()
