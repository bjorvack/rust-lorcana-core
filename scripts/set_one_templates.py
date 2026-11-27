"""Wording-keyed draft templates for Set 1 card encoding.

Each template matches normalized mechanics wording and builds an
AST-shaped dict that renders to RON through the generic emitter. Templates
are set-agnostic: they never reference set data, so later sets reuse them
unchanged. A template that stops matching any card keeps its example
fixture in the schema-validation test.

Drafts are suggestions for human review. They never advance matrix status;
official-text verification (task 5.2) and behavior tests gate every card.

The dict shapes mirror the serde types in
crates/lorcana-core/src/expression/: `{"__variant": name, "__tuple": [x]}`
renders a tuple variant, `{"__unit": name}` a unit variant, plain dicts
render struct variants with named fields.
"""
import re

# --- RON emitter ---------------------------------------------------------


def ron(value) -> str:
    if isinstance(value, dict):
        if "__unit" in value:
            return value["__unit"]
        if "__some" in value:
            return f"Some({ron(value['__some'])})"
        if "__tuple" in value:
            inner = ", ".join(ron(item) for item in value["__tuple"])
            return f"{value['__variant']}({inner})"
        fields = ", ".join(f"{key}: {ron(item)}" for key, item in value.items() if key != "__variant")
        return f"{value['__variant']}({fields})"
    if isinstance(value, list):
        return "[" + ", ".join(ron(item) for item in value) + "]"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, str):
        escaped = (
            value.replace("\\", "\\\\")
            .replace('"', '\\"')
            .replace("\n", "\\n")
            .replace("\r", "\\r")
        )
        return f'"{escaped}"'
    raise TypeError(f"cannot render {value!r} to RON")


def unit(name: str) -> dict:
    return {"__unit": name}


def tuple_variant(name: str, *items) -> dict:
    return {"__variant": name, "__tuple": list(items)}


def fixed(n: int) -> dict:
    return tuple_variant("Fixed", n)


def quantity_exactly(n: int) -> dict:
    return tuple_variant("Exactly", n)


def quantity_up_to(n: int) -> dict:
    return tuple_variant("UpTo", n)


def select_card(zone: str, owner: str, kind: str, quantity: dict) -> dict:
    return {
        "__variant": "CardSelection",
        "query": {
            "__variant": "CardQuery",
            "zone": unit(zone),
            "owner": unit(owner),
            "card_type": unit(kind),
        },
        "quantity": quantity,
    }


def target_select(selection: dict) -> dict:
    return tuple_variant("Select", selection)


def bind_selection(bind: str, selection: dict) -> dict:
    return {"__variant": "Select", "selection": selection, "bind": bind}


def referenced_binding(name: str) -> dict:
    """ObjectTarget::Referenced(Binding(..)) for the damage-family ops."""
    return tuple_variant("Referenced", tuple_variant("Binding", name))


def object_binding(name: str) -> dict:
    """ObjectRef::Binding(..) for modifier and modifier-like targets."""
    return tuple_variant("Binding", name)


def seq(clauses: list) -> dict:
    """EffectExpr::Sequence wraps one Vec field, so the list is nested."""
    return {"__variant": "Sequence", "__tuple": [clauses]}


# --- Normalization -------------------------------------------------------


def normalize(text: str) -> str:
    """Canonical skeleton for pattern matching: strip reminder text, map
    symbols to words, unify whitespace and punctuation."""
    text = re.sub(r"\([^)]*\)", " ", text)
    replacements = {
        "\u27f3": "EXERT",  # exert symbol
        "\u2b21": "INK",  # ink symbol
        "\u25ca": "LORE",  # lore symbol
        "\u00a4": "STRENGTH",  # strength symbol
        "\u26c9": "WILLPOWER",  # willpower symbol
        "{E}": " EXERT ",
        "{I}": " INK ",
        "{L}": " LORE ",
        "{S}": " STRENGTH ",
        "{W}": " WILLPOWER ",
    }
    for symbol, word in replacements.items():
        text = text.replace(symbol, word)
    text = re.sub(r"\s+", " ", text).strip()
    return text.rstrip(".")


# --- Effect clause templates ---------------------------------------------


def _damage(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    selection = select_card("Play", owner, "Character", quantity_exactly(1))
    if m.group("state"):
        selection["query"]["state"] = {"__some": unit("Damaged")}
    return {
        "__variant": "DealDamage",
        "target": target_select(selection),
        "amount": tuple_variant("Exactly", fixed(int(m["n"]))),
    }


def _draw(m) -> dict:
    n = 1 if m["n"] in ("a", "an") else int(m["n"])
    return {"__variant": "Draw", "player": unit("You"), "count": fixed(n)}


def _gain_lore(m) -> dict:
    return {
        "__variant": "GainLore",
        "player": unit("You"),
        "amount": fixed(int(m["n"])),
    }


def _chosen_gains_keyword(m) -> dict:
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {
            "__variant": "GrantKeyword",
            "target": object_binding("chosen"),
            "keyword": unit(m["kw"]),
            "duration": unit("ThisTurn"),
        },
    ])


def _exert_all(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    selection = select_card("Play", owner, "Character", unit("AllMatching"))
    if m.group("state"):
        selection["query"]["state"] = {"__some": unit("Damaged")}
    return seq([
        bind_selection("exerted", selection),
        {"__variant": "Exert", "target": object_binding("exerted")},
    ])


def _draw_then_discard(m) -> dict:
    return seq([
        {"__variant": "Draw", "player": unit("You"), "count": fixed(int(m["n"]))},
        {
            "__variant": "Discard",
            "selection": select_card("Hand", "You", "Any", quantity_exactly(int(m["m"]))),
        },
    ])


def _each_player_hand_swap(m) -> dict:
    """A Whole New World's hand replacement, phased per player."""
    return {
        "__variant": "PhasedForEachPlayer",
        "players": unit("All"),
        "phases": [
            {
                "__variant": "Discard",
                "selection": select_card("Hand", "Iterated", "Any", unit("AllMatching")),
            },
            {
                "__variant": "Draw",
                "player": unit("Iterated"),
                "count": fixed(int(m["n"])),
            },
        ],
    }


def _return_from_discard(m) -> dict:
    kind = {"action": "Action", "character": "Character", "item": "Item"}[m["kind"]]
    selection = select_card("Discard", "You", kind, quantity_exactly(1))
    if m.group("name"):
        selection["query"]["name"] = {
            "__some": {
                "__variant": "NameFilter",
                "name": m["name"],
                "mode": unit("PrintedName"),
            }
        }
    return {
        "__variant": "MoveCards",
        "selection": selection,
        "destination": unit("Hand"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def _return_chosen_to_hand(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Play", "Any", "Character", quantity_exactly(1)),
        "destination": unit("Hand"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def _put_top_deck_into_inkwell(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Deck", "You", "Any", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def _put_chosen_into_inkwell(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    return {
        "__variant": "MoveCards",
        "selection": select_card("Play", owner, "Character", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def _ready_cant_quest(m) -> dict:
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {"__variant": "Ready", "target": object_binding("chosen")},
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("CanQuest"),
            "amount": {"__variant": "Resolved", "__tuple": [fixed(0)]},
            "operation": unit("Set"),
            "duration": unit("ThisTurn"),
        },
    ])


def _banish_chosen(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    return {
        "__variant": "Banish",
        "target": target_select(
            select_card("Play", owner, m["kind"].capitalize(), quantity_exactly(1))
        ),
    }


def _banish_all(m) -> dict:
    return {
        "__variant": "Banish",
        "target": target_select(
            select_card("Play", "Any", "Character", unit("AllMatching"))
        ),
    }


def _exert_chosen(m) -> dict:
    return seq([
        bind_selection(
            "chosen", select_card("Play", "Opponent", "Character", quantity_exactly(1))
        ),
        {"__variant": "Exert", "target": object_binding("chosen")},
    ])


def _chosen_gets(m) -> dict:
    sign = 1 if m["sign"] == "+" else -1
    characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[m["stat"]]
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit(characteristic),
            "amount": {
                "__variant": "Resolved",
                "__tuple": [fixed(sign * int(m["n"]))],
            },
            "operation": unit("Add" if sign > 0 else "Subtract"),
            "duration": unit("ThisTurn"),
        },
    ])


def _opponents_lose_lore(m) -> dict:
    return {
        "__variant": "LoseLore",
        "player": unit("Opponent"),
        "amount": fixed(int(m["n"])),
    }


def _remove_damage_chosen(m) -> dict:
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {
            "__variant": "RemoveDamage",
            "target": referenced_binding("chosen"),
            "amount": tuple_variant("UpTo", fixed(int(m["n"]))),
        },
    ])


def _remove_damage_each_of_yours(m) -> dict:
    return seq([
        bind_selection(
            "chosen",
            select_card("Play", "You", "Character", unit("AllMatching")),
        ),
        {
            "__variant": "RemoveDamage",
            "target": referenced_binding("chosen"),
            "amount": tuple_variant("UpTo", fixed(int(m["n"]))),
        },
    ])


def _damage_each(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    return {
        "__variant": "DealDamage",
        "target": target_select(
            select_card("Play", owner, "Character", unit("AllMatching"))
        ),
        "amount": tuple_variant("Exactly", fixed(int(m["n"]))),
    }


EFFECT_TEMPLATES = [
    (r"Deal (?P<n>\d+) damage to chosen (?P<opp>opposing )?(?P<state>damaged )?character", _damage),
    (r"Deal (?P<n>\d+) damage to each (?P<opp>opposing )?character", _damage_each),
    (r"Draw (?P<n>\d+|an?) cards?, then choose and discard (?P<m>\d+) cards", _draw_then_discard),
    (r"Draw (?P<n>\d+|an?) cards?", _draw),
    (r"(?:You )?gain (?P<n>\d+) lore", _gain_lore),
    (
        r"Chosen character gains (?P<kw>Rush|Evasive|Reckless|Ward|Bodyguard|Support) this turn",
        _chosen_gains_keyword,
    ),
    (
        r"Exert all (?P<opp>opposing )?(?P<state>damaged )?characters",
        _exert_all,
    ),
    (
        r"Each player discards their hand and draws (?P<n>\d+) cards",
        _each_player_hand_swap,
    ),
    (
        r"Return an? (?P<kind>action|character|item) card( named (?P<name>.+?))? from your discard to your hand",
        _return_from_discard,
    ),
    (r"Return chosen character to their player's hand", _return_chosen_to_hand),
    (
        r"Put the top card of your deck into your inkwell( facedown and exerted)?",
        _put_top_deck_into_inkwell,
    ),
    (
        r"Put chosen (?P<opp>opposing )?character into their player's inkwell( facedown and exerted)?",
        _put_chosen_into_inkwell,
    ),
    (r"Banish chosen (?P<opp>opposing )?(?P<kind>character|item)", _banish_chosen),
    (r"Banish all characters", _banish_all),
    (r"Exert chosen opposing character", _exert_chosen),
    (
        r"Chosen character gets (?P<sign>[+-])(?P<n>\d+) "
        r"(?P<stat>STRENGTH|WILLPOWER|LORE) this turn",
        _chosen_gets,
    ),
    (r"Each opponent loses (?P<n>\d+) lore", _opponents_lose_lore),
    (r"Remove up to (?P<n>\d+) damage from chosen character", _remove_damage_chosen),
    (
        r"Remove up to (?P<n>\d+) damage from each of your characters",
        _remove_damage_each_of_yours,
    ),
    (
        r"Ready chosen character\. They can't quest for the rest of this turn",
        _ready_cant_quest,
    ),
]

# Wording that is a real ability but has no primitive yet. Surfacing these
# keeps the primitive-gap inventory honest instead of mixing them with
# unmatched text.
KNOWN_GAPS = [
    "activated self-exert costs (no source-referencing cost selection)",
    "opponent-chooses discards (no iterated-player chooser)",
    "song play options with singer cost constraints",
    "playing cards from effects (no play-card effect primitive)",
    "cost-bounded card filters (no cost comparison in card queries)",
    "banish and challenge triggers (no trigger variants)",
    "whenever-you-play-a-kind triggers (no trigger variants)",
    "cost-reduction effects (no payment-modifier effect primitive)",
]

def _effect_dict(text: str) -> tuple[dict | None, list[str]]:
    """Draft one effect text. Returns (clause dict, unmatched sentences);
    the dict is None when nothing matched."""
    normalized = normalize(text)
    if not normalized:
        return None, []
    for pattern, builder in EFFECT_TEMPLATES:
        match = re.fullmatch(pattern, normalized, re.IGNORECASE)
        if match:
            return builder(match), []
    sentences = [s.strip() for s in normalized.split(". ") if s.strip()]
    if len(sentences) <= 1:
        return None, sentences
    clauses = []
    unmatched = []
    for sentence in sentences:
        clause = _effect_dict(sentence)[0]
        if clause is None:
            unmatched.append(sentence)
        else:
            clauses.append(clause)
    if clauses and not unmatched:
        return seq(clauses), []
    return None, unmatched


def draft_effect(text: str) -> str | None:
    """Draft one action-effect clause; None when no template matches."""
    clause, unmatched = _effect_dict(text)
    if clause is None or unmatched:
        return None
    return ron(clause)


TRIGGER_PREFIXES = [
    (r"When you play this character, ", unit("ThisCardPlayed")),
    (r"Whenever this character quests, ", {"__variant": "CharacterQuested", "card": {"__some": unit("Source")}}),
]


def draft_ability(text: str) -> str | None:
    """Draft one triggered-ability clause; None when no template matches."""
    normalized = normalize(text)
    for prefix, trigger in TRIGGER_PREFIXES:
        match = re.match(prefix + r"(?P<rest>.+)", normalized, re.IGNORECASE | re.DOTALL)
        if not match:
            continue
        rest = match["rest"]
        optional = re.match(r"you may (?P<effect>.+)", rest, re.IGNORECASE | re.DOTALL)
        effect_text = optional["effect"] if optional else rest
        clause, unmatched = _effect_dict(effect_text)
        if clause is None or unmatched:
            continue
        if optional:
            clause = {
                "__variant": "Optional",
                "effect": clause,
                "bind_outcome": unit("None"),
            }
        ability = {
            "__variant": "Triggered",
            "__tuple": [
                {
                    "__variant": "TriggeredAbility",
                    "trigger": trigger,
                    "effect": clause,
                }
            ],
        }
        return ron(ability)
    return None


# One example per template so a pattern that stops matching any real card
# stays tested; the generator runs this on every regeneration.
TEMPLATE_EXAMPLES = [
    ("Deal 2 damage to chosen character.", "effect"),
    ("Deal 3 damage to chosen opposing character.", "effect"),
    ("Deal 2 damage to chosen damaged character.", "effect"),
    ("Deal 2 damage to each opposing character.", "effect"),
    ("Draw 2 cards.", "effect"),
    ("Draw a card.", "effect"),
    ("Gain 1 lore.", "effect"),
    ("You gain 2 lore.", "effect"),
    ("Chosen character gains Rush this turn.", "effect"),
    ("Exert all characters.", "effect"),
    ("Exert all opposing damaged characters.", "effect"),
    ("Draw 2 cards, then choose and discard 2 cards.", "effect"),
    ("Each player discards their hand and draws 7 cards.", "effect"),
    ("Banish chosen character.", "effect"),
    ("Banish chosen opposing character.", "effect"),
    ("Banish chosen item.", "effect"),
    ("Banish all characters.", "effect"),
    ("Exert chosen opposing character.", "effect"),
    ("Chosen character gets +2 {S} this turn.", "effect"),
    ("Chosen character gets -3 {W} this turn.", "effect"),
    ("Each opponent loses 1 lore.", "effect"),
    ("Remove up to 2 damage from chosen character.", "effect"),
    ("Remove up to 3 damage from each of your characters.", "effect"),
    ("Return an action card from your discard to your hand.", "effect"),
    ("Return a character card from your discard to your hand.", "effect"),
    ("Return an item card from your discard to your hand.", "effect"),
    ("Return chosen character to their player's hand.", "effect"),
    ("Put the top card of your deck into your inkwell facedown and exerted.", "effect"),
    ("Put chosen character into their player's inkwell facedown and exerted.", "effect"),
    (
        "Put chosen opposing character into their player's inkwell facedown and exerted.",
        "effect",
    ),
    ("Return an action card named Fire the Cannons! from your discard to your hand.", "effect"),
    ("Ready chosen character. They can't quest for the rest of this turn.", "effect"),
    ("When you play this character, each opponent loses 1 lore.", "ability"),
    (
        "When you play this character, you may banish chosen character.",
        "ability",
    ),
    ("Whenever this character quests, draw 1 card.", "ability"),
]


def selftest() -> None:
    """Every template must match its example and render RON."""
    for text, kind in TEMPLATE_EXAMPLES:
        drafted = draft_effect(text) if kind == "effect" else draft_ability(text)
        assert drafted is not None, f"template example stopped matching: {text!r}"
        assert "None()" not in drafted, f"rendered a broken unit in {drafted!r}"
