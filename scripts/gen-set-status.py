#!/usr/bin/env python3
"""Regenerate docs/set-N-status.md from cards/sets/set-N-coverage.ron.

The coverage matrix is the machine-checked source of truth (enforced by
`lorcana-cli`); these docs are a human-readable projection of it. Re-run
after every encoding batch:

    python3 scripts/gen-set-status.py
"""

import re
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SETS = {
    1: "The First Chapter",
    2: "Rise of the Floodborn",
    3: "Into the Inklands",
    4: "Ursula's Return",
}

# Cards handed to the batch currently in flight, so the doc can name them
# even though their coverage status is still Pending.
IN_FLIGHT = {
    2: [
        "merlin-crab", "merlin-goat", "merlin-rabbit", "merlin-squirrel",
        "merlin-shapeshifter", "madam-mim-rival-of-merlin",
        "gruesome-and-grim", "mufasa-betrayed-leader", "mulan-reflecting",
        "cogsworth-talking-clock", "beast-selfless-protector",
        "queen-of-hearts-sensing-weakness", "dinner-bell",
        "donald-duck-not-again", "noi-orphaned-thief",
        "donald-duck-perfect-gentleman", "minnie-mouse-wide-eyed-diver",
        "judy-hopps-optimistic-officer", "cinderella-stouthearted",
    ],
}

ENTRY = re.compile(
    r'CoverageEntry\(\s*id:\s*"(?P<id>[^"]+)".*?'
    r'status:\s*(?P<status>Verified|Encoded|Pending).*?'
    r'interpretation:\s*(?P<interp>None|Some\(\s*"(?P<note>(?:[^"\\]|\\.)*)"\s*\)).*?'
    r'tests:\s*\[(?P<tests>[^\]]*)\]',
    re.S,
)


def parse(coverage_path):
    text = coverage_path.read_text()
    entries = []
    for m in ENTRY.finditer(text):
        tests = re.findall(r'"([^"]+)"', m.group("tests"))
        note = m.group("note")
        if note is not None:
            note = note.replace('\\"', '"')
        entries.append(
            {
                "id": m.group("id"),
                "status": m.group("status"),
                "interpretation": note,
                "tests": tests,
            }
        )
    return entries


def render(set_no, entries):
    name = SETS[set_no]
    by_status = {s: [e for e in entries if e["status"] == s] for s in ("Verified", "Encoded", "Pending")}
    in_flight = {e["id"] for e in by_status["Pending"]} & set(IN_FLIGHT.get(set_no, []))
    waiting = [e for e in by_status["Pending"] if e["id"] not in in_flight]

    lines = [
        f"# Set {set_no} — {name}: encoding status",
        "",
        f"Last updated: {date.today().isoformat()}.",
        "",
        "> Living document, regenerated after each encoding batch with",
        "> `python3 scripts/gen-set-status.py`. Source of truth is the",
        f"> machine-checked matrix `cards/sets/set-{set_no}-coverage.ron`;",
        "> this page is a projection of it, not an independent record.",
        "",
        "## Summary",
        "",
        "| Status | Meaning | Count |",
        "| --- | --- | --- |",
        f"| Verified | encoded and exercised by a behavior test | {len(by_status['Verified'])} |",
        f"| Encoded | typed abilities, no test yet | {len(by_status['Encoded'])} |",
        f"| Pending | `Unencoded` placeholder remains | {len(by_status['Pending'])} |",
        f"| Total | | {len(entries)} |",
        "",
    ]

    lines += ["## Done — verified", ""]
    if by_status["Verified"]:
        lines += ["| Card | Behavior test |", "| --- | --- |"]
        for e in by_status["Verified"]:
            test = f"`{e['tests'][0]}`" if e["tests"] else "—"
            lines.append(f"| `{e['id']}` | {test} |")
    else:
        lines += ["_None yet._"]
    lines += [""]

    lines += ["## Encoded, awaiting a behavior test", ""]
    if by_status["Encoded"]:
        lines += ["| Card |", "| --- |"]
        for e in by_status["Encoded"]:
            lines.append(f"| `{e['id']}` |")
    else:
        lines += ["_None — every encoded card is verified._"]
    lines += [""]

    if in_flight:
        lines += ["## In flight — current batch", ""]
        lines += ["Blocked on engine primitives that have since landed; being encoded now."]
        lines += ["", ", ".join(f"`{i}`" for i in sorted(in_flight)), ""]

    lines += ["## Still needed", ""]
    if waiting:
        lines += ["| Card | What it still needs |", "| --- | --- |"]
        for e in waiting:
            note = e["interpretation"] or "_not yet triaged in detail_"
            lines.append(f"| `{e['id']}` | {note} |")
    else:
        lines += ["_None — every card in the set is encoded._"]
    lines += [""]

    return "\n".join(lines)


def main():
    for set_no in SETS:
        coverage = ROOT / f"cards/sets/set-{set_no}-coverage.ron"
        entries = parse(coverage)
        if not entries:
            sys.exit(f"no entries parsed from {coverage}")
        out = ROOT / f"docs/set-{set_no}-status.md"
        out.write_text(render(set_no, entries))
        print(f"{out.name}: {len(entries)} entries")


if __name__ == "__main__":
    main()
