//! The pending-ability triage: one deterministic classification for every
//! `Unencoded` placeholder in the configured sets.
//!
//! The classifier is a total function over printed text: each placeholder
//! lands in exactly one class —
//!
//! - **template hit**: the grammar encodes it today,
//! - **grammar extension**: a tracked template family owns the wording
//!   (naming the owning spec change, or none — an unowned family is a
//!   gap that needs a new change),
//! - **primitive need**: the wording names an engine primitive no template
//!   can synthesize (naming the owning change),
//! - **interpretation need**: the wording needs a recorded human decision.
//!
//! Refusal discipline applies here too: an unclassifiable placeholder is a
//! report failure, never a silent skip. Same input, same report — the
//! ordering is total (set, card id, ability name) and no map iteration
//! leaks.

use std::collections::BTreeMap;
use std::path::Path;

use lorcana_core::expression::{AbilityExpr, EffectExpr, UnencodedAbilityKind};
use lorcana_core::schema::{CardDefinition, CardKind};

use crate::grammar_render::normalize_text;

/// Whether the definition is a location card. The propose tier routes
/// placeholders through the same classifier, so it reads the same kind
/// test.
pub(crate) fn is_location(definition: &CardDefinition) -> bool {
    matches!(definition.kind, CardKind::Location { .. })
}

/// One placeholder's classification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Classification {
    /// The grammar encodes it today.
    TemplateHit,
    /// A tracked template family owns the wording; the owner names the
    /// owning spec change, and `None` marks a family no queued change covers.
    Grammar { family: &'static str, owner: Option<&'static str> },
    /// The wording names an engine primitive no template can synthesize.
    Primitive { owner: &'static str },
    /// The wording needs a recorded human decision.
    Interpretation { reason: &'static str },
}

/// One classified placeholder: its set, card, printed name, and class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub(crate) set: u16,
    pub(crate) card: String,
    pub(crate) ability: String,
    pub(crate) class: Classification,
}

/// Classifies every `Unencoded` placeholder in the given sets.
///
/// # Errors
///
/// Returns the catalog error when the corpus cannot load.
pub(crate) fn classify_sets(cards_dir: &Path, sets: &[u16]) -> Result<Vec<Entry>, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let membership = set_membership(cards_dir)?;
    let mut entries = Vec::new();
    for definition in registry.definitions() {
        let Some(sets_printed) = membership.get(definition.id.as_str()) else { continue };
        for set in sets {
            if !sets_printed.contains(set) {
                continue;
            }
            for ability in &definition.abilities {
                if let AbilityExpr::Unencoded { name, kind, text } = ability {
                    entries.push(Entry {
                        set: *set,
                        card: definition.id.to_string(),
                        ability: name.clone(),
                        class: classify(name, *kind, text, is_location(definition)),
                    });
                }
            }
            for effect in &definition.effects {
                if let EffectExpr::Unencoded { text } = effect {
                    entries.push(Entry {
                        set: *set,
                        card: definition.id.to_string(),
                        ability: "(action effect)".to_owned(),
                        class: classify_effect(text),
                    });
                }
            }
        }
    }
    entries.sort_by(|left, right| {
        (&left.set, &left.card, &left.ability).cmp(&(&right.set, &right.card, &right.ability))
    });
    Ok(entries)
}

/// The class of one ability placeholder. First match wins; the primitive
/// patterns precede the template families because they are more specific.
/// The propose tier (`draft --propose`) routes each refusing placeholder
/// through this same classifier (design D4: triage is the single authority
/// on family membership).
pub(crate) fn classify(
    name: &str,
    kind: UnencodedAbilityKind,
    text: &str,
    location_kind: bool,
) -> Classification {
    if crate::draft_templates::exact_ability(name, kind, text).is_some() {
        return Classification::TemplateHit;
    }
    classify_body(text, kind, location_kind)
}

/// The class of one action-effect placeholder.
pub(crate) fn classify_effect(text: &str) -> Classification {
    if crate::draft_templates::exact_effect(text).is_some() {
        return Classification::TemplateHit;
    }
    let stripped = strip_reminders(&normalize_text(text));
    let lower = stripped.to_ascii_lowercase();
    for (needle, owner) in PRIMITIVE_NEEDLES {
        if contains_all(&lower, needle) {
            return Classification::Primitive { owner };
        }
    }
    if lower.contains("choose one") || lower.contains("choose up to") {
        return Classification::Grammar {
            family: "modal",
            owner: Some("extend-draft-templates-modal-effects"),
        };
    }
    Classification::Grammar {
        family: "songs-and-actions",
        owner: Some("extend-draft-templates-songs-and-actions"),
    }
}

/// The body classifier: primitive patterns, then template families.
fn classify_body(text: &str, kind: UnencodedAbilityKind, location_kind: bool) -> Classification {
    let stripped = strip_reminders(&normalize_text(text));
    let lower = stripped.to_ascii_lowercase();
    for (needle, owner) in PRIMITIVE_NEEDLES {
        if contains_all(&lower, needle) {
            return Classification::Primitive { owner };
        }
    }
    if lower.contains("choose one") || lower.contains("choose up to") {
        return Classification::Grammar {
            family: "modal",
            owner: Some("extend-draft-templates-modal-effects"),
        };
    }
    match kind {
        UnencodedAbilityKind::Static => {
            let family = if is_location_wording(&lower, location_kind) {
                ("locations", Some("extend-draft-templates-locations"))
            } else {
                ("statics", Some("extend-draft-templates-statics"))
            };
            Classification::Grammar { family: family.0, owner: family.1 }
        }
        UnencodedAbilityKind::Activated => {
            if lower.contains('—') || contains_all(&lower, "may pay to") {
                return Classification::Grammar {
                    family: "activated",
                    owner: Some("extend-draft-templates-activated-abilities"),
                };
            }
            if contains_all(&lower, "less for the next") {
                // "You pay N {I} less for the next X you play" is a
                // next-play reduction static; the research kind says
                // Activated. Rekindling is a recorded data decision.
                return Classification::Interpretation {
                    reason: "research kind Activated; wording is a next-play reduction",
                };
            }
            // The research `effect` field drops the printed activation
            // cost ("FOREST'S GIFT ⟳ — Deal 1 damage…" imports as
            // "Deal 1 damage…"), so the cost cannot be parsed from the
            // stored text. Recovering it from the official text is a
            // recorded data decision, not a guess the grammar makes.
            Classification::Interpretation { reason: "activation cost missing from stored text" }
        }
        UnencodedAbilityKind::Triggered | UnencodedAbilityKind::Replacement => {
            if location_kind {
                return Classification::Grammar {
                    family: "locations",
                    owner: Some("extend-draft-templates-locations"),
                };
            }
            if starts_with_turn_boundary_prefix(&lower) {
                return Classification::Grammar {
                    family: "turn-boundary",
                    owner: Some("add-turn-boundary-triggers"),
                };
            }
            if starts_with_trigger_prefix(&lower) {
                return Classification::Grammar {
                    family: "on-play-and-quest",
                    owner: Some("extend-draft-templates-on-play-and-quest"),
                };
            }
            Classification::Grammar { family: "other", owner: None }
        }
    }
}

/// The primitive needles, confirmed against the engine's expression
/// surface: each names a shape no current vocabulary carries. The location
/// conditions ("while here", "at a location", "a character here") and the
/// location-scoped triggers were confirmed expressible — `StaticTarget::
/// Query` over an `at_location: Source` filter, `Predicate::Query` the same
/// way, and a `TriggeredCard` condition — so they classify as grammar
/// work, not primitives, and the location-condition change was discarded.
/// Primitive-need wordings: the first group with all words present wins.
///
/// Lifecycle: an entry is added when a primitive need is queued as an
/// OpenSpec-style change (the classifier routes the wording to its owner), and
/// removed once the change lands and archives — `Primitive` means "no
/// template can synthesize this and no landed primitive exists", so a
/// landed primitive makes the wording grammar work in its template
/// family instead (the `add-turn-boundary-triggers` 2.2 precedent). The
/// table is empty as of 2026-12-29: every queued primitive
/// (`add-deck-construction-copy-limits`, `add-hand-inkability-modifier`,
/// `add-location-move-primitives`,
/// `add-conditional-payment-reductions`) has landed and archived, so
/// their wordings route to their families' template work.
const PRIMITIVE_NEEDLES: &[(&str, &str)] = &[];

/// Whether every space-separated word of `needle` occurs in `text`.
fn contains_all(text: &str, needle: &str) -> bool {
    needle.split(' ').all(|word| text.contains(word))
}

/// Whether the wording keys on location presence: the source is a
/// location, or the clause scopes to "here".
fn is_location_wording(lower: &str, location_kind: bool) -> bool {
    location_kind || lower.contains(" while here")
}

/// The trigger prefixes the on-play-and-quest family owns.
fn starts_with_trigger_prefix(lower: &str) -> bool {
    [
        "when you play this",
        "whenever you play this",
        "if you used shift to play this",
        "whenever this character quests",
        "when this character quests",
        "whenever he quests",
        "whenever she quests",
        "when he quests",
        "when she quests",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

/// The turn-boundary prefixes the `add-turn-boundary-triggers` family
/// owns: your-turn and each-opponent's-turn start/end boundaries, plus
/// the opponent-turn window qualifier. The change's Step 0 probe
/// confirmed these wordings are engine-expressible with the existing
/// vocabulary — the bare boundary triggers plus the documented
/// `ControllerIsActive` composition — so they classify as grammar work,
/// not primitives, and leave the unowned bucket. "During your turn"
/// wordings are not here: their trigger is the inner event, owned by the
/// inner wording's family.
const TURN_BOUNDARY_PREFIXES: &[&str] = &[
    "at the start of your turn",
    "at the end of your turn",
    "at the start of each opponent's turn",
    "at the end of each opponent's turn",
    "during an opponent's turn",
    "during each opponent's turn",
    "during opponents' turns",
];

/// Whether the wording opens with a turn-boundary prefix.
fn starts_with_turn_boundary_prefix(lower: &str) -> bool {
    TURN_BOUNDARY_PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

/// Removes balanced parenthesized groups: reminder text is generated, never
/// stored, so it carries no classification signal.
fn strip_reminders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            other if depth == 0 => out.push(other),
            _ => {}
        }
    }
    out
}

/// The set numbers the manifests configure, ascending.
pub(crate) fn manifested_sets(cards_dir: &Path) -> Result<Vec<u16>, String> {
    let (_, manifests, _) = crate::load_corpus(cards_dir)?;
    let mut sets: Vec<u16> = manifests.iter().map(|(_, manifest)| manifest.number.get()).collect();
    sets.sort_unstable();
    Ok(sets)
}

/// Definition id → the set numbers that print it, from the manifests and
/// printings files.
/// Definition id → the sets that print it. The propose tier reuses this
/// membership so a set-wide propose covers exactly the cards the triage and
/// the coverage tooling count.
pub(crate) fn set_membership(cards_dir: &Path) -> Result<BTreeMap<String, Vec<u16>>, String> {
    let (_, manifests, printings_files) = crate::load_corpus(cards_dir)?;
    let set_by_stem: BTreeMap<String, u16> = manifests
        .iter()
        .filter_map(|(path, manifest)| {
            let stem = path.file_stem()?.to_string_lossy().to_string();
            Some((stem, manifest.number.get()))
        })
        .collect();
    let mut membership: BTreeMap<String, Vec<u16>> = BTreeMap::new();
    for (path, printings) in &printings_files {
        let stem = path.file_stem().ok_or_else(|| "printings stem".to_owned())?;
        let stem = stem.to_string_lossy().to_string();
        let Some(set) = set_by_stem.get(stem.strip_suffix("-printings").unwrap_or(&stem)) else {
            continue;
        };
        for printing in &printings.printings {
            membership.entry(printing.definition.to_string()).or_default().push(*set);
        }
    }
    Ok(membership)
}

/// The triage report: a text summary plus the full classified listing, or
/// one JSON object per placeholder with `--json`.
///
/// # Errors
///
/// Returns the catalog error when the corpus cannot load, or the unknown
/// set number when a requested set has no manifest.
pub(crate) fn command(cards_dir: &Path, sets: &[u16], json: bool) -> Result<String, String> {
    let entries = classify_sets(cards_dir, sets)?;
    if json {
        return render_json(&entries);
    }
    Ok(render_text(&entries, sets))
}

/// The text report: per-class counts first, then the listing in total
/// order, so the batch membership table can be read straight off it.
fn render_text(entries: &[Entry], sets: &[u16]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let set_list = sets.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    let _ = writeln!(out, "ability triage — sets {set_list}");
    let _ = writeln!(out, "placeholders: {}", entries.len());

    let mut grammar: BTreeMap<&'static str, (usize, Option<&'static str>)> = BTreeMap::new();
    let mut primitives: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut hits = 0usize;
    let mut interpretations: BTreeMap<&'static str, usize> = BTreeMap::new();
    for entry in entries {
        match &entry.class {
            Classification::TemplateHit => hits += 1,
            Classification::Grammar { family, owner } => {
                let record = grammar.entry(family).or_insert((0, *owner));
                record.0 += 1;
            }
            Classification::Primitive { owner } => {
                *primitives.entry(owner).or_default() += 1;
            }
            Classification::Interpretation { reason } => {
                *interpretations.entry(reason).or_default() += 1;
            }
        }
    }
    let _ = writeln!(out, "  template hits: {hits}");
    let _ = writeln!(
        out,
        "  grammar extensions: {}",
        grammar.values().map(|(count, _)| count).sum::<usize>()
    );
    for (family, (count, owner)) in &grammar {
        let owner = owner.map_or_else(|| "NO OWNING CHANGE".to_owned(), str::to_owned);
        let _ = writeln!(out, "    {family} ({owner}): {count}");
    }
    let _ = writeln!(out, "  primitive needs: {}", primitives.values().sum::<usize>());
    for (owner, count) in &primitives {
        let _ = writeln!(out, "    {owner}: {count}");
    }
    let _ = writeln!(out, "  interpretation needs: {}", interpretations.values().sum::<usize>());
    for (reason, count) in &interpretations {
        let _ = writeln!(out, "    {reason}: {count}");
    }
    let _ = writeln!(out);
    for entry in entries {
        let _ = writeln!(
            out,
            "{}  {}  {}  {}",
            entry.set,
            entry.card,
            entry.ability,
            class_label(&entry.class)
        );
    }
    out
}

/// The stable one-word class label a listing line carries.
fn class_label(class: &Classification) -> String {
    match class {
        Classification::TemplateHit => "template-hit".to_owned(),
        Classification::Grammar { family, owner } => match owner {
            Some(owner) => format!("grammar:{family}:{owner}"),
            None => format!("grammar:{family}:unowned"),
        },
        Classification::Primitive { owner } => format!("primitive:{owner}"),
        Classification::Interpretation { reason } => format!("interpretation:{reason}"),
    }
}

/// The JSON report: one object per placeholder, stable order.
fn render_json(entries: &[Entry]) -> Result<String, String> {
    let items: Vec<serde_json::Value> = entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "set": entry.set,
                "card": entry.card,
                "ability": entry.ability,
                "class": class_label(&entry.class),
            })
        })
        .collect();
    serde_json::to_string_pretty(&items).map_err(|error| format!("triage json: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn real_cards_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    fn configured_sets() -> Vec<u16> {
        vec![1, 2, 3, 4]
    }

    #[test]
    fn every_placeholder_is_classified_exactly_once() {
        let entries = classify_sets(&real_cards_dir(), &configured_sets()).expect("classify");
        // The classifier is total: every entry carries a class, and the
        // listing is sorted into the total order.
        assert!(!entries.is_empty(), "the corpus carries placeholders");
        for window in entries.windows(2) {
            let left = (&window[0].set, &window[0].card, &window[0].ability);
            let right = (&window[1].set, &window[1].card, &window[1].ability);
            assert!(left < right, "ordering violated: {left:?} >= {right:?}");
        }
    }

    #[test]
    fn the_report_is_deterministic() {
        let first = command(&real_cards_dir(), &configured_sets(), false).expect("text report");
        let second = command(&real_cards_dir(), &configured_sets(), false).expect("text report");
        assert_eq!(first, second);
        let first = command(&real_cards_dir(), &configured_sets(), true).expect("json report");
        let second = command(&real_cards_dir(), &configured_sets(), true).expect("json report");
        assert_eq!(first, second);
    }

    #[test]
    fn primitive_needs_name_existing_changes() {
        let entries = classify_sets(&real_cards_dir(), &configured_sets()).expect("classify");
        let changes_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../openspec/changes");
        for entry in &entries {
            if let Classification::Primitive { owner } = &entry.class {
                assert!(
                    changes_dir.join(owner).exists(),
                    "primitive need names a missing change: {owner}"
                );
            }
        }
    }

    #[test]
    fn reminders_do_not_steer_the_classification() {
        // "When you play this character, banish chosen item." is a template
        // hit; the parenthesized reminder must not change that.
        let classified = classify(
            "TEST",
            UnencodedAbilityKind::Triggered,
            "When you play this character, banish chosen item. (Banish means ...)",
            false,
        );
        assert!(matches!(classified, Classification::TemplateHit));
    }

    #[test]
    fn turn_boundary_wordings_route_to_the_turn_boundary_family() {
        // The measured turn-boundary prefixes leave the unowned bucket for
        // the family the all-sets probe assigned them to.
        let expected = Classification::Grammar {
            family: "turn-boundary",
            owner: Some("add-turn-boundary-triggers"),
        };
        for text in [
            "At the start of your turn, if you have a location in play, gain 1 lore.",
            "At the end of each opponent's turn, if they have more than 3 cards in their hand, they discard until they have 3 cards in their hand.",
            "During an opponent's turn, whenever one of your characters is banished, you may draw a card.",
            "During opponents' turns, whenever one of your characters is banished, you may return a character to their player's hand.",
        ] {
            assert_eq!(
                classify("TEST", UnencodedAbilityKind::Triggered, text, false),
                expected,
                "{text}"
            );
        }
    }

    #[test]
    fn your_turn_window_wordings_stay_out_of_the_turn_boundary_family() {
        // "During your turn" scopes the inner event trigger, not a boundary;
        // the inner wording's family owns it, so it must not route here.
        let classified = classify(
            "TEST",
            UnencodedAbilityKind::Triggered,
            "During your turn, whenever a card is put into your inkwell, this character gets +1 {S}.",
            false,
        );
        assert_ne!(
            classified,
            Classification::Grammar {
                family: "turn-boundary",
                owner: Some("add-turn-boundary-triggers")
            }
        );
    }

    #[test]
    fn unowned_families_are_visible() {
        let entries = classify_sets(&real_cards_dir(), &configured_sets()).expect("classify");
        let unowned: Vec<&str> = entries
            .iter()
            .filter_map(|entry| match &entry.class {
                Classification::Grammar { family, owner: None } => Some(*family),
                _ => None,
            })
            .collect();
        // Unowned families are the report's headline: they need new
        // changes, and the label shape is what the queue sync reads.
        assert!(unowned.iter().all(|family| !family.is_empty()));
    }
}
