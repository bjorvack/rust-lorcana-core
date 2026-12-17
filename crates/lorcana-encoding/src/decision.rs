//! The encoder: vocabulary + definitions in, decision features out.
//!
//! Construction verifies the vocabulary (format version, content hash) and
//! precomputes every definition's card features, so per-decision encoding
//! is pure lookup and arithmetic. Encoding is deterministic: the same
//! decision record encodes to identical features.

use std::collections::BTreeMap;

use lorcana_arena::DecisionRecord;
use lorcana_core::schema::{CardDefinition, CardDefinitionId};

use crate::action::{encode_action, ActionFeatures};
use crate::card::{encode_card, CardFeatures};
use crate::state::{encode_state, StateFeatures};
use crate::vocab::{CardVocabulary, VocabularyError};
use crate::FEATURE_SCHEMA_VERSION;

/// Why a decision record could not be encoded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EncodeError {
    /// The vocabulary's format version differs from the encoder's.
    VocabularyVersion {
        /// The version the vocabulary carries.
        found: u32,
        /// The version this crate understands.
        expected: u32,
    },
    /// The vocabulary failed its content-hash verification.
    Vocabulary(VocabularyError),
    /// The record's chosen index does not address its action list.
    ChosenOutOfRange {
        /// The recorded chosen index.
        chosen: usize,
        /// The recorded action-list length.
        legal: usize,
    },
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VocabularyVersion { found, expected } => write!(
                f,
                "vocabulary schema version {found} does not match the encoder's {expected}"
            ),
            Self::Vocabulary(error) => write!(f, "{error}"),
            Self::ChosenOutOfRange { chosen, legal } => {
                write!(f, "chosen index {chosen} does not address the {legal}-action enumeration")
            }
        }
    }
}

impl std::error::Error for EncodeError {}

/// The encoded decision point: state features, per-candidate action
/// features in enumeration order, and the chosen index.
#[derive(Clone, Debug, PartialEq)]
pub struct DecisionFeatures {
    /// The encoded redacted view.
    pub state: StateFeatures,
    /// One feature record per enumerated action, in enumeration order.
    pub actions: Vec<ActionFeatures>,
    /// The chosen index into `actions`.
    pub chosen: usize,
    /// Whether any definition lookup missed anywhere in the decision.
    pub low_confidence: bool,
}

/// The decision-record encoder.
#[derive(Debug)]
pub struct Encoder {
    /// The verified vocabulary.
    vocabulary: CardVocabulary,
    /// Precomputed card features per definition ID.
    cards: BTreeMap<CardDefinitionId, CardFeatures>,
}

impl Encoder {
    /// Builds an encoder over a verified vocabulary and the game's
    /// definitions.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::VocabularyVersion`] when the vocabulary's
    /// format version differs from [`FEATURE_SCHEMA_VERSION`]'s crate
    /// vocabulary version, or [`EncodeError::Vocabulary`] when the
    /// vocabulary fails its content-hash verification.
    pub fn new(
        vocabulary: CardVocabulary,
        definitions: &BTreeMap<CardDefinitionId, CardDefinition>,
    ) -> Result<Self, EncodeError> {
        if vocabulary.schema_version != crate::vocab::VOCAB_SCHEMA_VERSION {
            return Err(EncodeError::VocabularyVersion {
                found: vocabulary.schema_version,
                expected: crate::vocab::VOCAB_SCHEMA_VERSION,
            });
        }
        vocabulary.verify().map_err(EncodeError::Vocabulary)?;
        let cards = definitions
            .values()
            .map(|definition| (definition.id.clone(), encode_card(definition, &vocabulary)))
            .collect();
        Ok(Self { vocabulary, cards })
    }

    /// The verified vocabulary this encoder encodes against.
    #[must_use]
    pub fn vocabulary(&self) -> &CardVocabulary {
        &self.vocabulary
    }

    /// The feature-schema version this encoder produces.
    #[must_use]
    pub const fn feature_schema_version(&self) -> u32 {
        FEATURE_SCHEMA_VERSION
    }

    /// One definition's card features, when known.
    #[must_use]
    pub fn card_features(&self, id: &CardDefinitionId) -> Option<&CardFeatures> {
        self.cards.get(id)
    }

    /// Encodes one state view for its seat.
    #[must_use]
    pub fn encode_state(&self, view: &lorcana_core::state::events::GameView) -> StateFeatures {
        let viewer = view.players.active();
        encode_state(view, viewer, &self.cards)
    }

    /// Encodes one enumerated action from the acting seat's view.
    #[must_use]
    pub fn encode_action(
        &self,
        view: &lorcana_core::state::events::GameView,
        action: &lorcana_arena::LegalAction,
    ) -> ActionFeatures {
        encode_action(view, &self.cards, action)
    }

    /// Encodes a full decision record.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::ChosenOutOfRange`] when the record's chosen
    /// index does not address its action list.
    pub fn encode_decision(
        &self,
        record: &DecisionRecord,
    ) -> Result<DecisionFeatures, EncodeError> {
        if record.chosen >= record.legal.len() {
            return Err(EncodeError::ChosenOutOfRange {
                chosen: record.chosen,
                legal: record.legal.len(),
            });
        }
        let state = encode_state(&record.view, record.player, &self.cards);
        let actions: Vec<ActionFeatures> = record
            .legal
            .iter()
            .map(|action| encode_action(&record.view, &self.cards, action))
            .collect();
        let low_confidence =
            state.low_confidence || actions.iter().any(|action| action.low_confidence);
        Ok(DecisionFeatures { state, actions, chosen: record.chosen, low_confidence })
    }
}
