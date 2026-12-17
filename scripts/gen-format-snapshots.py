#!/usr/bin/env python3
"""Generate normalized per-format legality snapshots from pinned Lorcast data.

Joins a set's pinned Lorcast card snapshot (research/sets/set-N/cards.json)
with that set's printings file (cards/sets/set-N-printings.ron) on collector
number, and writes one RON snapshot per format under fixtures/formats/. The
RON carries the SHA-256 of the canonical content, which
`lorcana_cards::legality::FormatSnapshot::load` verifies before use.

Usage:
    python3 scripts/gen-format-snapshots.py --set 1 [--fetched YYYY-MM-DD]

The canonical content hashed here must stay byte-identical to
`FormatSnapshot::canonical_content` in crates/lorcana-cards/src/legality.rs.
"""

import argparse
import datetime
import hashlib
import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

PRINTING_ENTRY = re.compile(r'definition:\s*"([^"]+)"[^}]*?collector_number:\s*"([^"]+)"')


def load_printings(set_number: int) -> list[tuple[str, str]]:
    """(definition id, collector number) pairs, in file order."""
    path = REPO / "cards" / "sets" / f"set-{set_number}-printings.ron"
    text = path.read_text(encoding="utf-8")
    pairs = []
    for chunk in text.split("PrintingEntry(")[1:]:
        match = PRINTING_ENTRY.search(chunk)
        if not match:
            sys.exit(f"{path}: printing entry without definition/collector_number pair")
        pairs.append((match.group(1), match.group(2)))
    if not pairs:
        sys.exit(f"{path}: no printing entries parsed")
    return pairs


def load_snapshot_legalities(set_number: int) -> dict[str, dict[str, str]]:
    path = REPO / "research" / "sets" / f"set-{set_number}" / "cards.json"
    cards = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(cards, list):
        sys.exit(f"{path}: expected a list of card entries")
    by_number = {}
    for card in cards:
        legalities = card.get("legalities")
        if not isinstance(legalities, dict):
            sys.exit(f"{path}: card {card.get('name')} has no legalities object")
        # Lorcast writes collector numbers unpadded; the printings files pad
        # to three digits. Join on the zero-stripped form.
        number = str(card["collector_number"]).lstrip("0") or "0"
        by_number[number] = legalities
    return by_number


def canonical_content(fmt: str, fetched: str, source: str, statuses: dict[str, str]) -> str:
    lines = [f"format={fmt}", f"fetched={fetched}", f"source={source}"]
    for definition in sorted(statuses):
        lines.append(f"{definition}={statuses[definition]}")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--set", type=int, required=True, help="set number")
    parser.add_argument(
        "--fetched",
        default=datetime.date.today().isoformat(),
        help="snapshot fetch date (YYYY-MM-DD)",
    )
    args = parser.parse_args()

    source = f"research/sets/set-{args.set}/cards.json"
    printings = load_printings(args.set)
    legalities = load_snapshot_legalities(args.set)

    unresolved = [
        number for _, number in printings if (number.lstrip("0") or "0") not in legalities
    ]
    if unresolved:
        sys.exit(f"snapshot has no entry for collector numbers: {sorted(set(unresolved))}")

    out_dir = REPO / "fixtures" / "formats"
    out_dir.mkdir(parents=True, exist_ok=True)
    for fmt in ("core", "infinity"):
        statuses = {}
        for definition, number in printings:
            status = legalities[number.lstrip("0") or "0"].get(fmt)
            if status not in ("legal", "not_legal", "banned"):
                sys.exit(f"{source}: unknown {fmt} legality {status!r} for collector number {number}")
            statuses[definition] = status

        content = canonical_content(fmt, args.fetched, source, statuses)
        digest = hashlib.sha256(content.encode("utf-8")).hexdigest()
        entries = "\n".join(
            f'        "{definition}": "{statuses[definition]}",' for definition in sorted(statuses)
        )
        ron = (
            "(\n"
            f'    format: "{fmt}",\n'
            f'    fetched: "{args.fetched}",\n'
            f'    source: "{source}",\n'
            f'    content_sha256: "{digest}",\n'
            "    statuses: {\n"
            f"{entries}\n"
            "    },\n"
            ")\n"
        )
        out_path = out_dir / f"{fmt}.ron"
        out_path.write_text(ron, encoding="utf-8")
        print(f"{out_path}: {len(statuses)} definitions, sha256 {digest}")


if __name__ == "__main__":
    main()
