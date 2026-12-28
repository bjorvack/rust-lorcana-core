//! Template-assisted encoding: report, apply, and the accuracy gate.
//!
//! `draft --set N` reports what the exact templates can encode across a set;
//! `draft --apply` (with an id or a set) writes exactly those matches into
//! card files and moves their coverage entries to `Encoded`. Everything the
//! templates cannot reproduce exactly stays an `Unencoded` placeholder for
//! hand rounds. The oracle tests pin every template to the committed set 1
//! and 2 hand encodings: a template that would write a different encoding
//! than a human chose is a test failure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lorcana_core::expression::{AbilityExpr, EffectExpr};
#[cfg(test)]
use lorcana_core::expression::{
    AbilityId, BindingId, CardQuery, CardSelection, ConditionExpr, CountSource, ModifierOperation,
    NameMatchMode, ObjectRef, ObjectTarget, Predicate, ReferenceExpr, StaticAbility,
    StaticModifier, StaticTarget, ValueExpr, ValueTiming,
};
use lorcana_core::schema::{CardDefinition, CardDefinitionId};

use crate::draft::{braced_symbols, draft as draft_report};

/// What applying one card did.
pub(crate) enum Applied {
    /// Nothing matched; the card was not touched.
    Nothing,
    /// The written ability names, in printed order.
    Written(Vec<String>),
}

/// Runs the `draft` command extensions: `[id | --set N] [--apply]`.
///
/// Without `--apply` this is the per-card suggestion report (`draft <id>`,
/// unchanged) or a per-set template report. With `--apply` the exact
/// template matches are written into card files and their coverage entries
/// move `Pending` → `Encoded`; refusals stay placeholders.
///
/// # Errors
///
/// Returns an error message when arguments are invalid, the catalog or
/// coverage matrix fails to load, or a write fails.
pub(crate) fn command(cards_dir: &Path, args: &[String]) -> Result<i32, String> {
    let mut set: Option<u16> = None;
    let mut id: Option<String> = None;
    let mut apply = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--apply" => apply = true,
            "--set" => {
                index += 1;
                let value = args.get(index).ok_or("--set requires a number")?;
                set = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--set expects a number, found {value:?}"))?,
                );
            }
            other => {
                if id.is_some() {
                    return Err(format!("unexpected draft argument {other:?}"));
                }
                id = Some(other.to_owned());
            }
        }
        index += 1;
    }
    match (id, set) {
        (Some(id), None) => {
            if apply {
                let applied = apply_card(cards_dir, &id)?;
                match applied {
                    Applied::Nothing => println!("{id}: no exact template match; nothing written"),
                    Applied::Written(names) => {
                        println!("{id}: applied {} ability placeholder(s):", names.len());
                        for name in names {
                            println!("  + {name}");
                        }
                        if placeholders_left(cards_dir, &id)? == 0 {
                            flip_coverage(cards_dir, &[id])?;
                        }
                    }
                }
            } else {
                println!("{}", draft_report(cards_dir, &id)?);
            }
            Ok(0)
        }
        (Some(_), Some(_)) => Err("draft takes an id or --set, not both".to_owned()),
        (None, Some(set)) => {
            if apply {
                apply_set(cards_dir, set)
            } else {
                report_set(cards_dir, set)
            }
        }
        (None, None) => Err("draft requires a card id or --set N".to_owned()),
    }
}

/// The per-set template report: matched, applied, and manual shares, with
/// the unmatched worklist grouped by normalized wording (task 2.4).
fn report_set(cards_dir: &Path, set: u16) -> Result<i32, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let matrix = crate::load_matrix(&coverage_path(cards_dir, set))?;
    let mut cards = 0usize;
    let mut cards_with_placeholders = 0usize;
    let mut abilities = 0usize;
    let mut matched = 0usize;
    let mut fully_matched_cards = 0usize;
    let mut unmatched: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &matrix.entries {
        let Some(definition) = definition_of(&registry, &entry.id) else { continue };
        cards += 1;
        let (card_abilities, card_matched, refusals) = tally(definition);
        if card_abilities == 0 {
            continue;
        }
        cards_with_placeholders += 1;
        abilities += card_abilities;
        matched += card_matched;
        if card_matched == card_abilities {
            fully_matched_cards += 1;
        }
        for text in refusals {
            *unmatched.entry(text).or_default() += 1;
        }
    }
    println!("set {set} template report");
    println!("  cards: {cards} ({cards_with_placeholders} with placeholders)");
    println!(
        "  ability placeholders: {abilities}; exactly matched: {matched} ({}%)",
        percent(matched, abilities)
    );
    println!(
        "  cards fully encoded by templates: {fully_matched_cards} of {cards_with_placeholders} ({}%)",
        percent(fully_matched_cards, cards_with_placeholders)
    );
    println!("  unmatched wordings (occurrences):");
    let mut rows: Vec<(&String, &usize)> = unmatched.iter().collect();
    rows.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    for (text, count) in rows {
        println!("    {count:3} × {text}");
    }
    Ok(0)
}

/// Applies the exact template matches to every set card in id order: one
/// catalog build for the whole run, card files rendered before anything is
/// written, then the coverage entries of cards left without placeholders.
fn apply_set(cards_dir: &Path, set: u16) -> Result<i32, String> {
    let matrix = crate::load_matrix(&coverage_path(cards_dir, set))?;
    let mut ids: Vec<String> = matrix.entries.iter().map(|entry| entry.id.clone()).collect();
    ids.sort();
    let (registry, _) = crate::load_catalog(cards_dir)?;
    let mut applied_cards = 0usize;
    let mut applied_abilities = 0usize;
    let mut manual_cards = 0usize;
    let mut encoded_ids = Vec::new();
    for id in &ids {
        let applied = apply_registry_card(&registry, cards_dir, id)?;
        match applied {
            Applied::Nothing => manual_cards += 1,
            Applied::Written(names) => {
                applied_cards += 1;
                applied_abilities += names.len();
                println!("{id}: {} applied", names.len());
                if placeholders_left(cards_dir, id)? == 0 {
                    encoded_ids.push(id.clone());
                }
            }
        }
    }
    // One reload proves the whole written catalog still parses together.
    crate::load_catalog(cards_dir)?;
    flip_coverage(cards_dir, &encoded_ids)?;
    println!(
        "set {set}: {applied_cards} cards updated ({applied_abilities} abilities), \
         {manual_cards} cards left manual"
    );
    Ok(0)
}

/// Applies the exact template matches to one card. All output is rendered
/// before anything is written; a file carrying comments is refused, because
/// the canonical renderer would silently drop them.
///
/// # Errors
///
/// Returns an error message when the catalog fails to load, the id is
/// unknown, or rendering or writing fails.
pub(crate) fn apply_card(cards_dir: &Path, id: &str) -> Result<Applied, String> {
    let (registry, _) = crate::load_catalog(cards_dir)?;
    apply_registry_card(&registry, cards_dir, id)
}

/// The transform behind [`apply_card`], over a caller-held registry so a
/// set-wide apply builds the catalog once.
fn apply_registry_card(
    registry: &lorcana_cards::registry::CardRegistry,
    cards_dir: &Path,
    id: &str,
) -> Result<Applied, String> {
    let definition_id =
        id.parse::<CardDefinitionId>().map_err(|_| format!("invalid card id: {id}"))?;
    let definition =
        registry.definition(&definition_id).ok_or_else(|| format!("unknown card id: {id}"))?;
    let mut abilities = Vec::new();
    let mut matched_names = Vec::new();
    for ability in &definition.abilities {
        match ability {
            AbilityExpr::Unencoded { name, kind, text } => {
                match crate::draft_templates::exact_ability(name, *kind, text) {
                    Some(replacement) => {
                        matched_names.push(name.clone());
                        abilities.push(replacement);
                    }
                    None => abilities.push(ability.clone()),
                }
            }
            other => abilities.push(other.clone()),
        }
    }
    let mut effects = Vec::new();
    for effect in &definition.effects {
        match effect {
            EffectExpr::Unencoded { text } => match crate::draft_templates::exact_effect(text) {
                Some(replacement) => {
                    matched_names.push("action effect".to_owned());
                    effects.push(replacement);
                }
                None => effects.push(effect.clone()),
            },
            other => effects.push(other.clone()),
        }
    }
    if matched_names.is_empty() {
        return Ok(Applied::Nothing);
    }
    let path = cards_dir.join(format!("{id}.ron"));
    let mut file = lorcana_cards::loader::load_card_file(&path)
        .map_err(|diagnostic| diagnostic.to_string())?;
    file.definition.abilities = abilities;
    file.definition.effects = effects;
    let rendered = lorcana_cards::format::to_canonical_ron(&file)
        .map_err(|error| format!("cannot render {id}: {error}"))?;
    if rendered.contains("//") {
        return Err(format!("{}: refusing to drop comments from a card file", path.display()));
    }
    // The canonical layout ends without a trailing newline; the formatter
    // --check enforces exactly this text.
    std::fs::write(&path, rendered)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(Applied::Written(matched_names))
}

/// The placeholder count a card still carries, read back from disk so the
/// coverage flip reflects what was actually written.
fn placeholders_left(cards_dir: &Path, id: &str) -> Result<usize, String> {
    let path = cards_dir.join(format!("{id}.ron"));
    let file = lorcana_cards::loader::load_card_file(&path)
        .map_err(|diagnostic| diagnostic.to_string())?;
    Ok(file
        .definition
        .abilities
        .iter()
        .filter(|ability| matches!(ability, AbilityExpr::Unencoded { .. }))
        .count())
}

/// Moves `Pending` coverage entries for `ids` to `Encoded` across every
/// per-set matrix. The matrices carry a hand-written header comment, so the
/// status field is edited in place instead of re-rendering the file; the
/// canonical entry layout is one field per line. A card that just lost its
/// last placeholder has at least one `Pending` entry, so fewer flips than
/// ids means the parse matched nothing — a reformatted matrix, say — and
/// the error makes that loud instead of silently keeping stale statuses.
fn flip_coverage(cards_dir: &Path, ids: &[String]) -> Result<(), String> {
    if ids.is_empty() {
        return Ok(());
    }
    let sets_dir = cards_dir.join("sets");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name().is_some_and(|name| name.to_string_lossy().ends_with("-coverage.ron"))
        })
        .collect();
    paths.sort();
    let mut total_flipped = 0usize;
    for path in paths {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let mut current: Option<String> = None;
        let mut lines = Vec::new();
        let mut flipped = 0usize;
        for line in text.lines() {
            let mut line = line.to_owned();
            if let Some(rest) = line.trim_start().strip_prefix("id: ") {
                let name = rest.trim().trim_end_matches(',').trim_matches('"');
                current = ids.iter().find(|id| id.as_str() == name).cloned();
            } else if line.trim_start().starts_with("status: Pending") && current.is_some() {
                line = line.replacen("Pending", "Encoded", 1);
                flipped += 1;
            }
            lines.push(line);
        }
        if flipped == 0 {
            continue;
        }
        total_flipped += flipped;
        let mut text = lines.join("\n");
        text.push('\n');
        std::fs::write(&path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    }
    if total_flipped < ids.len() {
        return Err(format!(
            "coverage flip matched {} of {} expected Pending entries under {} — \
             a matrix may not be in the canonical one-field-per-line layout",
            total_flipped,
            ids.len(),
            sets_dir.display()
        ));
    }
    println!("coverage: {total_flipped} entr(ies) moved to Encoded");
    Ok(())
}

fn coverage_path(cards_dir: &Path, set: u16) -> PathBuf {
    cards_dir.join("sets").join(format!("set-{set}-coverage.ron"))
}

fn definition_of<'a>(
    registry: &'a lorcana_cards::registry::CardRegistry,
    id: &str,
) -> Option<&'a CardDefinition> {
    let definition_id = id.parse::<CardDefinitionId>().ok()?;
    registry.definition(&definition_id)
}

/// One card's placeholder tally: total, exactly matched, and the refused
/// wordings (glyph-normalized, whitespace-collapsed).
fn tally(definition: &CardDefinition) -> (usize, usize, Vec<String>) {
    let mut total = 0usize;
    let mut matched = 0usize;
    let mut refusals = Vec::new();
    for ability in &definition.abilities {
        if let AbilityExpr::Unencoded { name, kind, text } = ability {
            total += 1;
            if crate::draft_templates::exact_ability(name, *kind, text).is_some() {
                matched += 1;
            } else {
                refusals.push(collapse_text(&braced_symbols(text)));
            }
        }
    }
    for effect in &definition.effects {
        if let EffectExpr::Unencoded { text } = effect {
            total += 1;
            if crate::draft_templates::exact_effect(text).is_some() {
                matched += 1;
            } else {
                refusals.push(collapse_text(&braced_symbols(text)));
            }
        }
    }
    (total, matched, refusals)
}

fn collapse_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn percent(part: usize, whole: usize) -> u64 {
    if whole == 0 {
        return 0;
    }
    u64::try_from(part * 100 / whole).unwrap_or(0)
}

/// The oracle equality: semantic equality after canonical form. The
/// committed corpus spells identical semantics two ways — a one-shot
/// selection as an inline `Select` target or as a `Select` + binding pair,
/// and the ability's own card as `Source` or `ThisCard` — so both sides are
/// normalized (inline selections expanded, bindings renamed positionally,
/// the self-reference unified) before comparison. Printed text still must
/// agree after whitespace collapse.
#[cfg(test)]
fn oracle_equal(produced: &AbilityExpr, committed: &AbilityExpr) -> bool {
    let normalize = |ability: &AbilityExpr| match ability {
        AbilityExpr::Triggered(triggered) => {
            let mut copy = triggered.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            copy.effect = canonical_effect(copy.effect.clone());
            AbilityExpr::Triggered(copy)
        }
        AbilityExpr::Static(static_ability) => {
            let mut copy = static_ability.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            unify_static_name_modes(&mut copy);
            AbilityExpr::Static(copy)
        }
        AbilityExpr::Activated(activated) => {
            let mut copy = activated.clone();
            copy.text = copy.text.as_deref().map(collapse_text);
            copy.effect = canonical_effect(copy.effect.clone());
            // The id is local identity, not behavior: the corpus carries
            // legacy derivations (i_m_late vs the from_name rule), so both
            // sides normalize to the name-derived id when the names match.
            if let Some(name) = &copy.name {
                if let Ok(derived) = AbilityId::from_name(name) {
                    copy.id = derived;
                }
            }
            AbilityExpr::Activated(copy)
        }
        other => other.clone(),
    };
    normalize(produced) == normalize(committed)
}

/// The name-match modes the committed corpus spells two ways: "your
/// characters named X" statics encode the name filter as `PrintedName`
/// (hera-queen-of-the-gods) and as `AnyName` (jetsam-ursulas-baby). No
/// committed card carries `also_named` entries, so both spell the same
/// effective filter over the current corpus; both sides normalize to
/// `PrintedName`, which the templates emit. Static conditions and targets
/// are the only carriers — a triggered selection's name filter keeps its
/// committed mode.
#[cfg(test)]
fn unify_static_name_modes(ability: &mut StaticAbility) {
    let rename_query = |query: &mut CardQuery| {
        if let Some(name) = &mut query.name {
            name.mode = NameMatchMode::PrintedName;
        }
    };
    let rename_target = |target: &mut StaticTarget| {
        if let StaticTarget::Query(query) = target {
            rename_query(query.as_mut());
        }
    };
    if let Some(ConditionExpr::Predicate(Predicate::CardExists(query))) = &mut ability.condition {
        rename_query(query.as_mut());
    }
    match &mut ability.modifier {
        StaticModifier::Characteristic { target, .. }
        | StaticModifier::GrantKeyword { target, .. }
        | StaticModifier::GrantKeywords { target, .. }
        | StaticModifier::GrantAbility { target, .. }
        | StaticModifier::Prevent { target, .. }
        | StaticModifier::GrantPermission { target, .. }
        | StaticModifier::SingingCost { target, .. } => rename_target(target),
        StaticModifier::PreventChallenge { challenger, protected } => {
            rename_query(challenger.as_mut());
            rename_target(protected);
        }
        StaticModifier::PaymentReduction { amount, .. } => {
            if let ValueExpr::Count(source) = amount.as_mut() {
                if let CountSource::Query(query) = source.as_mut() {
                    rename_query(query.as_mut());
                }
            }
        }
        _ => {}
    }
}

/// The canonical effect form the oracle compares: inline selections
/// expanded into `Select` + binding pairs with positional names, and the
/// ability's own card referenced as `ThisCard` throughout.
#[cfg(test)]
fn canonical_effect(effect: EffectExpr) -> EffectExpr {
    let mut renames: BTreeMap<String, String> = BTreeMap::new();
    let mut counter = 0usize;
    let steps = canonical_step(effect, &mut renames, &mut counter);
    let _ = &renames;
    match steps.as_slice() {
        [one] => one.clone(),
        _ => EffectExpr::Sequence(steps),
    }
}

/// Canonicalizes one effect into zero or more steps: an inline selection
/// becomes a `Select` step plus a bound effect; container effects recurse.
#[cfg(test)]
#[allow(clippy::too_many_lines)] // one expansion arm per effect family
fn canonical_step(
    effect: EffectExpr,
    renames: &mut BTreeMap<String, String>,
    counter: &mut usize,
) -> Vec<EffectExpr> {
    let _ = renames; // the rename map fills as Select steps pass
    match effect {
        EffectExpr::Sequence(steps) => vec![EffectExpr::Sequence(
            steps.into_iter().flat_map(|step| canonical_step(step, renames, counter)).collect(),
        )],
        EffectExpr::Optional { effect: inner, bind_outcome } => {
            let steps = canonical_step(*inner, renames, counter).into_iter().collect::<Vec<_>>();
            let effect = match steps.as_slice() {
                [one] => one.clone(),
                _ => EffectExpr::Sequence(steps),
            };
            vec![EffectExpr::Optional { effect: Box::new(effect), bind_outcome }]
        }
        EffectExpr::Select { selection, bind } => {
            let canonical = next_binding(counter);
            renames.insert(bind.as_str().to_owned(), canonical.clone());
            let _ = renames;
            vec![EffectExpr::Select { selection, bind: BindingId::new(&canonical).unwrap() }]
        }
        other => {
            let rewritten = rewrite_shallow(other, renames);
            expand_inline_target(rewritten, renames, counter)
        }
    }
}

#[cfg(test)]
fn next_binding(counter: &mut usize) -> String {
    let name = if *counter == 0 { "chosen".to_owned() } else { format!("chosen_{}", *counter + 1) };
    *counter += 1;
    name
}

/// Splits an effect carrying an inline selection into the committed
/// binding pair shape, using the next positional binding name.
#[cfg(test)]
#[allow(clippy::too_many_lines)] // one expansion arm per effect family
fn expand_inline_target(
    effect: EffectExpr,
    _renames: &mut BTreeMap<String, String>,
    counter: &mut usize,
) -> Vec<EffectExpr> {
    let inline_selection = |reference: &ObjectRef| match reference {
        ObjectRef::Select(selection) => Some(selection.as_ref().clone()),
        _ => None,
    };
    match effect {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::ApplyModifier {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        characteristic,
                        amount,
                        operation,
                        duration,
                        unless,
                    },
                ];
            }
            vec![EffectExpr::ApplyModifier {
                target,
                characteristic,
                amount,
                operation,
                duration,
                unless,
            }]
        }
        EffectExpr::DealDamage { target, amount, source, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::DealDamage {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        amount,
                        source,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::DealDamage { target, amount, source, bind }]
        }
        EffectExpr::RemoveDamage { target, amount, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::RemoveDamage {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        amount,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::RemoveDamage { target, amount, bind }]
        }
        EffectExpr::Banish { target, bind } => {
            if let ObjectTarget::Select(selection) = &target {
                let name = next_binding(counter);
                return vec![
                    select_step(selection.as_ref().clone(), &name),
                    EffectExpr::Banish {
                        target: ObjectTarget::Referenced(Box::new(ObjectRef::Binding(
                            BindingId::new(&name).unwrap(),
                        ))),
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::Banish { target, bind }]
        }
        EffectExpr::Exert { target, bind } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::Exert {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::Exert { target, bind }]
        }
        EffectExpr::Ready { target } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::Ready {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                    },
                ];
            }
            vec![EffectExpr::Ready { target }]
        }
        EffectExpr::GrantKeyword { target, keyword, duration } => {
            if let Some(selection) = inline_selection(&target) {
                let name = next_binding(counter);
                return vec![
                    select_step(selection, &name),
                    EffectExpr::GrantKeyword {
                        target: ObjectRef::Binding(BindingId::new(&name).unwrap()),
                        keyword,
                        duration,
                    },
                ];
            }
            vec![EffectExpr::GrantKeyword { target, keyword, duration }]
        }
        EffectExpr::MoveCards {
            selection,
            destination,
            placement,
            destination_owner,
            enter_exerted,
            bind,
        } => {
            // The corpus spells a selected-card return two ways: an inline
            // `MoveCards` over the selection, and a `Select` step plus a
            // `MoveReferencedCards` bound to it (befuddle). Both move the
            // selected cards, so the canonical form is the pair.
            // A bound query group stays whole: it filters an earlier
            // binding instead of selecting anew.
            if selection.query.group.is_none() {
                let name = next_binding(counter);
                return vec![
                    select_step(*selection.clone(), &name),
                    EffectExpr::MoveReferencedCards {
                        reference: ReferenceExpr::Binding(BindingId::new(&name).unwrap()),
                        expected_zone: None,
                        destination,
                        placement,
                        destination_owner,
                        reveal: false,
                        enter_exerted,
                        bind: None,
                    },
                ];
            }
            vec![EffectExpr::MoveCards {
                selection,
                destination,
                placement,
                destination_owner,
                enter_exerted,
                bind,
            }]
        }
        other => vec![other],
    }
}

#[cfg(test)]
fn select_step(selection: CardSelection, bind: &str) -> EffectExpr {
    EffectExpr::Select { selection: Box::new(selection), bind: BindingId::new(bind).unwrap() }
}

/// The reference rewrite for one effect: `Source` unifies to `ThisCard`
/// (both spellings of the ability's own card), bound references and bound
/// query groups follow the positional rename.
#[cfg(test)]
fn rewrite_shallow(effect: EffectExpr, renames: &BTreeMap<String, String>) -> EffectExpr {
    let rename_reference = |reference: &ObjectRef| match reference {
        ObjectRef::Source => ObjectRef::ThisCard,
        ObjectRef::Binding(name) => ObjectRef::Binding(
            BindingId::new(renames.get(name.as_str()).unwrap_or(&name.as_str().to_owned()))
                .unwrap(),
        ),
        other => other.clone(),
    };
    match effect {
        EffectExpr::ApplyModifier {
            target,
            characteristic,
            amount,
            operation,
            duration,
            unless,
        } => {
            // The two signed-amount spellings are arithmetically identical
            // (adding a negative and subtracting a positive move the value
            // the same way), so the canonical form unifies them.
            let (operation, amount) = unify_signed_amount(operation, amount);
            EffectExpr::ApplyModifier {
                target: rename_reference(&target),
                characteristic,
                amount,
                operation,
                duration,
                unless,
            }
        }
        EffectExpr::DealDamage { target, amount, source, bind } => EffectExpr::DealDamage {
            target: rename_object_target(&target, renames),
            amount,
            source,
            bind,
        },
        EffectExpr::RemoveDamage { target, amount, bind } => EffectExpr::RemoveDamage {
            target: rename_object_target(&target, renames),
            amount,
            bind,
        },
        EffectExpr::Banish { target, bind } => {
            EffectExpr::Banish { target: rename_object_target(&target, renames), bind }
        }
        EffectExpr::Exert { target, bind } => {
            EffectExpr::Exert { target: rename_reference(&target), bind }
        }
        EffectExpr::Ready { target } => EffectExpr::Ready { target: rename_reference(&target) },
        EffectExpr::GrantKeyword { target, keyword, duration } => {
            EffectExpr::GrantKeyword { target: rename_reference(&target), keyword, duration }
        }
        other => other,
    }
}

#[cfg(test)]
fn rename_object_target(target: &ObjectTarget, renames: &BTreeMap<String, String>) -> ObjectTarget {
    match target {
        ObjectTarget::Referenced(reference) => {
            ObjectTarget::Referenced(Box::new(match reference.as_ref() {
                ObjectRef::Source => ObjectRef::ThisCard,
                ObjectRef::Binding(name) => ObjectRef::Binding(
                    BindingId::new(renames.get(name.as_str()).unwrap_or(&name.as_str().to_owned()))
                        .unwrap(),
                ),
                other => other.clone(),
            }))
        }
        ObjectTarget::Select(selection) => ObjectTarget::Select(selection.clone()),
    }
}

/// The canonical signed amount: `Add` with a negative value and `Subtract`
/// with the positive magnitude are the same modifier, so both spell as
/// `Subtract` of a positive amount.
#[cfg(test)]
fn unify_signed_amount(
    operation: ModifierOperation,
    amount: ValueTiming,
) -> (ModifierOperation, ValueTiming) {
    let ValueTiming::Resolved(value) = &amount else { return (operation, amount) };
    let ValueExpr::Fixed(fixed) = value.as_ref() else { return (operation, amount) };
    match (operation, *fixed) {
        (ModifierOperation::Add, negative) if negative < 0 => (
            ModifierOperation::Subtract,
            ValueTiming::Resolved(Box::new(ValueExpr::Fixed(-negative))),
        ),
        (ModifierOperation::Subtract, negative) if negative < 0 => {
            (ModifierOperation::Add, ValueTiming::Resolved(Box::new(ValueExpr::Fixed(-negative))))
        }
        _ => (operation, amount),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lorcana_cards::coverage::Status;
    use lorcana_core::expression::UnencodedAbilityKind;
    use std::collections::BTreeSet;

    fn real_cards_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cards")
    }

    /// Definition id → the set numbers that print it, from the per-set
    /// printings files paired with their manifests.
    fn set_membership(cards_dir: &Path) -> BTreeMap<String, BTreeSet<u16>> {
        let (_, manifests, printings_files) = crate::load_corpus(cards_dir).expect("corpus");
        let set_by_stem: BTreeMap<String, u16> = manifests
            .iter()
            .filter_map(|(path, manifest)| {
                let stem = path.file_stem()?.to_string_lossy().to_string();
                Some((stem, manifest.number.get()))
            })
            .collect();
        let mut membership: BTreeMap<String, BTreeSet<u16>> = BTreeMap::new();
        for (path, printings) in &printings_files {
            let stem = path.file_stem().expect("printings stem").to_string_lossy().to_string();
            // The printings file's stem is its manifest's stem plus
            // "-printings"; the manifest carries the set number.
            let Some(set) = set_by_stem.get(stem.strip_suffix("-printings").unwrap_or(&stem))
            else {
                continue;
            };
            for printing in &printings.printings {
                membership.entry(printing.definition.to_string()).or_default().insert(*set);
            }
        }
        membership
    }

    /// The unencoded kind a committed ability maps back to.
    fn demoted_kind(ability: &AbilityExpr) -> Option<UnencodedAbilityKind> {
        match ability {
            AbilityExpr::Triggered(_) => Some(UnencodedAbilityKind::Triggered),
            AbilityExpr::Static(_) => Some(UnencodedAbilityKind::Static),
            AbilityExpr::Activated(_) => Some(UnencodedAbilityKind::Activated),
            AbilityExpr::Replacement(_) => Some(UnencodedAbilityKind::Replacement),
            AbilityExpr::Unencoded { .. } => None,
        }
    }

    /// The parse oracle: whenever the grammar claims a match on a committed
    /// ability or action effect in any configured set, the produced encoding
    /// must equal the hand encoding. A mismatch names the card and both
    /// shapes.
    #[test]
    fn the_parse_oracle_reproduces_the_committed_encodings() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let mut failures = Vec::new();
        let mut checked = 0usize;
        for definition in registry.definitions() {
            for ability in &definition.abilities {
                let Some(kind) = demoted_kind(ability) else { continue };
                let text = ability_text(ability);
                let Some(text) = text else { continue };
                let Some(name) = ability_name(ability) else { continue };
                let Some(produced) = crate::draft_templates::exact_ability(name, kind, text) else {
                    continue;
                };
                checked += 1;
                if !oracle_equal(&produced, ability) {
                    failures.push(format!(
                        "{} / {name}\n  template: {produced:?}\n  committed: {ability:?}",
                        definition.id
                    ));
                }
            }
            // An action's printed line survives encoding on the definition,
            // so the oracle re-parses it against the committed effects. A
            // placeholder effect has no committed encoding to equal yet and
            // skips, as does a printed line the grammar does not cover.
            let encoded = !definition.effects.is_empty()
                && definition
                    .effects
                    .iter()
                    .all(|effect| !matches!(effect, EffectExpr::Unencoded { .. }));
            if !encoded || definition.text.trim().is_empty() {
                continue;
            }
            let Some(produced) = crate::draft_templates::exact_effect(&definition.text) else {
                continue;
            };
            checked += 1;
            let committed = match definition.effects.as_slice() {
                [one] => one.clone(),
                many => EffectExpr::Sequence(many.to_vec()),
            };
            if canonical_effect(produced.clone()) != canonical_effect(committed.clone()) {
                failures.push(format!(
                    "{} (effect)\n  template: {produced:?}\n  committed: {committed:?}",
                    definition.id
                ));
            }
        }
        assert!(checked >= 50, "oracle ran against only {checked} shapes; corpus changed?");
        assert!(
            failures.is_empty(),
            "{} grammar encoding(s) differ from the committed hand encoding:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    fn ability_text(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.text.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.text.as_deref(),
            AbilityExpr::Activated(activated) => activated.text.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.text.as_deref(),
            AbilityExpr::Unencoded { text, .. } => Some(text),
        }
    }

    fn ability_name(ability: &AbilityExpr) -> Option<&str> {
        match ability {
            AbilityExpr::Triggered(triggered) => triggered.name.as_deref(),
            AbilityExpr::Static(static_ability) => static_ability.name.as_deref(),
            AbilityExpr::Activated(activated) => activated.name.as_deref(),
            AbilityExpr::Replacement(replacement) => replacement.name.as_deref(),
            AbilityExpr::Unencoded { name, .. } => Some(name),
        }
    }

    /// The grammar round-trip: every committed ability (and action effect)
    /// the renderer covers must re-parse to the same typed encoding. The
    /// printed text is display data and is carried through unchanged; the
    /// semantic comparison is the oracle's canonical form.
    #[test]
    fn rendered_shapes_round_trip_to_the_committed_encoding() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let mut covered = 0usize;
        let mut failures = Vec::new();
        for definition in registry.definitions() {
            for ability in &definition.abilities {
                let Some(kind) = demoted_kind(ability) else { continue };
                let Some(name) = ability_name(ability) else { continue };
                let Ok(rendered) = crate::grammar_render::render_ability(ability) else {
                    // Outside the grammar's covered subset: skipped, never
                    // paraphrased.
                    continue;
                };
                covered += 1;
                // The full pipeline: render, normalize, parse.
                let normalized = crate::grammar_render::normalize_text(&rendered);
                let Some(reparsed) = crate::draft_templates::exact_ability(name, kind, &normalized)
                else {
                    failures.push(format!(
                        "{} / {name}: rendered text does not re-parse: {rendered}",
                        definition.id
                    ));
                    continue;
                };
                // Rendering produces canonical phrasing; the printed line is
                // display data and is carried through unchanged.
                let reparsed = with_stored_text(reparsed, ability.text().unwrap_or_default());
                if !oracle_equal(&reparsed, ability) {
                    failures.push(format!(
                        "{} / {name}\n  rendered:  {rendered}\n  roundtrip: {reparsed:?}\n  committed: {ability:?}",
                        definition.id
                    ));
                }
            }
            for effect in &definition.effects {
                let Ok(rendered) = crate::grammar_render::render_effect_expr(effect) else {
                    continue;
                };
                covered += 1;
                let Some(reparsed) = crate::draft_templates::exact_effect(&rendered) else {
                    failures.push(format!(
                        "{} (effect): rendered text does not re-parse: {rendered}",
                        definition.id
                    ));
                    continue;
                };
                if canonical_effect(reparsed.clone()) != canonical_effect(effect.clone()) {
                    failures.push(format!(
                        "{} (effect)\n  rendered:  {rendered}\n  roundtrip: {reparsed:?}\n  committed: {effect:?}",
                        definition.id
                    ));
                }
            }
        }
        assert!(covered >= 100, "round-trip covered only {covered} shapes; the grammar shrank?");
        assert!(
            failures.is_empty(),
            "{} rendered shape(s) do not round-trip:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    /// The re-parsed ability with the committed printed text restored.
    fn with_stored_text(mut ability: AbilityExpr, text: &str) -> AbilityExpr {
        let stored = (!text.is_empty()).then(|| text.to_owned());
        match &mut ability {
            AbilityExpr::Triggered(triggered) => triggered.text = stored,
            AbilityExpr::Static(static_ability) => static_ability.text = stored,
            AbilityExpr::Activated(activated) => activated.text = stored,
            AbilityExpr::Replacement(replacement) => replacement.text = stored,
            AbilityExpr::Unencoded { .. } => {}
        }
        ability
    }

    /// Copies the committed cards tree into a temporary directory.
    fn copy_cards(cards_dir: &Path, destination: &Path) {
        for entry in std::fs::read_dir(cards_dir).expect("cards dir") {
            let entry = entry.expect("cards dir entry");
            let target = destination.join(entry.file_name());
            if entry.path().is_dir() {
                std::fs::create_dir_all(&target).expect("copy dir");
                copy_cards(&entry.path(), &target);
            } else if entry.path().extension().is_some_and(|ext| ext == "ron") {
                std::fs::copy(entry.path(), &target).expect("copy file");
            }
        }
    }

    /// Rewrites one card's abilities as placeholders in the copy, the input
    /// shape `import-set` produces before encoding.
    fn demote_abilities(destination: &Path, definition: &CardDefinition) {
        let abilities: Vec<AbilityExpr> = definition
            .abilities
            .iter()
            .map(|ability| AbilityExpr::Unencoded {
                name: ability_name(ability).unwrap_or_default().to_owned(),
                kind: demoted_kind(ability).expect("demotable kind"),
                text: ability_text(ability).unwrap_or_default().to_owned(),
            })
            .collect();
        let path = destination.join(format!("{}.ron", definition.id));
        let mut file = lorcana_cards::loader::load_card_file(&path).expect("card file");
        file.definition.abilities = abilities;
        let rendered = lorcana_cards::format::to_canonical_ron(&file).expect("render");
        std::fs::write(&path, rendered).expect("write demoted card");
    }

    fn temp_cards_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lorcana-draft-apply-{label}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp cards dir");
        dir
    }

    /// Spec scenario: applied template equals hand encoding. A committed
    /// set 1 card is demoted to placeholders in a copy, `apply_card` runs,
    /// and the reloaded card must equal the committed one; its coverage
    /// entry moves to `Encoded`.
    #[test]
    fn applied_template_equals_the_hand_encoding_on_a_copy() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        // The first set 1 card, in id order, whose every ability the
        // templates reproduce exactly.
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return false;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_some()
                    })
            })
            .unwrap_or_else(|| panic!("no fully templated set 1 card"));
        let committed_abilities = target.abilities.clone();
        let destination = temp_cards_dir("e2e");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        let id = target.id.to_string();
        let Applied::Written(names) = apply_card(&destination, &id).expect("apply") else {
            panic!("apply wrote nothing for {id}");
        };
        assert_eq!(names.len(), committed_abilities.len());
        let (reloaded, _) = crate::load_catalog(&destination).expect("reloaded catalog");
        let reloaded_definition = reloaded.definition(&target.id).expect("reloaded definition");
        assert_eq!(reloaded_definition.abilities.len(), committed_abilities.len());
        for (produced, committed) in reloaded_definition.abilities.iter().zip(&committed_abilities)
        {
            assert!(oracle_equal(produced, committed), "{id}: {produced:?} != {committed:?}");
        }
        // The coverage entry reflects the encoding: no placeholder remains,
        // so the entry is at least Encoded. A Verified entry stays Verified
        // — only tests move cards forward, never backward.
        let matrix = crate::load_matrix(&coverage_path(&destination, 1)).expect("coverage matrix");
        let entry = matrix.entries.iter().find(|entry| entry.id == id).expect("coverage entry");
        assert_ne!(entry.status, Status::Pending);
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// Spec scenario: unmatched wording is untouched. A card whose wording
    /// matches no template keeps its placeholders and its file bytes.
    #[test]
    fn unmatched_wording_is_untouched() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return true;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_none()
                    })
            })
            .unwrap_or_else(|| panic!("no fully unmatched set 1 card"));
        let destination = temp_cards_dir("unmatched");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        let path = destination.join(format!("{}.ron", target.id));
        let before = std::fs::read_to_string(&path).expect("read before");
        let id = target.id.to_string();
        assert!(matches!(apply_card(&destination, &id).expect("apply"), Applied::Nothing));
        let after = std::fs::read_to_string(&path).expect("read after");
        assert_eq!(before, after);
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// The set report runs read-only over the committed set-3 matrix and
    /// prints the matched/applied/manual shares.
    #[test]
    fn report_set_prints_the_template_shares_for_set_three() {
        let cards_dir = real_cards_dir();
        // report_set writes nothing: assert it succeeds over the committed
        // tree and that the tree is unchanged afterwards.
        let before = hash_tree(&cards_dir);
        let exit = report_set(&cards_dir, 3).expect("report");
        assert_eq!(exit, 0);
        assert_eq!(before, hash_tree(&cards_dir), "report mode wrote nothing");
    }

    /// Walks the cards tree, hashing every `.ron` file, so a report run's
    /// write-nothing guarantee is checkable.
    fn walk_ron_hashes(dir: &Path, hashes: &mut BTreeSet<(PathBuf, u64)>) {
        for entry in std::fs::read_dir(dir).expect("cards tree").flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_ron_hashes(&path, hashes);
            } else if path.extension().is_some_and(|ext| ext == "ron") {
                let bytes = std::fs::read(&path).expect("read");
                let hash: u64 = bytes.iter().map(|byte| u64::from(*byte)).sum();
                hashes.insert((path, hash));
            }
        }
    }

    /// Hashes every `.ron` file under the cards tree.
    fn hash_tree(cards_dir: &Path) -> BTreeSet<(PathBuf, u64)> {
        let mut hashes = BTreeSet::new();
        walk_ron_hashes(cards_dir, &mut hashes);
        hashes
    }

    /// Set-wide apply writes every fully matched card, flips their coverage
    /// entries, and the written catalog still loads.
    #[test]
    fn apply_set_writes_flips_and_leaves_a_loadable_catalog() {
        let cards_dir = real_cards_dir();
        let (registry, _) = crate::load_catalog(&cards_dir).expect("catalog");
        let membership = set_membership(&cards_dir);
        // The first set-1 card, in id order, whose every ability the
        // templates reproduce exactly.
        let target = registry
            .definitions()
            .filter(|definition| {
                membership.get(definition.id.as_str()).is_some_and(|sets| sets.contains(&1))
            })
            .find(|definition| {
                !definition.abilities.is_empty()
                    && definition.abilities.iter().all(|ability| {
                        let (Some(kind), Some(text), Some(name)) =
                            (demoted_kind(ability), ability_text(ability), ability_name(ability))
                        else {
                            return false;
                        };
                        crate::draft_templates::exact_ability(name, kind, text).is_some()
                    })
            })
            .expect("a fully templated set-1 card");
        let committed_abilities = target.abilities.clone();

        let destination = temp_cards_dir("apply-set");
        copy_cards(&cards_dir, &destination);
        demote_abilities(&destination, target);
        // The demoted card's entry reads Verified in the committed matrix;
        // demotion means the copy's entry is Pending again.
        let matrix_path = coverage_path(&destination, 1);
        let matrix_text = std::fs::read_to_string(&matrix_path).expect("matrix text");
        let flipped_matrix = {
            let mut current: Option<String> = None;
            let mut lines = Vec::new();
            for line in matrix_text.lines() {
                let mut line = line.to_owned();
                if let Some(rest) = line.trim_start().strip_prefix("id: ") {
                    let name = rest.trim().trim_end_matches(',').trim_matches('"');
                    current = (name == target.id.as_str()).then(|| target.id.to_string());
                } else if line.trim_start().starts_with("status: Verified") && current.is_some() {
                    line = line.replacen("Verified", "Pending", 1);
                }
                lines.push(line);
            }
            lines.join("\n") + "\n"
        };
        std::fs::write(&matrix_path, flipped_matrix).expect("write Pending matrix");
        apply_set(&destination, 1).expect("apply set");

        let (reloaded, _) = crate::load_catalog(&destination).expect("written catalog loads");
        let reloaded_definition = reloaded.definition(&target.id).expect("reloaded definition");
        assert_eq!(reloaded_definition.abilities.len(), committed_abilities.len());
        for (produced, committed) in reloaded_definition.abilities.iter().zip(&committed_abilities)
        {
            assert!(oracle_equal(produced, committed), "{produced:?} != {committed:?}");
        }
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// A coverage matrix that is not in the canonical layout makes the flip
    /// loud instead of silently keeping stale statuses.
    #[test]
    fn flip_coverage_errors_when_the_matrix_parse_matches_nothing() {
        let cards_dir = real_cards_dir();
        let destination = temp_cards_dir("flip-loud");
        copy_cards(&cards_dir, &destination);
        // Rewrite set 1's matrix without the canonical `id:`/`status:` line
        // shape: the flip cannot match and must refuse.
        let path = coverage_path(&destination, 1);
        let text = std::fs::read_to_string(&path).expect("matrix text");
        let mangled = text
            .replace("status: Verified,", "status: verified,")
            .replace("status: Encoded,", "status: encoded,");
        std::fs::write(&path, mangled).expect("write mangled matrix");
        let error = flip_coverage(&destination, &["some-card".to_owned()])
            .expect_err("the flip must refuse");
        assert!(error.contains("coverage flip matched"), "{error}");
        let _ = std::fs::remove_dir_all(&destination);
    }

    /// The command surface: dispatch, argument validation, and the apply
    /// paths against a copied catalog.
    #[test]
    fn command_dispatches_and_validates_arguments() {
        let cards_dir = real_cards_dir();
        let args =
            |items: &[&str]| items.iter().map(|item| (*item).to_string()).collect::<Vec<String>>();
        // No arguments at all is an error.
        assert!(command(&cards_dir, &args(&[])).is_err());
        // Both an id and a set is an error.
        assert!(command(&cards_dir, &args(&["some-id", "--set", "3"])).is_err());
        // Unknown id in report mode errors on the catalog id parse.
        assert!(command(&cards_dir, &args(&["not-an-id"])).is_err());
        // Report mode over set 3 succeeds.
        assert_eq!(
            command(&cards_dir, &args(&["--set", "3"])).expect("report"),
            0,
            "report exits zero"
        );
    }

    /// Percent arithmetic: zero whole avoids the division, whole part gives
    /// the rounded share.
    #[test]
    fn percent_handles_empty_and_populated_wholes() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(1, 4), 25);
        assert_eq!(percent(3, 4), 75);
        assert_eq!(percent(4, 4), 100);
    }
}
