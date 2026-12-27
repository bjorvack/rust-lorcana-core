//! Loading the committed catalog for training and evaluation.
//!
//! Every `cards/sets/set-N.ron` manifest discovered on disk is loaded with
//! its `set-N-printings.ron` companion, so newly imported and encoded sets
//! become trainable without changing this crate. The training deck is built
//! round-robin across all discovered sets and obeys Constructed deck
//! construction (CR 1.10.1.1: at least 60 cards, at most two ink types, at
//! most four copies of a full name).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use lorcana_cards::loader;
use lorcana_cards::registry::{CardRegistry, Strictness};
use lorcana_core::expression::ability::AbilityExpr;
use lorcana_core::expression::effects::EffectExpr;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};

/// The deck size used by the v1 training loop.
pub const TRAINING_DECK_LEN: usize = 60;
/// The maximum copies of one full name in a Constructed deck (CR 1.10.1.1).
const MAX_COPIES: usize = 4;

/// The loaded corpus: strict registry plus definitions grouped by set.
#[derive(Clone, Debug)]
pub struct LoadedCatalog {
    registry: CardRegistry,
    set_definitions: BTreeMap<u8, Vec<CardDefinitionId>>,
}

impl LoadedCatalog {
    /// The strict registry over every discovered set.
    #[must_use]
    pub fn registry(&self) -> &CardRegistry {
        &self.registry
    }

    /// Every definition in the registry, in deterministic order.
    #[must_use]
    pub fn definitions(&self) -> Vec<CardDefinition> {
        self.registry.definitions().cloned().collect()
    }

    /// Definitions with no remaining `Unencoded` placeholder, in
    /// deterministic order. `TurnMachine::setup` refuses unencoded
    /// abilities (CR: a missing ability is never a silent no-op), so only
    /// these definitions can appear in a training game.
    #[must_use]
    pub fn encoded_definitions(&self) -> Vec<CardDefinition> {
        self.registry.definitions().filter(|definition| is_encoded(definition)).cloned().collect()
    }

    /// Encoded definitions grouped by set number, derived from the set
    /// printings.
    #[must_use]
    pub fn set_definitions(&self) -> &BTreeMap<u8, Vec<CardDefinitionId>> {
        &self.set_definitions
    }

    /// A 60-card Constructed deck drawing round-robin from every set.
    ///
    /// # Errors
    ///
    /// Returns an error when no legal 60-card deck can be formed from the
    /// loaded sets.
    pub fn training_deck(&self) -> Result<Vec<CardDefinitionId>, String> {
        let by_id: BTreeMap<&CardDefinitionId, &CardDefinition> =
            self.registry.definitions().map(|definition| (&definition.id, definition)).collect();
        let pairs = ink_pairs();
        let eligible: Vec<_> = pairs
            .into_iter()
            .map(|pair| {
                self.set_definitions
                    .iter()
                    .map(|(set, ids)| {
                        (*set, ids.iter().filter(|id| in_pair(by_id[id], pair)).cloned().collect())
                    })
                    .collect::<Vec<(u8, Vec<CardDefinitionId>)>>()
            })
            .collect();
        let pair = eligible
            .iter()
            .max_by_key(|sets| {
                let distinct: BTreeSet<_> = sets.iter().flat_map(|(_, ids)| ids.iter()).collect();
                (distinct.len(), sets.iter().filter(|(_, ids)| !ids.is_empty()).count())
            })
            .ok_or_else(|| "no ink pair available for the training deck".to_owned())?;

        let mut deck = Vec::with_capacity(TRAINING_DECK_LEN);
        let mut copies: BTreeMap<String, usize> = BTreeMap::new();
        // One card per set per round, so every encoded set contributes.
        let mut cursors = vec![0usize; pair.len()];
        loop {
            let mut progressed = false;
            for (index, (_, ids)) in pair.iter().enumerate() {
                if deck.len() == TRAINING_DECK_LEN {
                    break;
                }
                let cursor = &mut cursors[index];
                while *cursor < ids.len() && deck.len() < TRAINING_DECK_LEN {
                    let id = &ids[*cursor];
                    *cursor += 1;
                    let name = by_id[id].full_name();
                    let used = copies.get(&name).copied().unwrap_or(0);
                    if used < MAX_COPIES {
                        *copies.entry(name).or_default() += 1;
                        deck.push(id.clone());
                        progressed = true;
                        break;
                    }
                }
            }
            if !progressed {
                break;
            }
        }
        if deck.len() != TRAINING_DECK_LEN {
            return Err(format!(
                "training deck has {} cards, expected {TRAINING_DECK_LEN}",
                deck.len()
            ));
        }
        Ok(deck)
    }
}

/// Loads every set manifest and its printings under `cards_dir`, then builds
/// the strict registry.
///
/// # Errors
///
/// Returns an error when a card file, manifest, printings file, or the
/// strict registry fails to load or validate.
pub fn load_catalog(cards_dir: &Path, strictness: Strictness) -> Result<LoadedCatalog, String> {
    let mut files = Vec::new();
    let entries = std::fs::read_dir(cards_dir)
        .map_err(|error| format!("cannot read {}: {error}", cards_dir.display()))?;
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "ron"))
        .collect();
    paths.sort();
    for path in paths {
        let file = loader::load_card_file(&path)
            .map_err(|diagnostic| format!("{}: {diagnostic}", path.display()))?;
        files.push((path, file));
    }

    let sets_dir = cards_dir.join("sets");
    let set_entries = std::fs::read_dir(&sets_dir)
        .map_err(|error| format!("cannot read {}: {error}", sets_dir.display()))?;
    let mut manifest_paths: Vec<(u8, std::path::PathBuf, std::path::PathBuf)> = Vec::new();
    for entry in set_entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(number) = set_number_from_manifest(name) else {
            continue;
        };
        let printings_path = sets_dir.join(format!("set-{number}-printings.ron"));
        if !printings_path.is_file() {
            return Err(format!("missing {}", printings_path.display()));
        }
        manifest_paths.push((number, path, printings_path));
    }
    manifest_paths.sort_by_key(|(number, _, _)| *number);
    if manifest_paths.is_empty() {
        return Err(format!("no set manifests in {}", sets_dir.display()));
    }

    let mut manifests = Vec::new();
    let mut printings_files = Vec::new();
    let mut set_definitions: BTreeMap<u8, Vec<CardDefinitionId>> = BTreeMap::new();
    let mut printable: BTreeSet<CardDefinitionId> = BTreeSet::new();
    for (number, manifest_path, printings_path) in manifest_paths {
        let manifest = loader::load_set_manifest(&manifest_path)
            .map_err(|diagnostic| format!("{}: {diagnostic}", manifest_path.display()))?;
        let printings = loader::load_printings_file(&printings_path)
            .map_err(|diagnostic| format!("{}: {diagnostic}", printings_path.display()))?;
        let encoded: BTreeSet<_> = files
            .iter()
            .filter(|(_, file)| is_encoded(&file.definition))
            .map(|(_, file)| file.definition.id.clone())
            .collect();
        let ids: Vec<_> = printings
            .printings
            .iter()
            .map(|printing| printing.definition.clone())
            .inspect(|id| {
                printable.insert(id.clone());
            })
            .filter(|id| encoded.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        set_definitions.insert(number, ids);
        manifests.push((manifest_path, manifest));
        printings_files.push((printings_path, printings));
    }

    // Every printed definition stays in the registry even while its card is
    // still unencoded, so a printings file never dangles; `set_definitions`
    // above is the encoded-only view the training deck draws from.
    files.retain(|(_, file)| printable.contains(&file.definition.id));
    let registry = CardRegistry::build_with(&files, &manifests, &printings_files, strictness)
        .map_err(|diagnostics| {
            diagnostics.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
        })?;
    Ok(LoadedCatalog { registry, set_definitions })
}

fn set_number_from_manifest(name: &str) -> Option<u8> {
    let number = name.strip_prefix("set-")?.strip_suffix(".ron")?;
    number.parse().ok().filter(|number| *number > 0)
}

fn is_encoded(definition: &CardDefinition) -> bool {
    definition.abilities.iter().all(|ability| !matches!(ability, AbilityExpr::Unencoded { .. }))
        && definition.effects.iter().all(|effect| !matches!(effect, EffectExpr::Unencoded { .. }))
}

fn ink_pairs() -> Vec<(Ink, Ink)> {
    let inks = [Ink::Amber, Ink::Amethyst, Ink::Emerald, Ink::Ruby, Ink::Sapphire, Ink::Steel];
    let mut pairs = Vec::new();
    for (i, first) in inks.iter().enumerate() {
        for second in inks.iter().skip(i + 1) {
            pairs.push((*first, *second));
        }
    }
    pairs
}

fn in_pair(definition: &CardDefinition, (first, second): (Ink, Ink)) -> bool {
    definition.inks.as_slice().iter().all(|ink| *ink == first || *ink == second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_names_accept_only_set_numbers() {
        assert_eq!(set_number_from_manifest("set-4.ron"), Some(4));
        assert_eq!(set_number_from_manifest("set-12.ron"), Some(12));
        assert_eq!(set_number_from_manifest("set-0.ron"), None);
        assert_eq!(set_number_from_manifest("set-4-printings.ron"), None);
        assert_eq!(set_number_from_manifest("set-4-coverage.ron"), None);
    }

    #[test]
    fn the_committed_catalog_loads_every_set_and_builds_a_legal_deck() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("cards");
        let catalog = load_catalog(&dir, Strictness::Lenient).expect("full catalog loads");
        assert!(
            catalog.set_definitions().len() >= 4,
            "expected at least four sets, got {:?}",
            catalog.set_definitions().keys().collect::<Vec<_>>()
        );
        assert_eq!(catalog.registry().definitions().count(), 816);
        let encoded = catalog.encoded_definitions();
        assert!(
            encoded.len() >= 576,
            "expected at least the 576 encoded definitions, got {}",
            encoded.len()
        );
        let deck = catalog.training_deck().expect("training deck builds");
        assert_eq!(deck.len(), TRAINING_DECK_LEN);
        // The strict turn machine refuses unencoded cards: a training deck
        // built here must be playable without silent no-ops.
        let players = vec![
            lorcana_core::state::Player::new(lorcana_core::state::id::PlayerId::new(1)),
            lorcana_core::state::Player::new(lorcana_core::state::id::PlayerId::new(2)),
        ];
        let decks = BTreeMap::from([
            (lorcana_core::state::id::PlayerId::new(1), deck.clone()),
            (lorcana_core::state::id::PlayerId::new(2), deck.clone()),
        ]);
        lorcana_core::turn::TurnMachine::setup(0, &players, encoded.clone(), &decks)
            .expect("encoded definitions and deck pass strict setup");
        let by_id: BTreeMap<_, _> = encoded.iter().map(|d| (&d.id, d)).collect();
        let inks: BTreeSet<_> = deck.iter().flat_map(|id| by_id[id].inks.as_slice()).collect();
        assert!(inks.len() <= 2, "deck uses {} inks", inks.len());
        let mut copies: BTreeMap<String, usize> = BTreeMap::new();
        let mut used_sets = BTreeSet::new();
        for id in &deck {
            *copies.entry(by_id[id].full_name()).or_default() += 1;
            if let Some(set) = catalog
                .set_definitions()
                .iter()
                .find_map(|(set, ids)| ids.contains(id).then_some(*set))
            {
                used_sets.insert(set);
            }
        }
        assert!(copies.values().all(|count| *count <= MAX_COPIES));
        assert_eq!(used_sets.len(), catalog.set_definitions().len(), "every set contributes");
    }
}
