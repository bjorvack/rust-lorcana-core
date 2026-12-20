//! The legality-preserving mutation taxonomy (design D6): add a random
//! legal card, remove a card, same-cost-band swap, curve shift, ink swap,
//! and copy-weight adjust. Every emitted deck passes `FormatRules`
//! validation against the configured snapshot — mutations are
//! propose-validate-retry with a bounded retry, and exhaustion is
//! reported as a skip, never an illegal deck.

use std::collections::BTreeMap;

use lorcana_cards::legality::{FormatRules, FormatSnapshot, LegalityStatus};
use lorcana_cards::registry::CardRegistry;
use lorcana_core::schema::{CardDefinition, CardDefinitionId, Ink};
use lorcana_core::state::rng::DeterministicRng;

use crate::descriptors::{curve_band, CURVE_BANDS};
use crate::genome::Genome;

/// How many times one mutation may propose before it reports a skip.
/// Each retry redraws the affected cards, so transient copy-limit or
/// ink-set conflicts usually repair within a handful of proposals.
pub const REPAIR_RETRIES: usize = 16;

/// The mutation taxonomy. Every kind repairs through [`FormatRules`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum MutationKind {
    /// Add one copy of a random ink-compatible legal card.
    AddRandom,
    /// Remove one copy of a random card; the repair tops the deck back
    /// up to legality (a bare removal below the deck-size minimum can
    /// never validate).
    RemoveOne,
    /// Swap one card for a random legal card in the same curve band.
    SameBandSwap,
    /// Swap one card for a cheaper or pricier one (a randomized curve
    /// shift).
    CurveShift,
    /// Re-aim the deck's ink pair: swap one card outside the target pair
    /// for one inside it.
    InkSwap,
    /// Move one copy from one entry to another (copy-weight adjust).
    CopyWeightAdjust,
}

/// Every mutation kind, in taxonomy order (the search draws uniformly
/// over this array).
pub const MUTATION_KINDS: [MutationKind; 6] = [
    MutationKind::AddRandom,
    MutationKind::RemoveOne,
    MutationKind::SameBandSwap,
    MutationKind::CurveShift,
    MutationKind::InkSwap,
    MutationKind::CopyWeightAdjust,
];

impl MutationKind {
    /// The kind's stable name (reports and skips).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AddRandom => "add-random",
            Self::RemoveOne => "remove-one",
            Self::SameBandSwap => "same-band-swap",
            Self::CurveShift => "curve-shift",
            Self::InkSwap => "ink-swap",
            Self::CopyWeightAdjust => "copy-weight-adjust",
        }
    }
}

/// One mutation's outcome: a repaired, legal child — or a loud skip.
#[derive(Clone, Debug, PartialEq)]
pub enum MutationOutcome {
    /// The mutation proposed and validated within the retry bound.
    Applied {
        /// The mutation kind that produced the child.
        kind: MutationKind,
        /// The legality-valid child deck.
        genome: Genome,
    },
    /// Every proposal failed validation within [`REPAIR_RETRIES`] (or
    /// the parent offered no proposal at all); no deck is emitted.
    Skipped {
        /// The mutation kind that was attempted.
        kind: MutationKind,
        /// Why the mutation gave up (the last proposal's failure).
        reason: String,
    },
}

/// The mutation operator over one registry + snapshot pair. The legal
/// pool (infinity-legal definitions whose abilities the engine encoded)
/// is computed once; every proposal draws from it.
pub struct Mutator<'a> {
    registry: &'a CardRegistry,
    snapshot: &'a FormatSnapshot,
    legal: Vec<&'a CardDefinition>,
}

impl<'a> Mutator<'a> {
    /// Builds the mutator: the legal pool is the registry's definitions
    /// the snapshot marks legal and the engine can set up (no unencoded
    /// abilities — `TurnMachine::setup` refuses those, so a deck
    /// carrying one could never play).
    #[must_use]
    pub fn new(registry: &'a CardRegistry, snapshot: &'a FormatSnapshot) -> Self {
        let legal: Vec<&CardDefinition> = registry
            .definitions()
            .filter(|definition| {
                snapshot.status(&definition.id) == Some(LegalityStatus::Legal)
                    && self_ready(definition)
            })
            .collect();
        Self { registry, snapshot, legal }
    }

    /// Applies one mutation kind to a parent deck with bounded
    /// propose-validate-retry.
    pub fn mutate(
        &self,
        rng: &mut DeterministicRng,
        kind: MutationKind,
        parent: &Genome,
    ) -> MutationOutcome {
        let mut last_reason = String::from("no proposal was attempted");
        for _ in 0..REPAIR_RETRIES {
            match self.propose(rng, kind, parent) {
                Some(candidate) => match self.validate(&candidate) {
                    Some(reason) => last_reason = reason,
                    None => return MutationOutcome::Applied { kind, genome: candidate },
                },
                None => "no proposal was drawn".clone_into(&mut last_reason),
            }
        }
        MutationOutcome::Skipped { kind, reason: last_reason }
    }

    /// One proposal: the kind's random edit, unvalidated.
    fn propose(
        &self,
        rng: &mut DeterministicRng,
        kind: MutationKind,
        parent: &Genome,
    ) -> Option<Genome> {
        match kind {
            MutationKind::AddRandom => self.propose_add(rng, parent),
            MutationKind::RemoveOne => self.propose_remove(rng, parent),
            MutationKind::SameBandSwap => self.propose_same_band(rng, parent),
            MutationKind::CurveShift => self.propose_curve_shift(rng, parent),
            MutationKind::InkSwap => self.propose_ink_swap(rng, parent),
            MutationKind::CopyWeightAdjust => Self::propose_copy_weight(rng, parent),
        }
    }

    /// A deck's current ink set (the union of its members' inks).
    fn deck_inks(&self, parent: &Genome) -> Vec<Ink> {
        let mut inks: Vec<Ink> = Vec::new();
        for definition in parent.counts().keys() {
            if let Some(card) = self.registry.definition(definition) {
                inks.extend(card.inks.as_slice().iter().copied());
            }
        }
        inks.sort();
        inks.dedup();
        inks
    }

    /// A random legal card whose inks fit `allowed` (a deck's current
    /// inks, or a target pair).
    fn draw_card(&self, rng: &mut DeterministicRng, allowed: &[Ink]) -> Option<&'a CardDefinition> {
        let fitting: Vec<&&CardDefinition> = self
            .legal
            .iter()
            .filter(|definition| definition.inks.as_slice().iter().all(|ink| allowed.contains(ink)))
            .collect();
        let index = rng.next_usize(fitting.len())?;
        fitting.into_iter().nth(index).copied()
    }

    /// A random (entry, definition) pair of the parent deck.
    fn draw_entry(rng: &mut DeterministicRng, parent: &Genome) -> Option<CardDefinitionId> {
        let entries: Vec<&CardDefinitionId> = parent.counts().keys().collect();
        let index = rng.next_usize(entries.len())?;
        entries.into_iter().nth(index).cloned()
    }

    /// Increments one definition's count (creating the entry).
    fn add_copy(genome: &mut Genome, definition: &CardDefinitionId) {
        *genome.counts_mut().entry(definition.clone()).or_insert(0) += 1;
    }

    /// Decrements one definition's count, dropping empty entries.
    fn remove_copy(genome: &mut Genome, definition: &CardDefinitionId) {
        if let Some(count) = genome.counts_mut().get_mut(definition) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                genome.counts_mut().remove(definition);
            }
        }
    }

    fn propose_add(&self, rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        let inks = self.deck_inks(parent);
        let candidate = self.draw_card(rng, &inks)?;
        let mut child = parent.clone();
        Self::add_copy(&mut child, &candidate.id);
        Some(child)
    }

    fn propose_remove(&self, rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        let victim = Self::draw_entry(rng, parent)?;
        let mut child = parent.clone();
        Self::remove_copy(&mut child, &victim);
        // A bare removal below the deck-size minimum can never validate,
        // so the repair tops the deck back up with a random legal card.
        if child.total_copies() < 60 {
            let inks = self.deck_inks(&child);
            let candidate = self.draw_card(rng, &inks)?;
            Self::add_copy(&mut child, &candidate.id);
        }
        Some(child)
    }

    fn propose_same_band(&self, rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        let victim = Self::draw_entry(rng, parent)?;
        let definition = self.registry.definition(&victim)?;
        let band = curve_band(f64::from(definition.cost), CURVE_BANDS);
        let inks = self.deck_inks(parent);
        let mut child = parent.clone();
        Self::remove_copy(&mut child, &victim);
        let replacement = self.draw_card(rng, &inks)?;
        if curve_band(f64::from(replacement.cost), CURVE_BANDS) != band {
            return None;
        }
        Self::add_copy(&mut child, &replacement.id);
        Some(child)
    }

    fn propose_curve_shift(&self, rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        let victim = Self::draw_entry(rng, parent)?;
        let definition = self.registry.definition(&victim)?;
        let pricier = rng.next_usize(2)? == 1;
        let inks = self.deck_inks(parent);
        let shifting: Vec<&&CardDefinition> = self
            .legal
            .iter()
            .filter(|candidate| {
                let cost = f64::from(candidate.cost);
                candidate.inks.as_slice().iter().all(|ink| inks.contains(ink))
                    && if pricier {
                        cost > f64::from(definition.cost)
                    } else {
                        cost < f64::from(definition.cost)
                    }
            })
            .collect();
        let index = rng.next_usize(shifting.len())?;
        let replacement = (*shifting.into_iter().nth(index)?).clone();
        let mut child = parent.clone();
        Self::remove_copy(&mut child, &victim);
        Self::add_copy(&mut child, &replacement.id);
        Some(child)
    }

    fn propose_ink_swap(&self, rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        let current = self.deck_inks(parent);
        // The target pair keeps the deck's first ink and replaces (or
        // adds) the second with a random different ink.
        let kept = *current.first()?;
        let replacement = Self::random_other_ink(rng, &current)?;
        let target = [kept, replacement];
        // The victim: a random entry whose inks leave the target pair.
        let leaving: Vec<&CardDefinitionId> = parent
            .counts()
            .keys()
            .filter(|definition| {
                self.registry.definition(definition).is_some_and(|card| {
                    !card.inks.as_slice().iter().all(|ink| target.contains(ink))
                })
            })
            .collect();
        let mut child = parent.clone();
        if !leaving.is_empty() {
            let index = rng.next_usize(leaving.len())?;
            if let Some(victim) = leaving.into_iter().nth(index) {
                Self::remove_copy(&mut child, victim);
            }
        }
        let candidate = self.draw_card(rng, &target)?;
        Self::add_copy(&mut child, &candidate.id);
        Some(child)
    }

    fn random_other_ink(rng: &mut DeterministicRng, excluding: &[Ink]) -> Option<Ink> {
        let all = [Ink::Amber, Ink::Amethyst, Ink::Emerald, Ink::Ruby, Ink::Sapphire, Ink::Steel];
        let others: Vec<Ink> = all.into_iter().filter(|ink| !excluding.contains(ink)).collect();
        let index = rng.next_usize(others.len())?;
        others.into_iter().nth(index)
    }

    fn propose_copy_weight(rng: &mut DeterministicRng, parent: &Genome) -> Option<Genome> {
        if parent.counts().len() < 2 {
            return None;
        }
        let from = Self::draw_entry(rng, parent)?;
        let mut to = Self::draw_entry(rng, parent)?;
        while to == from {
            to = Self::draw_entry(rng, parent)?;
        }
        let mut child = parent.clone();
        Self::remove_copy(&mut child, &from);
        Self::add_copy(&mut child, &to);
        Some(child)
    }

    /// `FormatRules` validation against the configured snapshot; `Some`
    /// carries the rendered diagnostics.
    fn validate(&self, genome: &Genome) -> Option<String> {
        let definitions = self.definitions_map();
        let deck = genome.to_deck_list(&definitions);
        if deck.inks.len() > 2 {
            return Some(format!("the deck spans {} ink types (at most two)", deck.inks.len()));
        }
        match FormatRules::standard().validate(self.snapshot, self.registry, &deck) {
            Ok(()) => None,
            Err(diagnostics) => {
                Some(diagnostics.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))
            }
        }
    }

    /// The registry's definitions as a map, for genome-to-decklist
    /// conversion.
    fn definitions_map(&self) -> BTreeMap<CardDefinitionId, CardDefinition> {
        self.registry
            .definitions()
            .map(|definition| (definition.id.clone(), definition.clone()))
            .collect()
    }
}

/// Whether the engine can set a deck carrying this definition: no
/// unencoded abilities or effects (`TurnMachine::setup` refuses those).
#[must_use]
pub fn self_ready(definition: &CardDefinition) -> bool {
    let unencoded_ability = definition
        .abilities
        .iter()
        .any(|ability| matches!(ability, lorcana_core::expression::AbilityExpr::Unencoded { .. }));
    let unencoded_effect = definition.effects.iter().any(|effect| {
        matches!(effect, lorcana_core::expression::effects::EffectExpr::Unencoded { .. })
    });
    !unencoded_ability && !unencoded_effect
}

/// Applies one mutation kind with bounded repair (the module's entry
/// point; see [`Mutator::mutate`]).
pub fn mutate(
    mutator: &Mutator<'_>,
    rng: &mut DeterministicRng,
    kind: MutationKind,
    parent: &Genome,
) -> MutationOutcome {
    mutator.mutate(rng, kind, parent)
}
