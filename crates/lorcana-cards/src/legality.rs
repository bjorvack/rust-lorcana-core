//! Deck-legality policy: format rules, legality snapshots, and the
//! card-defined deck-modification pipeline.
//!
//! Deck construction is a separate policy, not scattered checks (see
//! `docs/future-compatibility.md`): the Constructed defaults are CR
//! 1.10.1.1 (at least 60 cards, at most two ink types, at most 4 cards with
//! the same full name, no banned cards), and CR 1.10.1.3 lets card
//! abilities adjust deck-construction rules while functioning outside the
//! game — such abilities "apply only if that card could be included in the
//! deck in the first place".
//!
//! Legality is format-relative: a dated, content-hashed snapshot assigns
//! every definition a per-format status, so rotation (`not_legal`) stays
//! distinct from an explicit ban. Modifier data enters through
//! [`FormatRules::card_modifications`] and, for a definition's own deck
//! copy limit, through the definition's `deck_copy_limit` field; when the
//! first official adjustment card beyond that is encoded, its entry is
//! populated in that map from the definition.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use lorcana_core::schema::{CardDefinitionId, Ink};
use lorcana_core::sha256::sha256_hex;

use crate::registry::CardRegistry;

/// The maximum modifier-application rounds before the pipeline reports a
/// non-terminating modification chain.
const DEFAULT_MAX_MODIFIER_ROUNDS: usize = 64;

/// One definition's status in a format's legality snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegalityStatus {
    /// The card may be included in decks of this format.
    Legal,
    /// The card has rotated out of, or never belonged to, this format.
    NotLegal,
    /// The card is explicitly banned from this format.
    Banned,
}

impl LegalityStatus {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "legal" => Some(Self::Legal),
            "not_legal" => Some(Self::NotLegal),
            "banned" => Some(Self::Banned),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Legal => "legal",
            Self::NotLegal => "not_legal",
            Self::Banned => "banned",
        }
    }
}

/// A deck-construction rule adjustment authored by a card
/// (CR 1.10.1.3). The adjustment applies only while at least one copy of
/// the adjusting definition is in the deck and only if that definition
/// passes every check its own adjustments do not relax.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeckModification {
    /// Raises or removes the copy limit for the adjusting card's own full
    /// printed name ("You may have any number of cards named X in your
    /// deck"). `None` means unlimited.
    CopyLimitOverride {
        /// The adjusted limit; `None` removes it.
        limit: Option<u32>,
    },
    /// Lets deck cards matching the classification ignore the ink-color
    /// check ("You can have other Hunny characters in your deck regardless
    /// of ink type").
    InkExemption {
        /// The classification whose cards may use any inks.
        classification: String,
    },
}

/// A card list submitted for legality validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeckList {
    /// The deck's selected ink types.
    pub inks: Vec<Ink>,
    /// The card entries with their copy counts.
    pub entries: Vec<DeckEntry>,
}

/// One card entry of a [`DeckList`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeckEntry {
    /// The printed definition being included.
    pub definition: CardDefinitionId,
    /// How many copies are included.
    pub copies: u32,
}

/// A stable machine-readable deck-legality failure class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeckDiagnosticCode {
    /// The deck's card count violates the configured size bounds.
    DeckSize,
    /// A full printed name exceeds its effective copy limit.
    CopyLimit,
    /// A card's inks fall outside the selected inks without an exemption.
    InkColor,
    /// A card is not legal in the selected format.
    NotLegalInFormat,
    /// A card is explicitly banned in the selected format.
    BannedInFormat,
    /// The modification pipeline did not converge within its round bound.
    RuleModifierCycle,
}

impl DeckDiagnosticCode {
    /// The stable diagnostic code string.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DeckSize => "deck-size",
            Self::CopyLimit => "copy-limit",
            Self::InkColor => "ink-color",
            Self::NotLegalInFormat => "not-legal-in-format",
            Self::BannedInFormat => "banned-in-format",
            Self::RuleModifierCycle => "rule-modifier-cycle",
        }
    }
}

/// A deck-legality failure with a stable code and human-readable detail.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeckDiagnostic {
    /// The stable failure class.
    pub code: DeckDiagnosticCode,
    /// The human-readable detail.
    pub message: String,
}

impl DeckDiagnostic {
    fn new(code: DeckDiagnosticCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl fmt::Display for DeckDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

/// The deck-construction policy: format parameters plus the modification
/// registry. Construction-rule defaults encode CR 1.10.1.1.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormatRules {
    /// The minimum card count (CR 1.10.1.1: "at least 60 cards").
    pub minimum_deck_size: u32,
    /// The maximum card count, when the format bounds one
    /// (CR 1.10.1.1 bounds none).
    pub maximum_deck_size: Option<u32>,
    /// The maximum copies per full printed name
    /// (CR 1.10.1.1: "can't contain more than 4 cards with the same full
    /// name").
    pub max_copies_per_full_name: Option<u32>,
    /// The maximum distinct selected inks
    /// (CR 1.10.1.1: "can't contain more than two ink types").
    pub max_distinct_inks: Option<usize>,
    /// Card-defined deck modifications keyed by the adjusting definition.
    /// A definition's own declared deck copy limit (`deck_copy_limit`) is
    /// read from the registry instead and needs no entry here.
    pub card_modifications: BTreeMap<CardDefinitionId, Vec<DeckModification>>,
    /// The modification-application round bound; exceeding it reports
    /// [`DeckDiagnosticCode::RuleModifierCycle`].
    pub max_modifier_rounds: usize,
}

impl FormatRules {
    /// The Constructed policy defaults from CR 1.10.1.1: at least 60
    /// cards, no maximum, at most 4 copies per full name, at most two ink
    /// types, and no card modifications.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            minimum_deck_size: 60,
            maximum_deck_size: None,
            max_copies_per_full_name: Some(4),
            max_distinct_inks: Some(2),
            card_modifications: BTreeMap::new(),
            max_modifier_rounds: DEFAULT_MAX_MODIFIER_ROUNDS,
        }
    }
}

/// A dated, content-hashed per-format legality snapshot.
///
/// The snapshot is loaded from RON and verified against its recorded
/// content hash before use; a mismatch is a loud integrity failure. Every
/// recorded game names the snapshot hash it was played under.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormatSnapshot {
    /// The format name, such as `core` or `infinity`.
    pub format: String,
    /// The fetch date of the source data (`YYYY-MM-DD`).
    pub fetched: String,
    /// Where the statuses were sourced from.
    pub source: String,
    /// The per-definition statuses.
    pub statuses: BTreeMap<CardDefinitionId, LegalityStatus>,
    /// The SHA-256 of the canonical content.
    content_sha256: String,
}

/// The on-disk RON shape of a [`FormatSnapshot`]; statuses are stored as
/// strings so the canonical hashed form is stable.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatSnapshotFile {
    format: String,
    fetched: String,
    source: String,
    content_sha256: String,
    statuses: BTreeMap<String, String>,
}

impl FormatSnapshot {
    /// Builds a trusted in-memory snapshot, computing its content hash.
    ///
    /// # Errors
    ///
    /// Returns an error when the content hash cannot be computed.
    pub fn new(
        format: impl Into<String>,
        fetched: impl Into<String>,
        source: impl Into<String>,
        statuses: BTreeMap<CardDefinitionId, LegalityStatus>,
    ) -> Result<Self, String> {
        let mut snapshot = Self {
            format: format.into(),
            fetched: fetched.into(),
            source: source.into(),
            statuses,
            content_sha256: String::new(),
        };
        snapshot.content_sha256 = sha256_hex(snapshot.canonical_content().as_bytes())?;
        Ok(snapshot)
    }

    /// Loads and integrity-verifies a snapshot from `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be read or parsed, a status
    /// value is unknown, or the content hash does not match the recorded
    /// `content_sha256`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read snapshot {}: {error}", path.display()))?;
        Self::from_ron_text(&text)
    }

    /// Parses and integrity-verifies a snapshot from its RON text.
    ///
    /// # Errors
    ///
    /// Returns an error when the text cannot be parsed, a status value is
    /// unknown, or the content hash does not match.
    pub fn from_ron_text(text: &str) -> Result<Self, String> {
        let file: FormatSnapshotFile =
            ron::de::from_str(text).map_err(|error| format!("cannot parse snapshot: {error}"))?;

        let mut statuses = BTreeMap::new();
        for (id, value) in &file.statuses {
            let status = LegalityStatus::parse(value)
                .ok_or_else(|| "snapshot: unknown legality status {value:?} for {id}".to_owned())?;
            let id: CardDefinitionId = id
                .parse()
                .map_err(|error| format!("snapshot: invalid definition id {id:?}: {error}"))?;
            statuses.insert(id, status);
        }

        let snapshot = Self {
            format: file.format,
            fetched: file.fetched,
            source: file.source,
            statuses,
            content_sha256: file.content_sha256,
        };
        let actual = sha256_hex(snapshot.canonical_content().as_bytes())?;
        if actual != snapshot.content_sha256 {
            return Err(format!(
                "snapshot: content hash mismatch (recorded {}, computed {})",
                snapshot.content_sha256, actual
            ));
        }
        Ok(snapshot)
    }

    /// The status of one definition, if the snapshot records it.
    #[must_use]
    pub fn status(&self, definition: &CardDefinitionId) -> Option<LegalityStatus> {
        self.statuses.get(definition).copied()
    }

    /// The snapshot hash recorded in telemetry headers and weights
    /// metadata.
    #[must_use]
    pub fn content_sha256(&self) -> &str {
        &self.content_sha256
    }

    /// The canonical byte form the content hash covers: the semantic
    /// fields and every status, sorted.
    fn canonical_content(&self) -> String {
        let mut content = String::new();
        content.push_str("format=");
        content.push_str(&self.format);
        content.push_str("\nfetched=");
        content.push_str(&self.fetched);
        content.push_str("\nsource=");
        content.push_str(&self.source);
        content.push('\n');
        for (id, status) in &self.statuses {
            content.push_str(id.as_str());
            content.push('=');
            content.push_str(status.as_str());
            content.push('\n');
        }
        content
    }
}

/// The effective rule adjustments gathered from the currently active
/// modifier cards.
#[derive(Clone, Default, Eq, PartialEq)]
struct EffectiveAdjustments {
    /// Classifications whose cards ignore the ink-color check.
    exempt_classifications: BTreeSet<String>,
    /// Per-full-name copy-limit overrides; `None` removes the limit.
    copy_overrides: BTreeMap<String, Option<u32>>,
}

impl EffectiveAdjustments {
    fn gather(
        active: &BTreeSet<CardDefinitionId>,
        modifications: &BTreeMap<CardDefinitionId, Vec<DeckModification>>,
        registry: &CardRegistry,
    ) -> Self {
        let mut adjustments = Self::default();
        for id in active {
            let Some(definition) = registry.definition(id) else { continue };
            let full_name = definition.full_name();
            // A definition-declared deck copy limit ("You may have up to N
            // copies of this card in your deck") is the card's own
            // CR 1.10.1.3 adjustment. It keys on the full printed name, so
            // errata siblings sharing the name share the allowance.
            if let Some(limit) = definition.deck_copy_limit {
                adjustments.raise_copy_limit(&full_name, Some(limit));
            }
            let Some(mods) = modifications.get(id) else { continue };
            for modification in mods {
                match modification {
                    DeckModification::CopyLimitOverride { limit } => {
                        adjustments.raise_copy_limit(&full_name, *limit);
                    }
                    DeckModification::InkExemption { classification } => {
                        adjustments.exempt_classifications.insert(classification.clone());
                    }
                }
            }
        }
        adjustments
    }

    /// Raises the copy limit for one full printed name to the most
    /// permissive of the values gathered so far: unlimited beats any
    /// bound, and higher bounds beat lower ones.
    fn raise_copy_limit(&mut self, full_name: &str, limit: Option<u32>) {
        let entry = self.copy_overrides.entry(full_name.to_owned()).or_insert(limit);
        match (limit, *entry) {
            (None, _) | (_, None) => *entry = None,
            (Some(new), Some(current)) if new > current => *entry = Some(new),
            _ => {}
        }
    }

    /// The effective copy limit for one full printed name.
    fn copy_limit(&self, full_name: &str, default: Option<u32>) -> Option<u32> {
        self.copy_overrides.get(full_name).copied().unwrap_or(default)
    }
}

impl FormatRules {
    /// Validates a deck against the snapshot and the registry, collecting
    /// every failure.
    ///
    /// # Errors
    ///
    /// Returns one [`DeckDiagnostic`] per failure; an empty slice means
    /// the deck is legal.
    pub fn validate(
        &self,
        snapshot: &FormatSnapshot,
        registry: &CardRegistry,
        deck: &DeckList,
    ) -> Result<(), Vec<DeckDiagnostic>> {
        let mut diagnostics = Vec::new();

        let distinct_inks: usize = deck.inks.iter().collect::<BTreeSet<_>>().len();
        if let Some(max) = self.max_distinct_inks {
            if distinct_inks > max {
                diagnostics.push(DeckDiagnostic::new(
                    DeckDiagnosticCode::InkColor,
                    format!(
                        "deck selects {distinct_inks} ink types; the format allows at most {max}"
                    ),
                ));
            }
        }

        let total: u32 = deck.entries.iter().map(|entry| entry.copies).sum();
        if total < self.minimum_deck_size {
            diagnostics.push(DeckDiagnostic::new(
                DeckDiagnosticCode::DeckSize,
                format!(
                    "deck holds {total} cards; the format requires at least {}",
                    self.minimum_deck_size
                ),
            ));
        }
        if let Some(max) = self.maximum_deck_size {
            if total > max {
                diagnostics.push(DeckDiagnostic::new(
                    DeckDiagnosticCode::DeckSize,
                    format!("deck holds {total} cards; the format allows at most {max}"),
                ));
            }
        }

        let adjustments = self.apply_modifications(snapshot, registry, deck, &mut diagnostics);
        diagnostics.extend(Self::check_entries(snapshot, registry, deck, &adjustments));
        diagnostics.extend(self.check_copy_limits(registry, deck, &adjustments));

        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(diagnostics)
        }
    }

    /// Resolves the active modifier set by bounded fixed-point
    /// (CR 1.10.1.3): a modification applies only while its adjusting card
    /// is in the deck and passes every check its own adjustments do not
    /// relax. Modifier candidates are the cards with
    /// [`FormatRules::card_modifications`] entries plus every present
    /// definition declaring its own deck copy limit. Failures the
    /// resolution surfaces are appended to `diagnostics`.
    fn apply_modifications(
        &self,
        snapshot: &FormatSnapshot,
        registry: &CardRegistry,
        deck: &DeckList,
        diagnostics: &mut Vec<DeckDiagnostic>,
    ) -> EffectiveAdjustments {
        let present: BTreeSet<CardDefinitionId> =
            deck.entries.iter().map(|entry| entry.definition.clone()).collect();
        let declared_limits: BTreeSet<&CardDefinitionId> = present
            .iter()
            .filter(|id| {
                registry
                    .definition(id)
                    .is_some_and(|definition| definition.deck_copy_limit.is_some())
            })
            .collect();
        let modifier_ids: BTreeSet<&CardDefinitionId> = self
            .card_modifications
            .keys()
            .filter(|id| present.contains(*id))
            .chain(declared_limits)
            .collect();

        let mut active: BTreeSet<CardDefinitionId> = BTreeSet::new();
        for round in 0..=self.max_modifier_rounds {
            let mut next = BTreeSet::new();
            for id in &modifier_ids {
                // CR 1.10.1.3: the adjustment applies only if the card
                // could be included in the first place — checked against
                // the rules with the card's own adjustments removed.
                let mut without_self = active.clone();
                without_self.remove(*id);
                let adjustments =
                    EffectiveAdjustments::gather(&without_self, &self.card_modifications, registry);
                if self.definition_passes(snapshot, registry, deck, id, &adjustments) {
                    next.insert((*id).clone());
                }
            }
            if next == active {
                return EffectiveAdjustments::gather(&active, &self.card_modifications, registry);
            }
            if round == self.max_modifier_rounds {
                diagnostics.push(DeckDiagnostic::new(
                    DeckDiagnosticCode::RuleModifierCycle,
                    format!(
                        "deck modifications did not converge within {} rounds",
                        self.max_modifier_rounds
                    ),
                ));
                break;
            }
            active = next;
        }
        EffectiveAdjustments::gather(&active, &self.card_modifications, registry)
    }

    /// Whether one definition passes every check under `adjustments`.
    ///
    /// The seed check omits exactly what the card's own adjustments relax
    /// (CR 1.10.1.3): a self copy-limit override governs its own quantity,
    /// so the copy count is not re-checked against the unrelaxed limit;
    /// the ink check always applies, per the CR's own Christopher Robin
    /// example ("can only be included in a deck whose ink types are
    /// Amethyst and Sapphire").
    fn definition_passes(
        &self,
        snapshot: &FormatSnapshot,
        registry: &CardRegistry,
        deck: &DeckList,
        id: &CardDefinitionId,
        adjustments: &EffectiveAdjustments,
    ) -> bool {
        let Some(definition) = registry.definition(id) else { return false };
        if snapshot.status(id) != Some(LegalityStatus::Legal) {
            return false;
        }
        if !Self::inks_ok(definition, deck, adjustments) {
            return false;
        }
        // A declared or modified copy limit for the card's own name
        // governs its own quantity, so the seed check does not re-check
        // the copies against the unrelaxed limit (CR 1.10.1.3).
        let own_override = definition.deck_copy_limit.is_some()
            || self.card_modifications.get(id).is_some_and(|mods| {
                mods.iter().any(|modification| {
                    matches!(modification, DeckModification::CopyLimitOverride { .. })
                })
            });
        if own_override {
            return true;
        }
        let copies = copy_count(deck, &definition.full_name(), registry);
        let limit = adjustments.copy_limit(&definition.full_name(), self.max_copies_per_full_name);
        match limit {
            Some(max) => copies <= max,
            None => true,
        }
    }

    /// The ink-color check for one definition under `adjustments`.
    fn inks_ok(
        definition: &lorcana_core::schema::CardDefinition,
        deck: &DeckList,
        adjustments: &EffectiveAdjustments,
    ) -> bool {
        let in_inks = definition.inks.as_slice().iter().all(|ink| deck.inks.contains(ink));
        in_inks
            || definition.classifications.iter().any(|classification| {
                adjustments.exempt_classifications.contains(classification.as_str())
            })
    }

    /// Per-entry format and ink checks.
    fn check_entries(
        snapshot: &FormatSnapshot,
        registry: &CardRegistry,
        deck: &DeckList,
        adjustments: &EffectiveAdjustments,
    ) -> Vec<DeckDiagnostic> {
        let mut diagnostics = Vec::new();
        for entry in &deck.entries {
            let Some(definition) = registry.definition(&entry.definition) else {
                diagnostics.push(DeckDiagnostic::new(
                    DeckDiagnosticCode::NotLegalInFormat,
                    format!("{} is unknown to the registry", entry.definition),
                ));
                continue;
            };
            match snapshot.status(&entry.definition) {
                Some(LegalityStatus::Legal) => {}
                Some(LegalityStatus::NotLegal) => {
                    diagnostics.push(DeckDiagnostic::new(
                        DeckDiagnosticCode::NotLegalInFormat,
                        format!(
                            "{} ({}) is not legal in format {}",
                            entry.definition,
                            definition.full_name(),
                            snapshot.format
                        ),
                    ));
                }
                Some(LegalityStatus::Banned) => {
                    diagnostics.push(DeckDiagnostic::new(
                        DeckDiagnosticCode::BannedInFormat,
                        format!(
                            "{} ({}) is banned in format {}",
                            entry.definition,
                            definition.full_name(),
                            snapshot.format
                        ),
                    ));
                }
                None => {
                    diagnostics.push(DeckDiagnostic::new(
                        DeckDiagnosticCode::NotLegalInFormat,
                        format!(
                            "{} ({}) has no status in format {}",
                            entry.definition,
                            definition.full_name(),
                            snapshot.format
                        ),
                    ));
                }
            }
            if !Self::inks_ok(definition, deck, adjustments) {
                let ink_names: Vec<String> =
                    definition.inks.as_slice().iter().map(|ink| format!("{ink:?}")).collect();
                diagnostics.push(DeckDiagnostic::new(
                    DeckDiagnosticCode::InkColor,
                    format!(
                        "{} ({}) needs inks {} outside the deck's selected inks without an exemption",
                        entry.definition,
                        definition.full_name(),
                        ink_names.join(", ")
                    ),
                ));
            }
        }
        diagnostics
    }

    /// Full-name copy-count checks under the effective limits.
    fn check_copy_limits(
        &self,
        registry: &CardRegistry,
        deck: &DeckList,
        adjustments: &EffectiveAdjustments,
    ) -> Vec<DeckDiagnostic> {
        let mut by_full_name: BTreeMap<String, u32> = BTreeMap::new();
        for entry in &deck.entries {
            let Some(definition) = registry.definition(&entry.definition) else { continue };
            *by_full_name.entry(definition.full_name()).or_default() += entry.copies;
        }
        by_full_name
            .into_iter()
            .filter_map(|(full_name, copies)| {
                let limit = adjustments.copy_limit(&full_name, self.max_copies_per_full_name);
                let over = limit.is_some_and(|max| copies > max);
                over.then(|| {
                    match limit {
                        Some(max) => DeckDiagnostic::new(
                            DeckDiagnosticCode::CopyLimit,
                            format!("{copies} copies of {full_name} exceed the limit of {max}"),
                        ),
                        // Unreachable: `over` implies a bound existed.
                        None => DeckDiagnostic::new(DeckDiagnosticCode::CopyLimit, String::new()),
                    }
                })
            })
            .collect()
    }
}

/// Copies across every deck entry whose definition shares the full name.
fn copy_count(deck: &DeckList, full_name: &str, registry: &CardRegistry) -> u32 {
    deck.entries
        .iter()
        .filter_map(|entry| {
            registry.definition(&entry.definition).map(|definition| (entry.copies, definition))
        })
        .filter(|(_, definition)| definition.full_name() == full_name)
        .map(|(copies, _)| copies)
        .sum()
}
