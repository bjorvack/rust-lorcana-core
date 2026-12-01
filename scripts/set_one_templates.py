"""Wording-keyed draft templates for Set 1 card encoding.

Each template matches normalized mechanics wording and builds an
AST-shaped dict that renders to RON through the generic emitter. Templates
are set-agnostic: they never reference set data, so later sets reuse them
unchanged. A template that stops matching any card keeps its example
fixture in the schema-validation test.

Drafts are high-confidence typed encodings. `Authored` means the mechanics
data is present; official-text verification (task 5.2) and behavior tests
still gate `Encoded` completion.

The dict shapes mirror the serde types in
crates/lorcana-core/src/expression/: `{"__variant": name, "__tuple": [x]}`
renders a tuple variant, `{"__unit": name}` a unit variant, plain dicts
render struct variants with named fields.
"""
import re

# --- RON emitter ---------------------------------------------------------


# Named selectors (crates/lorcana-core/src/expression/values.rs): a query of
# exactly these three fields renders as the selector name, matching the
# canonical card-file layout.
NAMED_SELECTORS = {
    ("Play", "Any", "Character"): "AnyCharacter",
    ("Play", "You", "Character"): "YourCharacter",
    ("Play", "Opponent", "Character"): "OpposingCharacter",
    ("Hand", "You", "Any"): "YourHand",
    ("Deck", "You", "Any"): "YourDeck",
    ("Discard", "You", "Item"): "YourDiscardItems",
}


def named_selector(value: dict) -> str | None:
    if value.get("__variant") != "CardQuery" or set(value) != {"__variant", "zone", "owner", "card_type"}:
        return None
    fields = (value["zone"], value["owner"], value["card_type"])
    if not all(isinstance(field, dict) and "__unit" in field for field in fields):
        return None
    return NAMED_SELECTORS.get(tuple(field["__unit"] for field in fields))


def with_ability_name(rendered: str, name: str | None) -> str:
    """Adds the printed ability name, required by schema version 2, as the
    first field of a rendered triggered, activated, or static ability."""
    if not name:
        return rendered
    for opening in ("TriggeredAbility(", "ActivatedAbility(", "StaticAbility("):
        if opening in rendered:
            return rendered.replace(opening, f"{opening}name: Some({ron(name)}), ", 1)
    return rendered


def ron(value) -> str:
    if isinstance(value, dict):
        if (selector := named_selector(value)) is not None:
            return selector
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
    return text.rstrip(".").strip()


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


def _gain_lore_opponents_lose(m) -> dict:
    return seq([
        {
            "__variant": "GainLore",
            "player": unit("You"),
            "amount": fixed(int(m["gain"])),
        },
        {
            "__variant": "ForEachPlayer",
            "players": unit("AllOpponents"),
            "effect": {
                "__variant": "LoseLore",
                "player": unit("Iterated"),
                "amount": fixed(int(m["lose"])),
            },
        },
    ])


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


def selected_then_effect(selection: dict, effect: dict, bind: str = "chosen") -> dict:
    """The executable shape for “chosen …” effects: bind the choice first,
    then act on the binding. This keeps choice provenance explicit and avoids
    embedding one-off selections inside primitives that only act on objects."""
    return seq([bind_selection(bind, selection), effect])


def referenced_target_effect(variant: str, selection: dict, **fields) -> dict:
    target = referenced_binding("chosen")
    return selected_then_effect(selection, {"__variant": variant, "target": target, **fields})


def _exert_all(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    selection = select_card("Play", owner, "Character", unit("AllMatching"))
    if m.group("state"):
        selection["query"]["state"] = {"__some": unit("Damaged")}
    return seq([
        bind_selection("exerted", selection),
        {"__variant": "Exert", "target": object_binding("exerted")},
    ])


def _number(word) -> int:
    return 1 if word in ("a", "an") else int(word)


def _draw_then_discard(m) -> dict:
    return seq([
        {"__variant": "Draw", "player": unit("You"), "count": fixed(_number(m["n"]))},
        {
            "__variant": "Discard",
            "selection": select_card("Hand", "You", "Any", quantity_exactly(_number(m["m"]))),
        },
    ])


def _each_player_hand_swap(m) -> dict:
    """A Whole New World's hand replacement, phased per player."""
    discard = select_card("Hand", "Iterated", "Any", unit("AllMatching"))
    discard["chooser"] = tuple_variant("Specific", unit("Iterated"))
    return {
        "__variant": "PhasedForEachPlayer",
        "players": unit("All"),
        "phases": [
            {"__variant": "Discard", "selection": discard},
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


def _exert_or_banish_princess(m) -> dict:
    selection = select_card("Play", "Any", "Character", quantity_exactly(1))
    princess_in_chosen = object_query("Play", "Any", "Character")
    princess_in_chosen["classifications"] = some(["Princess"])
    princess_in_chosen["filter_group"] = some("chosen")
    return seq([
        bind_selection("chosen", selection),
        {
            "__variant": "If",
            "condition": card_exists(princess_in_chosen),
            "then_effect": {
                "__variant": "Banish",
                "target": referenced_binding("chosen"),
            },
            "else_effect": some({
                "__variant": "Exert",
                "target": object_binding("chosen"),
            }),
        },
    ])


def _banish_triggering_challenge_banisher(m) -> dict:
    return {
        "__variant": "Banish",
        "target": tuple_variant("Referenced", unit("TriggeringChallengeBanisher")),
    }


def _banish_chosen(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    return referenced_target_effect(
        "Banish",
        select_card("Play", owner, m["kind"].capitalize(), quantity_exactly(1)),
    )


def _banish_all(m) -> dict:
    return referenced_target_effect(
        "Banish",
        select_card("Play", "Any", "Character", unit("AllMatching")),
    )


def _exert_chosen(m) -> dict:
    return seq([
        bind_selection(
            "chosen", select_card("Play", "Opponent", "Character", quantity_exactly(1))
        ),
        {"__variant": "Exert", "target": object_binding("chosen")},
    ])


def _chosen_gets(m) -> dict:
    positive = m["sign"] == "+"
    owner = "Opponent" if m.groupdict().get("opp") else "Any"
    characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[m["stat"]]
    return seq([
        bind_selection("chosen", select_card("Play", owner, "Character", quantity_exactly(1))),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit(characteristic),
            "amount": {
                "__variant": "Resolved",
                "__tuple": [fixed(int(m["n"]))],
            },
            "operation": unit("Add" if positive else "Subtract"),
            "duration": unit("ThisTurn"),
        },
    ])


def _opponents_lose_lore(m) -> dict:
    return {
        "__variant": "ForEachPlayer",
        "players": unit("AllOpponents"),
        "effect": {
            "__variant": "LoseLore",
            "player": unit("Iterated"),
            "amount": fixed(int(m["n"])),
        },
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


def some(value) -> dict:
    return {"__some": value}


def specific_player(player: str) -> dict:
    return tuple_variant("Specific", unit(player))


def with_classification(selection: dict, classification: str) -> dict:
    selection["query"]["classifications"] = some([classification])
    return selection


def with_exclude_source(selection: dict) -> dict:
    selection["query"]["exclude"] = some(unit("Source"))
    return selection


def object_query(zone: str, owner: str, kind: str) -> dict:
    return {"__variant": "CardQuery", "zone": unit(zone), "owner": unit(owner), "card_type": unit(kind)}


def count_query(query: dict) -> dict:
    return tuple_variant("Count", tuple_variant("Query", query))


def value_comparison(left: dict, op: str, right: dict) -> dict:
    return {
        "__variant": "Predicate",
        "__tuple": [
            {
                "__variant": "ValueComparison",
                "left": left,
                "op": unit(op),
                "right": right,
            }
        ],
    }


def card_exists(query: dict) -> dict:
    return {"__variant": "Predicate", "__tuple": [tuple_variant("CardExists", query)]}


def _opponents_choose_discard(m) -> dict:
    selection = select_card("Hand", "Iterated", "Any", quantity_exactly(_number(m["n"])))
    selection["chooser"] = specific_player("Iterated")
    selection["visibility"] = unit("PrivateToChooser")
    return {
        "__variant": "ForEachPlayer",
        "players": unit("AllOpponents"),
        "effect": {"__variant": "Discard", "selection": selection},
    }


def _villain_conditional_strength(m) -> dict:
    villain_query = object_query("Play", "Any", "Character")
    villain_query["classifications"] = some(["Villain"])
    villain_query["filter_group"] = some("chosen")
    amount = {
        "__variant": "Conditional",
        "condition": card_exists(villain_query),
        "then_value": fixed(int(m["yes"])),
        "else_value": fixed(int(m["no"])),
    }
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("Strength"),
            "amount": {"__variant": "Resolved", "__tuple": [amount]},
            "operation": unit("Add"),
            "duration": unit("ThisTurn"),
        },
    ])


def _no_cards_in_hand_draw(m) -> dict:
    hand = object_query("Hand", "You", "Any")
    condition = value_comparison(count_query(hand), "Equal", fixed(0))
    return {
        "__variant": "If",
        "condition": condition,
        "then_effect": {"__variant": "Draw", "player": unit("You"), "count": fixed(1)},
        "else_effect": unit("None"),
    }


def _remove_damage_and_draw(m) -> dict:
    return seq([
        bind_selection("chosen", select_card("Play", "You", "Character", quantity_exactly(1))),
        {
            "__variant": "RemoveDamage",
            "target": referenced_binding("chosen"),
            "amount": tuple_variant("UpTo", fixed(int(m["n"]))),
            "bind": some("damage_removed"),
        },
        {
            "__variant": "Draw",
            "player": unit("You"),
            "count": {
                "__variant": "ActualOutcome",
                "effect": 1,
                "metric": unit("AmountRemoved"),
            },
        },
    ])


def _lose_lore_and_optional_draw(m) -> dict:
    return seq([
        {
            "__variant": "LoseLore",
            "player": unit("Opponent"),
            "amount": fixed(int(m["n"])),
            "bind": some("lore_lost"),
        },
        {
            "__variant": "Optional",
            "effect": {
                "__variant": "Draw",
                "player": unit("You"),
                "count": tuple_variant("BoundValue", "lore_lost"),
            },
            "bind_outcome": unit("None"),
        },
    ])


def _opponents_lose_lore_and_optional_draw(m) -> dict:
    return seq([
        {
            "__variant": "ForEachPlayer",
            "players": unit("AllOpponents"),
            "effect": {
                "__variant": "LoseLore",
                "player": unit("Iterated"),
                "amount": fixed(int(m["n"])),
            },
            "per_player_bind": some("lore_lost"),
        },
        {
            "__variant": "Optional",
            "effect": {
                "__variant": "Draw",
                "player": unit("You"),
                # Per-player scalar groups contribute their bound scalar;
                # the projection is unused for those scalar contributions.
                "count": {
                    "__variant": "Sum",
                    "projection": unit("Cost"),
                    "group": tuple_variant("Binding", "lore_lost"),
                },
            },
            "bind_outcome": unit("None"),
        },
    ])


def _ready_this_character(m) -> dict:
    return {"__variant": "Ready", "target": unit("Source")}


def _pay_ink_to_draw(m) -> dict:
    return {
        "__variant": "PayThen",
        "cost": tuple_variant("Ink", fixed(int(m["n"]))),
        "effect": {"__variant": "Draw", "player": unit("You"), "count": fixed(1)},
    }


def _ready_classification_cant_quest(m) -> dict:
    selection = select_card("Play", "You", "Character", unit("AllMatching"))
    if m.group("class"):
        with_classification(selection, m["class"].strip())
    with_exclude_source(selection)
    return seq([
        bind_selection("chosen", selection),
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


def _remove_damage_classification(m) -> dict:
    selection = select_card("Play", "You", "Character", unit("AllMatching"))
    if m.group("class"):
        with_classification(selection, m["class"].strip())
    return referenced_target_effect(
        "RemoveDamage",
        selection,
        amount=tuple_variant("UpTo", fixed(int(m["n"]))),
    )


def _remove_damage_chosen_classification(m) -> dict:
    selection = select_card("Play", "Any", "Character", quantity_exactly(1))
    with_classification(selection, m["class"])
    return referenced_target_effect(
        "RemoveDamage",
        selection,
        amount=tuple_variant("UpTo", fixed(int(m["n"]))),
    )


def _banish_chosen_classification(m) -> dict:
    selection = select_card("Play", "Any", "Character", quantity_exactly(1))
    with_classification(selection, m["class"])
    return referenced_target_effect("Banish", selection)


def _aladdin_conditional_strength(m) -> dict:
    named_query = object_query("Play", "Any", "Character")
    named_query["name"] = some({
        "__variant": "NameFilter",
        "name": "Aladdin",
        "mode": unit("AnyName"),
    })
    named_query["filter_group"] = some("chosen")
    amount = {
        "__variant": "Conditional",
        "condition": card_exists(named_query),
        "then_value": fixed(int(m["yes"])),
        "else_value": fixed(int(m["no"])),
    }
    return seq([
        bind_selection("chosen", select_card("Play", "Any", "Character", quantity_exactly(1))),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("Strength"),
            "amount": {"__variant": "Resolved", "__tuple": [amount]},
            "operation": unit("Add"),
            "duration": unit("ThisTurn"),
        },
    ])


def _put_hand_card_into_inkwell(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Hand", "You", "Any", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def activated_cost(costs: list[str] | None) -> dict | None:
    parts = []
    for cost in costs or []:
        if cost == "\u27f3":
            parts.append(unit("ExertSource"))
        elif cost == "Banish this item":
            parts.append(unit("BanishSource"))
        elif m := re.fullmatch(r"(\d+) \u2b21", cost):
            parts.append(tuple_variant("Ink", fixed(int(m.group(1)))))
        else:
            return None
    if not parts:
        return None
    if len(parts) == 1:
        return parts[0]
    return {"__variant": "All", "__tuple": [parts]}


def ability_id(name: str) -> str:
    slug = re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")
    return slug or "activated_ability"


def draft_activated(ability: dict) -> str | None:
    cost = activated_cost(ability.get("costs"))
    effect, unmatched = _effect_dict(ability.get("effect") or "")
    if cost is None or effect is None or unmatched:
        return None
    value = {
        "__variant": "Activated",
        "__tuple": [
            {
                "__variant": "ActivatedAbility",
                "id": ability_id(ability.get("name") or "activated_ability"),
                "cost": cost,
                "effect": effect,
            }
        ],
    }
    return ron(value)


def _other_classification_gets(m) -> dict:
    query = object_query("Play", "You", "Character")
    query["classifications"] = some([m["class"].strip()])
    query["exclude"] = some(unit("Source"))
    characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[m["stat"]]
    return {
        "__variant": "Static",
        "__tuple": [
            {
                "__variant": "StaticAbility",
                "duration": unit("IndefiniteWhileSourceInPlay"),
                "modifier": {
                    "__variant": "Characteristic",
                    "target": tuple_variant("Query", query),
                    "characteristic": unit(characteristic),
                    "operation": unit("Add"),
                    "amount": fixed(int(m["n"])),
                },
            }
        ],
    }


def static_ability(modifier: dict, condition: dict | None = None) -> dict:
    ability = {
        "__variant": "StaticAbility",
        "duration": unit("IndefiniteWhileSourceInPlay"),
        "modifier": modifier,
    }
    if condition is not None:
        ability["condition"] = some(condition)
    return {"__variant": "Static", "__tuple": [ability]}


def source_static_modifier(characteristic: str, amount: dict, condition: dict | None = None) -> dict:
    return static_ability(
        {
            "__variant": "Characteristic",
            "target": unit("Source"),
            "characteristic": unit(characteristic),
            "operation": unit("Add"),
            "amount": amount,
        },
        condition,
    )


def static_keyword_grant(target: dict, keyword: dict, condition: dict | None = None) -> dict:
    return static_ability(
        {"__variant": "GrantKeyword", "target": target, "keyword": keyword},
        condition,
    )


def static_prevention(target: dict, permission: str, condition: dict | None = None) -> dict:
    return static_ability(
        {"__variant": "Prevent", "target": target, "permission": unit(permission)},
        condition,
    )


def static_payment_reduction(target: dict, amount: dict, condition: dict | None = None) -> dict:
    return static_ability(
        {"__variant": "PaymentReduction", "target": target, "amount": amount},
        condition,
    )


def named_character_query(name: str, zone: str = "Play") -> dict:
    query = object_query(zone, "You", "Character")
    query["name"] = some(name_filter(name))
    return query


def keyword_instance(word: str, value: int | None = None) -> dict:
    key = word.lower()
    if key == "challenger":
        return tuple_variant("Challenger", int(value or 1))
    names = {
        "bodyguard": "Bodyguard",
        "evasive": "Evasive",
        "reckless": "Reckless",
        "rush": "Rush",
        "support": "Support",
        "ward": "Ward",
    }
    return unit(names[key])


def name_filter(name: str) -> dict:
    return {
        "__variant": "NameFilter",
        "name": name,
        "mode": unit("PrintedName"),
    }


def source_state(state: str) -> dict:
    return {"__variant": "Predicate", "__tuple": [tuple_variant("SourceState", unit(state))]}


def classification_count_query(classification: str, zone: str = "Play", exclude_source: bool = False) -> dict:
    query = object_query(zone, "You", "Character")
    query["classifications"] = some([classification])
    if exclude_source:
        query["exclude"] = some(unit("Source"))
    return query


def draft_static(ability: dict) -> str | None:
    normalized = normalize(ability.get("effect") or ability.get("fullText") or "")
    match = re.fullmatch(
        r"Your other (?P<class>[A-Za-z]+) characters get \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        return ron(_other_classification_gets(match))

    match = re.fullmatch(
        r"This character gets \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE) for each other (?P<class>[A-Za-z]+) character you have in play",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[match["stat"]]
        query = classification_count_query(match["class"], exclude_source=True)
        amount = count_query(query)
        # The printed +N is per match; Set 1 uses one, so the count itself is
        # the amount. A future N != 1 wording needs arithmetic multiplication.
        if int(match["n"]) != 1:
            return None
        return ron(source_static_modifier(characteristic, amount))

    match = re.fullmatch(
        r"This character gets \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE) for each card in your hand",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[match["stat"]]
        if int(match["n"]) != 1:
            return None
        return ron(source_static_modifier(characteristic, count_query(object_query("Hand", "You", "Any"))))

    match = re.fullmatch(
        r"This character gets \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE) for each (?P<kind>item|action) you have in play",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[match["stat"]]
        if int(match["n"]) != 1:
            return None
        query = object_query("Play", "You", match["kind"].capitalize())
        return ron(source_static_modifier(characteristic, count_query(query)))

    match = re.fullmatch(
        r"While you have (?P<count>\d+) or more cards in your inkwell, this character gets \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[match["stat"]]
        ink_count = count_query(object_query("Inkwell", "You", "Any"))
        condition = value_comparison(ink_count, "GreaterOrEqual", fixed(int(match["count"])))
        return ron(source_static_modifier(characteristic, fixed(int(match["n"])), condition))

    match = re.fullmatch(
        r"While you have an? (?P<class>[A-Za-z]+) character in play, this character gets \+(?P<n>\d+) (?P<stat>STRENGTH|WILLPOWER|LORE)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        characteristic = {"STRENGTH": "Strength", "WILLPOWER": "Willpower", "LORE": "Lore"}[match["stat"]]
        condition = card_exists(classification_count_query(match["class"]))
        return ron(source_static_modifier(characteristic, fixed(int(match["n"])), condition))

    match = re.fullmatch(
        r"Your other characters gain (?P<keyword>Ward)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "You", "Character")
        query["exclude"] = some(unit("Source"))
        return ron(static_keyword_grant(tuple_variant("Query", query), keyword_instance(match["keyword"])))

    match = re.fullmatch(
        r"During your turn, your (?P<class>[A-Za-z]+) characters gain (?P<keyword>Evasive|Rush|Ward)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "You", "Character")
        query["classifications"] = some([match["class"].strip()])
        return ron(
            static_keyword_grant(
                tuple_variant("Query", query),
                keyword_instance(match["keyword"]),
                controller_is_active(),
            )
        )

    match = re.fullmatch(
        r"Your characters named (?P<name>.+?) gain (?P<keyword>Challenger|Evasive|Rush|Ward)(?: \+(?P<n>\d+))?",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "You", "Character")
        query["name"] = some(name_filter(match["name"]))
        keyword = keyword_instance(match["keyword"], int(match["n"] or 1))
        return ron(static_keyword_grant(tuple_variant("Query", query), keyword))

    match = re.fullmatch(
        r"While you have another character in play, this character gains (?P<keyword>Evasive|Rush|Ward)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "You", "Character")
        query["exclude"] = some(unit("Source"))
        return ron(
            static_keyword_grant(
                unit("Source"),
                keyword_instance(match["keyword"]),
                card_exists(query),
            )
        )

    match = re.fullmatch(
        r"During your turn, this character gains (?P<keyword>Evasive|Rush|Ward)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        return ron(
            static_keyword_grant(
                unit("Source"),
                keyword_instance(match["keyword"]),
                controller_is_active(),
            )
        )

    match = re.fullmatch(
        r"This character can't EXERT to sing songs",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        return ron(static_prevention(unit("Source"), "SingSongs"))

    match = re.fullmatch(
        r"While this character is exerted, opposing characters can't quest",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "Opponent", "Character")
        return ron(
            static_prevention(
                tuple_variant("Query", query),
                "Quest",
                source_state("Exerted"),
            )
        )

    match = re.fullmatch(
        r"While this character is exerted, opposing characters with (?P<filter>Evasive|Rush|Ward|Reckless) gain (?P<keyword>Evasive|Rush|Ward|Reckless)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if match:
        query = object_query("Play", "Opponent", "Character")
        query["keyword"] = some(unit(match["filter"].capitalize()))
        return ron(
            static_keyword_grant(
                tuple_variant("Query", query),
                keyword_instance(match["keyword"]),
                source_state("Exerted"),
            )
        )

    match = re.fullmatch(
        r"Characters with cost (?P<n>\d+) or less can't challenge this character",
        normalized,
        re.IGNORECASE,
    )
    if match:
        challenger = object_query("Play", "Any", "Character")
        challenger["cost"] = some(printed_cost_at_most(int(match["n"])))
        return ron(
            static_ability({
                "__variant": "PreventChallenge",
                "challenger": challenger,
                "protected": unit("Source"),
            })
        )

    match = re.fullmatch(
        r"Characters with cost (?P<n>\d+) or less can't challenge your characters",
        normalized,
        re.IGNORECASE,
    )
    if match:
        challenger = object_query("Play", "Any", "Character")
        challenger["cost"] = some(printed_cost_at_most(int(match["n"])))
        return ron(
            static_ability({
                "__variant": "PreventChallenge",
                "challenger": challenger,
                "protected": tuple_variant("Query", object_query("Play", "You", "Character")),
            })
        )

    match = re.fullmatch(
        r"You pay (?P<n>\d+) INK less to play (?P<class>[A-Za-z]+) characters",
        normalized,
        re.IGNORECASE,
    )
    if match:
        query = object_query("Hand", "You", "Any")
        query["classifications"] = some([match["class"]])
        return ron(
            static_payment_reduction(
                tuple_variant("Cards", query),
                fixed(int(match["n"])),
            )
        )

    match = re.fullmatch(
        r"If you have a character named (?P<name>.+?) in play, you pay (?P<n>\d+) INK less to play this character",
        normalized,
        re.IGNORECASE,
    )
    if match:
        condition = card_exists(named_character_query(match["name"]))
        return ron(
            static_payment_reduction(
                unit("ThisCard"),
                fixed(int(match["n"])),
                condition,
            )
        )

    match = re.fullmatch(
        r"During your turn, you may ink an additional card",
        normalized,
        re.IGNORECASE,
    )
    if match:
        return ron(
            static_ability(
                {"__variant": "AdditionalInk", "player": unit("You"), "amount": 1},
                controller_is_active(),
            )
        )
    return None


def _banish_named_character(m) -> dict:
    selection = select_card("Play", "Any", "Character", quantity_exactly(1))
    selection["query"]["name"] = some({
        "__variant": "NameFilter",
        "name": m["name"],
        "mode": unit("AnyName"),
    })
    return referenced_target_effect("Banish", selection)


def _put_opposing_character_into_inkwell(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Play", "Opponent", "Character", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
    }


def other_characters_at_least(n: int) -> dict:
    query = object_query("Play", "You", "Character")
    query["exclude"] = some(unit("Source"))
    return value_comparison(count_query(query), "GreaterOrEqual", fixed(n))


def group_card_query(group: str, kind: str = "Any", forbid_group: str | None = None) -> dict:
    query = object_query("Deck", "You", kind)
    query["filter_group"] = some(group)
    if forbid_group is not None:
        query["group"] = some({
            "__variant": "GroupFilter",
            "group": forbid_group,
            "require_member": False,
        })
    return query


def group_selection(group: str, kind: str, quantity: dict) -> dict:
    return {
        "__variant": "CardSelection",
        "query": group_card_query(group, kind),
        "quantity": quantity,
        "visibility": unit("PrivateToChooser"),
    }


def look_at_top(count: int, bind: str = "looked") -> dict:
    return {
        "__variant": "LookAt",
        "from": {"__variant": "TopOfDeck", "count": count, "owner": unit("You")},
        "quantity": unit("AllMatching"),
        "chooser": unit("Controller"),
        "bind": bind,
    }


def move_group(group: str, destination: str, placement: str, kind: str = "Any", quantity: dict | None = None, forbid_group: str | None = None) -> dict:
    selection = {
        "__variant": "CardSelection",
        "query": group_card_query(group, kind, forbid_group),
        "quantity": quantity or unit("AllMatching"),
    }
    return {
        "__variant": "MoveCards",
        "selection": selection,
        "destination": unit(destination),
        "placement": unit(placement),
        "destination_owner": unit("EffectController"),
    }


def _look_reorder_top(m) -> dict:
    return seq([
        look_at_top(int(m["n"])),
        move_group("looked", "Deck", "Top"),
    ])


def _look_one_hand_rest_bottom(m) -> dict:
    return seq([
        look_at_top(int(m["n"])),
        bind_selection("taken", group_selection("looked", "Any", quantity_up_to(1))),
        move_group("taken", "Hand", "Top"),
        move_group("looked", "Deck", "Bottom", forbid_group="taken"),
    ])


def _look_reveal_kind_rest_bottom(m) -> dict:
    kind = "Song" if m["kind"].lower() == "song" else "Character"
    return seq([
        look_at_top(int(m["n"])),
        bind_selection("taken", group_selection("looked", kind, quantity_up_to(1))),
        {
            "__variant": "Reveal",
            "from": tuple_variant("Group", "taken"),
            "visibility": unit("Public"),
        },
        move_group("taken", "Hand", "Top"),
        move_group("looked", "Deck", "Bottom", forbid_group="taken"),
    ])


def _look_top_or_bottom(m) -> dict:
    top = move_group("looked", "Deck", "Top")
    bottom = move_group("looked", "Deck", "Bottom")
    return seq([
        look_at_top(int(m["n"])),
        {
            "__variant": "ChooseOne",
            "modes": [top, bottom],
            "chooser": unit("Controller"),
        },
    ])


def _look_one_top_other_bottom(m) -> dict:
    return seq([
        look_at_top(int(m["n"])),
        bind_selection("top_card", group_selection("looked", "Any", quantity_exactly(1))),
        move_group("top_card", "Deck", "Top"),
        move_group("looked", "Deck", "Bottom", forbid_group="top_card"),
    ])


def _look_single_top_or_bottom(m) -> dict:
    top = move_group("looked", "Deck", "Top")
    bottom = move_group("looked", "Deck", "Bottom")
    return seq([
        look_at_top(1),
        {
            "__variant": "ChooseOne",
            "modes": [top, bottom],
            "chooser": unit("Controller"),
        },
    ])


# --- Payment, play-seam, inkwell, and next-turn restriction templates -----


def printed_cost_at_most(value: int) -> dict:
    return {"__variant": "PrintedCostFilter", "op": unit("LessOrEqual"), "value": value}


def play_cards_clause(kind: str, cost: str, restrictions: dict | None = None) -> dict:
    """Play the bound selection through the shared play seam."""
    clause = {
        "__variant": "PlayCards",
        "cards": tuple_variant("Binding", "chosenplay"),
        "player": unit("You"),
        "cost": unit(cost),
    }
    if restrictions is not None:
        clause["restrictions"] = restrictions
    return clause


def _next_play_payment_reduction(m) -> dict:
    return {
        "__variant": "CreatePaymentReduction",
        "amount": fixed(int(m["n"])),
        "kind": some(unit(m["kind"].capitalize())),
        "duration": unit("ThisTurn"),
    }


def _free_play_within_cost(m) -> dict:
    kind = m["kind"].capitalize()
    bound = int(m["n"])
    selection = select_card("Hand", "You", kind, quantity_exactly(1))
    selection["query"]["cost"] = some(printed_cost_at_most(bound))
    restrictions = {
        "__variant": "EffectPlayRestrictions",
        "kind": some(unit(kind)),
        "printed_cost": some(printed_cost_at_most(bound)),
    }
    return {
        "__variant": "Optional",
        "effect": seq([
            bind_selection("chosenplay", selection),
            play_cards_clause(kind, "Free", restrictions),
        ]),
        "bind_outcome": unit("None"),
    }


def _put_top_deck_into_inkwell_exerted(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Deck", "You", "Any", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
        "enter_exerted": True,
    }


def _put_chosen_into_inkwell_exerted(m) -> dict:
    return {
        "__variant": "MoveCards",
        "selection": select_card("Play", "Any", "Character", quantity_exactly(1)),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
        "enter_exerted": True,
    }


def _shuffle_any_discard_into_owners_deck(m) -> dict:
    search = {
        "__variant": "Search",
        "from": {"__variant": "Zone", "zone": unit("Discard"), "owner": unit("Any")},
        "query": object_query("Discard", "Any", "Any"),
        "quantity": quantity_exactly(1),
        "reveal": False,
        "destination": unit("Deck"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
        "enter_exerted": False,
        "bind": some("shuffled"),
    }
    return seq([
        search,
        {
            "__variant": "Shuffle",
            "zone": unit("Deck"),
            "owner": tuple_variant("BoundCardOwners", "shuffled"),
        },
    ])


def _return_triggering_card_to_hand(m) -> dict:
    return {
        "__variant": "MoveReferencedCards",
        "reference": unit("TriggeringCard"),
        "destination": unit("Hand"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
        "reveal": False,
        "enter_exerted": False,
    }


def _put_triggering_card_into_inkwell_exerted(m) -> dict:
    return {
        "__variant": "MoveReferencedCards",
        "reference": unit("TriggeringCard"),
        "destination": unit("Inkwell"),
        "placement": unit("Top"),
        "destination_owner": unit("CardOwner"),
        "reveal": False,
        "enter_exerted": True,
    }


def _chosen_gains_keyword_next_turn(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    selection = select_card("Play", owner, "Character", quantity_exactly(1))
    return seq([
        bind_selection("chosen", selection),
        {
            "__variant": "GrantKeyword",
            "target": object_binding("chosen"),
            "keyword": keyword_instance(m["kw"]),
            "duration": unit("DuringNextTurnOfTargetController"),
        },
    ])


def _chosen_prevented_next_turn(m) -> dict:
    owner = "Opponent" if m.group("opp") else "Any"
    selection = select_card("Play", owner, "Character", quantity_exactly(1))
    return seq([
        bind_selection("chosen", selection),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("CanQuest" if m["action"] == "quest" else "CanChallenge"),
            "amount": {"__variant": "Resolved", "__tuple": [fixed(0)]},
            "operation": unit("Set"),
            "duration": unit("DuringNextTurnOfTargetController"),
        },
    ])


def _chosen_cant_ready_next_turn(m) -> dict:
    selection = select_card("Play", "Opponent" if m.group("opp") else "Any", "Character",
                            quantity_exactly(1))
    return seq([
        bind_selection("chosen", selection),
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("CanReady"),
            "amount": {"__variant": "Resolved", "__tuple": [fixed(0)]},
            "operation": unit("Set"),
            "duration": unit("DuringNextTurnOfTargetController"),
        },
    ])


def _exert_up_to_cant_ready_next_turn(m) -> dict:
    selection = select_card("Play", "Opponent" if m.group("opp") else "Any", "Character",
                            quantity_up_to(int(m["n"])))
    return seq([
        bind_selection("chosen", selection),
        {"__variant": "Exert", "target": object_binding("chosen")},
        {
            "__variant": "ApplyModifier",
            "target": object_binding("chosen"),
            "characteristic": unit("CanReady"),
            "amount": {"__variant": "Resolved", "__tuple": [fixed(0)]},
            "operation": unit("Set"),
            "duration": unit("DuringNextTurnOfTargetController"),
        },
    ])


EFFECT_TEMPLATES = [
    (r"Deal (?P<n>\d+) damage to chosen (?P<opp>opposing )?(?P<state>damaged )?character", _damage),
    (r"Deal (?P<n>\d+) damage to each (?P<opp>opposing )?character", _damage_each),
    (r"Draw (?P<n>\d+|an?) cards?, then choose and discard (?P<m>\d+|an?) cards?", _draw_then_discard),
    (r"Draw (?P<n>\d+|an?) cards?", _draw),
    (
        r"(?:You )?gain (?P<gain>\d+) lore and each opponent loses (?P<lose>\d+) lore",
        _gain_lore_opponents_lose,
    ),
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
        r"Exert chosen character\. If a Princess character is chosen, banish her instead",
        _exert_or_banish_princess,
    ),
    (r"Banish the (?:challenging|challenged) character", _banish_triggering_challenge_banisher),
    (r"Banish chosen (?P<opp>opposing )?(?P<kind>character|item)", _banish_chosen),
    (r"Banish all characters", _banish_all),
    (r"Exert chosen opposing character", _exert_chosen),
    (
        r"Chosen (?P<opp>opposing )?character gets (?P<sign>[+-])(?P<n>\d+) "
        r"(?P<stat>STRENGTH|WILLPOWER|LORE) this turn",
        _chosen_gets,
    ),
    (
        r"Each opponent loses (?P<n>\d+) lore\. You may draw a card for each 1 lore lost this way",
        _opponents_lose_lore_and_optional_draw,
    ),
    (r"Ready this character", _ready_this_character),
    (r"pay (?P<n>\d+) INK to draw a card", _pay_ink_to_draw),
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
    (r"Each opponent chooses and discards (?P<n>\d+|an?) cards?", _opponents_choose_discard),
    (
        r"Chosen character gets \+(?P<no>\d+) STRENGTH this turn\. If a Villain character is chosen, they get \+(?P<yes>\d+) STRENGTH instead",
        _villain_conditional_strength,
    ),
    (r"If you have no cards in your hand, draw a card", _no_cards_in_hand_draw),
    (
        r"Remove up to (?P<n>\d+) damage from one of your characters\. Draw a card for each 1 damage removed this way",
        _remove_damage_and_draw,
    ),
    (
        r"Remove up to (?P<n>\d+) damage from each of your (?P<class>[A-Za-z]+ )?characters",
        _remove_damage_classification,
    ),
    (
        r"Ready your other (?P<class>[A-Za-z]+ )?characters\. They can't quest for the rest of this turn",
        _ready_classification_cant_quest,
    ),
    (
        r"Remove up to (?P<n>\d+) damage from chosen (?P<class>[A-Z][a-z]+) character",
        _remove_damage_chosen_classification,
    ),
    (
        r"Banish chosen (?P<class>[A-Z][a-z]+) character",
        _banish_chosen_classification,
    ),
    (
        r"Chosen character gets \+(?P<no>\d+) STRENGTH this turn\. If a character named Aladdin is chosen, he gets \+(?P<yes>\d+) STRENGTH instead",
        _aladdin_conditional_strength,
    ),
    (
        r"Put any card from your hand into your inkwell facedown",
        _put_hand_card_into_inkwell,
    ),
    (
        r"Banish chosen character named (?P<name>.+)",
        _banish_named_character,
    ),
    (
        r"Put chosen opposing character into their player's inkwell facedown",
        _put_opposing_character_into_inkwell,
    ),
    (
        r"Look at the top (?P<n>\d+) cards of your deck\. Put them back on the top of your deck in any order",
        _look_reorder_top,
    ),
    (
        r"Look at the top (?P<n>\d+) cards of your deck\. Put one into your hand and the other on the bottom of the deck",
        _look_one_hand_rest_bottom,
    ),
    (
        r"Look at the top (?P<n>\d+) cards of your deck\. You may reveal an? (?P<kind>character|song) card and put it into your hand\. Put the rest on the bottom of your deck in any order",
        _look_reveal_kind_rest_bottom,
    ),
    (
        r"Look at the top card of your deck\. Put it on either the top or the bottom of your deck",
        _look_single_top_or_bottom,
    ),
    (
        r"Look at the top (?P<n>\d+) cards of your deck\. Put one on the top of your deck and the other on the bottom",
        _look_one_top_other_bottom,
    ),
    (
        r"(?:You )?pay (?P<n>\d+) INK less for the next (?P<kind>character|item|action) you play this turn",
        _next_play_payment_reduction,
    ),
    (
        r"You may play an? (?P<kind>character|action) with cost (?P<n>\d+) or less for free",
        _free_play_within_cost,
    ),
    (
        r"Put the top card of your deck into your inkwell facedown and exerted",
        _put_top_deck_into_inkwell_exerted,
    ),
    (
        r"Put chosen character into their player's inkwell facedown and exerted",
        _put_chosen_into_inkwell_exerted,
    ),
    (
        r"Shuffle an? card from any discard into its player's deck",
        _shuffle_any_discard_into_owners_deck,
    ),
    (
        r"Chosen (?P<opp>opposing )?character gains (?P<kw>Reckless|Evasive|Rush|Ward|Bodyguard|Support) during their next turn",
        _chosen_gains_keyword_next_turn,
    ),
    (
        r"Chosen (?P<opp>opposing )?character can't (?P<action>quest|challenge) during their next turn",
        _chosen_prevented_next_turn,
    ),
    (
        r"(?:The )?chosen (?P<opp>opposing )?characters? (?:doesn't|don't|can't) ready at the start of their next turn",
        _chosen_cant_ready_next_turn,
    ),
    (
        r"Exert up to (?P<n>\d+) chosen (?P<opp>opposing )?characters?\. They can't ready at the start of their next turn",
        _exert_up_to_cant_ready_next_turn,
    ),
    (r"Return that card to your hand", _return_triggering_card_to_hand),
    (
        r"Put this card into your inkwell facedown and exerted",
        _put_triggering_card_into_inkwell_exerted,
    ),
]

# Wording that is a real ability but has no primitive yet. Surfacing these
# keeps the primitive-gap inventory honest instead of mixing them with
# unmatched text.
KNOWN_GAPS = [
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


def controller_is_active() -> dict:
    return {"__variant": "Predicate", "__tuple": [unit("ControllerIsActive")]}


def challenge_banish_trigger(participation: str) -> dict:
    return {"__variant": "CharacterBanishedInChallenge", "participation": unit(participation)}


def card_played_trigger(kind: str, player: str = "You") -> dict:
    return {"__variant": "CardPlayed", "kind": unit(kind), "player": unit(player)}


TRIGGER_PREFIXES = [
    (r"When you play this character, ", unit("ThisCardPlayed")),
    (r"Whenever this character quests, ", {"__variant": "CharacterQuested", "card": {"__some": unit("ThisCard")}}),
    (r"Whenever you play a character, ", card_played_trigger("Character")),
    (r"Whenever you play an item, ", card_played_trigger("Item")),
    (r"Whenever you play an action, ", card_played_trigger("Action")),
    (r"Whenever you play a song, ", card_played_trigger("Song")),
    (r"When this character is banished in a challenge, ", challenge_banish_trigger("Victim")),
    (r"When this character challenges and is banished, ", challenge_banish_trigger("ChallengerVictim")),
    (r"When this character is challenged and banished, ", challenge_banish_trigger("DefenderVictim")),
    (r"Whenever this character is challenged, ", {"__variant": "ChallengeDeclared", "participation": unit("Defender")}),
    (r"When this character is banished, ", {
        "__variant": "CharacterBanished",
        "filter": {"__variant": "BanishedCardFilter", "source": unit("Source")},
    }),
    (r"Whenever one of your other characters is banished in a challenge, ", challenge_banish_trigger("AnotherControlledVictim")),
]


def triggered_ron(trigger: dict, effect: dict, condition: dict | None = None) -> str:
    ability = {
        "__variant": "TriggeredAbility",
        "trigger": trigger,
        "effect": effect,
    }
    if condition is not None:
        # The drafted conditions are intervening ifs: checked when the
        # trigger is queued and again at resolution.
        ability["condition"] = some(condition)
        ability["condition_timing"] = unit("Intervening")
    return ron({"__variant": "Triggered", "__tuple": [ability]})


def triggered_effect_clause(text: str) -> tuple[dict | None, bool]:
    optional = re.match(r"you may (?P<effect>.+)", text, re.IGNORECASE | re.DOTALL)
    effect_text = optional["effect"] if optional else text
    clause, unmatched = _effect_dict(effect_text)
    if clause is None or unmatched:
        return None, bool(optional)
    if optional:
        clause = {
            "__variant": "Optional",
            "effect": clause,
            "bind_outcome": unit("None"),
        }
    return clause, bool(optional)


def draft_ability_clauses(text: str) -> list[str]:
    """Draft every triggered ability denoted by one rules-text sentence."""
    normalized = normalize(text)

    conditional = re.fullmatch(
        r"When you play this character, if you have (?P<n>\d+) or more other characters in play, you may (?P<effect>.+)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if conditional:
        clause, _ = triggered_effect_clause("you may " + conditional["effect"])
        if clause is not None:
            condition = other_characters_at_least(int(conditional["n"]))
            return [triggered_ron(unit("ThisCardPlayed"), clause, condition)]

    turn_limited_banisher = re.match(
        r"During your turn, whenever this character banishes another character in a challenge, (?P<rest>.+)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if turn_limited_banisher:
        clause, _ = triggered_effect_clause(turn_limited_banisher["rest"])
        if clause is not None:
            return [
                triggered_ron(
                    challenge_banish_trigger("Banisher"),
                    clause,
                    controller_is_active(),
                )
            ]

    keyword_banished = re.fullmatch(
        r"Whenever one of your characters with (?P<kw>Bodyguard|Ward|Evasive|Rush|Reckless|Support) is banished, (?P<rest>.+)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if keyword_banished:
        clause, _ = triggered_effect_clause(keyword_banished["rest"])
        if clause is not None:
            trigger = {
                "__variant": "CharacterBanished",
                "filter": {
                    "__variant": "BanishedCardFilter",
                    "owner": some(unit("You")),
                    "keyword": some(unit(keyword_banished["kw"])),
                },
            }
            return [triggered_ron(trigger, clause)]

    named_guard_choose = re.fullmatch(
        r"When you play this character, if you have a character named (?P<name>.+?) in play, "
        r"choose an? (?P<opp>opposing )?characters?\. (?P<rest>.+)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if named_guard_choose:
        rest = named_guard_choose["rest"]
        if named_guard_choose["opp"]:
            # The official wording splits "choose an opposing character" from
            # the effect sentence; carry the qualifier through so the
            # downstream template does not default to owner Any (this is the
            # bug that hid the Anna data error).
            rest = rest.replace("The chosen character", "The chosen opposing character", 1)
        clause, _ = triggered_effect_clause(rest)
        if clause is not None:
            query = object_query("Play", "You", "Character")
            query["name"] = some(name_filter(named_guard_choose["name"]))
            return [triggered_ron(unit("ThisCardPlayed"), clause, card_exists(query))]

    combined = re.match(
        r"When you play this character and whenever (?:he|she|this character) quests, (?P<rest>.+)",
        normalized,
        re.IGNORECASE | re.DOTALL,
    )
    if combined:
        clause, _ = triggered_effect_clause(combined["rest"])
        if clause is not None:
            quest_trigger = {
                "__variant": "CharacterQuested",
                "card": {"__some": unit("Source")},
            }
            return [
                triggered_ron(unit("ThisCardPlayed"), clause),
                triggered_ron(quest_trigger, clause),
            ]

    for prefix, trigger in TRIGGER_PREFIXES:
        match = re.match(prefix + r"(?P<rest>.+)", normalized, re.IGNORECASE | re.DOTALL)
        if not match:
            continue
        clause, _ = triggered_effect_clause(match["rest"])
        if clause is not None:
            return [triggered_ron(trigger, clause)]
    return []


def draft_ability(text: str) -> str | None:
    """Draft the first triggered-ability clause; None when no template matches."""
    return next(iter(draft_ability_clauses(text)), None)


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
    ("Exert chosen character. If a Princess character is chosen, banish her instead.", "effect"),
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
    ("Return an action card named Fire the Cannons! from your discard to your hand.", "effect"),
    ("Ready chosen character. They can't quest for the rest of this turn.", "effect"),
    ("When you play this character, each opponent loses 1 lore.", "ability"),
    (
        "When you play this character, each opponent loses 1 lore. You may draw a card for each 1 lore lost this way.",
        "ability",
    ),
    (
        "When you play this character, you may banish chosen character.",
        "ability",
    ),
    ("Whenever this character quests, draw 1 card.", "ability"),
    ("Whenever you play an item, you may ready this character.", "ability"),
    ("Whenever you play a character, you may remove up to 2 damage from chosen character.", "ability"),
    ("Whenever you play a song, you may pay 1 {I} to draw a card.", "ability"),
    ("When this character is challenged and banished, you may return chosen character to their player's hand.", "ability"),
    ("During your turn, whenever this character banishes another character in a challenge, you gain 1 lore.", "ability"),
    ("When this character is challenged and banished, banish the challenging character.", "ability"),
    ("When this character challenges and is banished, you may banish the challenged character.", "ability"),
    ("During your turn, whenever this character banishes another character in a challenge, you gain 2 lore and each opponent loses 2 lore.", "ability"),
    ("Ready this character.", "effect"),
    ("Pay 1 {I} to draw a card.", "effect"),
    ("Your other Musketeer characters get +1 {W}.", "static"),
    ("This character gets +1 {L} for each other Villain character you have in play.", "static"),
    ("This character gets +1 {S} for each card in your hand.", "static"),
    ("While you have a Captain character in play, this character gets +1 {L}.", "static"),
    ("This character gets +1 {L} for each item you have in play.", "static"),
    ("While you have 10 or more cards in your inkwell, this character gets +4 {L}.", "static"),
    ("Your other characters gain Ward.", "static"),
    ("During your turn, your Musketeer characters gain Evasive.", "static"),
    ("Your characters named Peter Pan gain Challenger +1.", "static"),
    ("While you have another character in play, this character gains Evasive.", "static"),
    ("During your turn, this character gains Evasive.", "static"),
    ("This character can't {E} to sing songs.", "static"),
    ("While this character is exerted, opposing characters can't quest.", "static"),
    ("While this character is exerted, opposing characters with Evasive gain Reckless.", "static"),
    ("Characters with cost 3 or less can't challenge this character.", "static"),
    ("Characters with cost 2 or less can't challenge your characters.", "static"),
    ("You pay 1 {I} less to play Broom characters.", "static"),
    ("If you have a character named Gaston in play, you pay 1 {I} less to play this character.", "static"),
    ("During your turn, you may ink an additional card.", "static"),
    ("You pay 1 {I} less for the next item you play this turn.", "effect"),
    ("You pay 2 {I} less for the next character you play this turn.", "effect"),
    ("You may play a character with cost 5 or less for free.", "effect"),
    ("You may play an action with cost 5 or less for free.", "effect"),
    ("Put the top card of your deck into your inkwell facedown and exerted.", "effect"),
    ("Put chosen character into their player's inkwell facedown and exerted.", "effect"),
    ("Shuffle a card from any discard into its player's deck.", "effect"),
    ("Chosen character gains Reckless during their next turn.", "effect"),
    ("Chosen opposing character gains Reckless during their next turn.", "effect"),
    ("Chosen opposing character can't quest during their next turn.", "effect"),
    ("Chosen character can't challenge during their next turn.", "effect"),
    ("The chosen character doesn't ready at the start of their next turn.", "effect"),
    ("Exert up to 2 chosen characters. They can't ready at the start of their next turn.", "effect"),
    ("Return that card to your hand.", "effect"),
    ("Put this card into your inkwell facedown and exerted.", "effect"),
    ("Whenever this character is challenged, you may draw a card.", "ability"),
    ("When this character is banished, you may put this card into your inkwell facedown and exerted.", "ability"),
    ("Whenever one of your other characters is banished in a challenge, you may return that card to your hand.", "ability"),
    ("Whenever one of your characters with Bodyguard is banished, you may draw a card.", "ability"),
    (
        "When you play this character, if you have a character named Elsa in play, choose an opposing character. The chosen character doesn't ready at the start of their next turn.",
        "ability",
    ),
]


def selftest() -> None:
    """Every template must match its example and render RON."""
    for text, kind in TEMPLATE_EXAMPLES:
        if kind == "effect":
            drafted = draft_effect(text)
        elif kind == "static":
            drafted = draft_static({"effect": text})
        else:
            drafted = draft_ability(text)
        assert drafted is not None, f"template example stopped matching: {text!r}"
        assert "None()" not in drafted, f"rendered a broken unit in {drafted!r}"
        assert "guard:" not in drafted, f"rendered a legacy guard in {drafted!r}"
    # The Anna wording hides "opposing" in a separate sentence; the template
    # chain must carry it through or it renders owner Any (the bug that
    # produced the Anna data error).
    anna = draft_ability(
        "When you play this character, if you have a character named Elsa in play, "
        "choose an opposing character. The chosen character doesn't ready at the start of their next turn."
    )
    assert anna is not None and "OpposingCharacter" in anna, (
        f"Anna template lost the opposing qualifier: {anna!r}"
    )
