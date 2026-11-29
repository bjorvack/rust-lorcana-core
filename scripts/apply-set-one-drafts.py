"""Apply reviewed high-confidence clauses from `set-1-drafts.ron` to card files.

The draft catalog is generated data. This script is deliberately conservative:
it appends only draft clauses that are not already present, creates missing
mechanics fields when needed, and leaves hand-written clauses untouched.
"""
import argparse
import json
import re
import sys

sys.dont_write_bytecode = True
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
DRAFTS = REPO_ROOT / "cards" / "sets" / "set-1-drafts.ron"
CARDS = REPO_ROOT / "cards"

CARD_RE = re.compile(
    r'CardDraft\(\n\s+id: "([^"]+)",\n\s+clauses: \[\n(.*?)\n\s+\],\n\s+\)',
    re.S,
)
CLAUSE_RE = re.compile(
    r'DraftClause\(\n\s+text: "(?:\\.|[^"])*",\n\s+target: (\w+),\n\s+ron: "((?:\\.|[^"])*)",',
    re.S,
)


def decode_ron_string(escaped: str) -> str:
    return json.loads('"' + escaped + '"')


def load_drafts() -> dict[str, dict[str, list[str]]]:
    text = DRAFTS.read_text()
    cards: dict[str, dict[str, list[str]]] = {}
    for card_id, body in CARD_RE.findall(text):
        grouped = {"Effects": [], "Abilities": []}
        for target, escaped in CLAUSE_RE.findall(body):
            grouped[target].append(decode_ron_string(escaped))
        cards[card_id] = grouped
    return cards


def indent_clause(clause: str) -> str:
    lines = clause.splitlines()
    return "\n".join("            " + line for line in lines) + ","


def field_block(field: str, clauses: list[str]) -> str:
    rendered = "\n".join(indent_clause(clause) for clause in clauses)
    return f"        {field}: [\n{rendered}\n        ],\n"


def compact_clause(clause: str) -> str:
    return re.sub(r"\s+", "", clause)


def missing_clauses(existing_body: str, clauses: list[str]) -> list[str]:
    existing = compact_clause(existing_body)
    return [clause for clause in clauses if compact_clause(clause) not in existing]


def merge_field(text: str, field: str, clauses: list[str]) -> tuple[str, bool]:
    if not clauses:
        return text, False

    empty = f"        {field}: [],\n"
    if empty in text:
        return text.replace(empty, field_block(field, clauses), 1), True

    block = re.search(
        rf"(?ms)^        {field}: \[\n(?P<body>.*?)^        \],\n",
        text,
    )
    if block:
        additions = missing_clauses(block.group("body"), clauses)
        if not additions:
            return text, False
        insertion = "".join(indent_clause(clause) + "\n" for clause in additions)
        insert_at = block.end("body")
        return text[:insert_at] + insertion + text[insert_at:], True

    definition_end = text.index("\n    ),\n    printings:")
    definition = text[:definition_end + 1]
    insertion = field_block(field, clauses)
    marker_match = None
    for pattern in (r"^        keywords: .*\n", r"^        text: .*\n"):
        matches = list(re.finditer(pattern, definition, re.M))
        if matches:
            marker_match = matches[-1]
            break
    if marker_match is None:
        raise ValueError(f"no insertion point for {field}")
    position = marker_match.end()
    return text[:position] + insertion + text[position:], True


def apply_card(path: Path, grouped: dict[str, list[str]]) -> bool:
    text = path.read_text()
    changed = False
    # Abilities precede effects in the schema, so merge abilities first.
    for field, key in (("abilities", "Abilities"), ("effects", "Effects")):
        text, field_changed = merge_field(text, field, grouped[key])
        changed = changed or field_changed
    if changed:
        path.write_text(text)
    return changed


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="report without writing")
    args = parser.parse_args()

    drafts = load_drafts()
    changed = []
    skipped = []
    for card_id, grouped in sorted(drafts.items()):
        path = CARDS / f"{card_id}.ron"
        if not path.exists():
            skipped.append((card_id, "missing card file"))
            continue
        original = path.read_text()
        if apply_card(path, grouped):
            changed.append(card_id)
            if args.check:
                path.write_text(original)
        else:
            skipped.append((card_id, "draft clauses already present or no clauses"))

    print(f"applied: {len(changed)}")
    for card_id in changed:
        print(f"  {card_id}")
    if skipped:
        print(f"skipped: {len(skipped)}")
        for card_id, reason in skipped:
            print(f"  {card_id}: {reason}")


if __name__ == "__main__":
    main()
