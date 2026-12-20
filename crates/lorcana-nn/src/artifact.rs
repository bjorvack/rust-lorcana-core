//! The artifact contract: burn-store (burnpack) weights with metadata
//! binding the vocabulary hash and the feature-schema version.
//!
//! A mismatched binding refuses to load loudly, naming both sides of the
//! mismatch — a stale artifact can never run against a different
//! vocabulary or feature schema.

use std::path::Path;

use burn::prelude::*;
use burn::store::{burn_pack, BurnpackStore, ModuleSnapshot};

use lorcana_encoding::{CardVocabulary, FEATURE_SCHEMA_VERSION};

use crate::model::PlayPolicy;

/// The artifact metadata keys and the error shape.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ArtifactError {
    /// The artifact's vocabulary hash differs from the expected one.
    VocabHash {
        /// The hash recorded in the artifact.
        artifact: String,
        /// The hash the runtime expects.
        expected: String,
    },
    /// The artifact's feature-schema version differs from the runtime's.
    FeatureSchema {
        /// The version recorded in the artifact.
        artifact: u32,
        /// The version the runtime produces.
        expected: u32,
    },
    /// The artifact's vocabulary format version differs.
    VocabularySchema {
        /// The version recorded in the artifact.
        artifact: u32,
        /// The version the runtime expects.
        expected: u32,
    },
    /// Reading or writing the artifact failed.
    Io(String),
    /// A metadata key the writer always records was missing.
    MissingMetadata(&'static str),
}

impl std::fmt::Display for ArtifactError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VocabHash { artifact, expected } => write!(
                f,
                "artifact vocabulary hash {artifact} does not match the runtime's {expected}"
            ),
            Self::FeatureSchema { artifact, expected } => write!(
                f,
                "artifact feature-schema version {artifact} does not match the runtime's {expected}"
            ),
            Self::VocabularySchema { artifact, expected } => write!(
                f,
                "artifact vocabulary schema version {artifact} does not match the runtime's {expected}"
            ),
            Self::Io(message) => write!(f, "artifact io: {message}"),
            Self::MissingMetadata(key) => write!(f, "artifact metadata is missing {key:?}"),
        }
    }
}

impl std::error::Error for ArtifactError {}

/// The metadata keys this contract writes.
const VOCAB_HASH_KEY: &str = "lorcana.vocab_sha256";
const FEATURE_SCHEMA_KEY: &str = "lorcana.feature_schema_version";
const VOCAB_SCHEMA_KEY: &str = "lorcana.vocab_schema_version";

/// Saves `model` to `path` with the binding metadata.
///
/// # Errors
///
/// Returns [`ArtifactError::Io`] when serialization or the file write
/// fails.
pub fn save(
    model: &PlayPolicy,
    path: &Path,
    vocabulary: &CardVocabulary,
) -> Result<(), ArtifactError> {
    let mut store = BurnpackStore::from_file(path)
        .overwrite(true)
        .metadata(VOCAB_HASH_KEY, vocabulary.content_sha256())
        .metadata(FEATURE_SCHEMA_KEY, FEATURE_SCHEMA_VERSION.to_string())
        .metadata(VOCAB_SCHEMA_KEY, vocabulary.schema_version.to_string());
    model.save_into(&mut store).map_err(|error| ArtifactError::Io(error.to_string()))
}

/// Loads a model from `path`, verifying the binding against
/// `vocabulary` and this crate's feature schema before applying weights.
///
/// # Errors
///
/// Returns the mismatching [`ArtifactError`] variant when a recorded
/// binding differs from the runtime's, or [`ArtifactError::Io`] when the
/// file cannot be read or the weights do not fit this model shape.
pub fn load(
    path: &Path,
    device: &Device,
    vocabulary: &CardVocabulary,
) -> Result<PlayPolicy, ArtifactError> {
    let reader =
        burn_pack::Reader::from_file(path).map_err(|error| ArtifactError::Io(error.to_string()))?;
    verify_binding(reader.metadata(), vocabulary)?;

    let mut model = init_model(device, vocabulary);
    let mut store = BurnpackStore::from_file(path).validate(true);
    model.load_from(&mut store).map_err(|error| ArtifactError::Io(error.to_string()))?;
    Ok(model)
}

/// Loads a model from in-memory burnpack bytes, with the same binding
/// verification as [`load`].
///
/// # Errors
///
/// Returns the mismatching [`ArtifactError`] variant when a recorded
/// binding differs from the runtime's, or [`ArtifactError::Io`] when the
/// bytes cannot be parsed or the weights do not fit this model shape.
pub fn load_from_bytes(
    bytes: Vec<u8>,
    device: &Device,
    vocabulary: &CardVocabulary,
) -> Result<PlayPolicy, ArtifactError> {
    let reader = burn_pack::Reader::from_bytes(burn::tensor::Bytes::from_bytes_vec(bytes.clone()))
        .map_err(|error| ArtifactError::Io(error.to_string()))?;
    verify_binding(reader.metadata(), vocabulary)?;

    let mut model = init_model(device, vocabulary);
    let mut store =
        BurnpackStore::from_bytes(Some(burn::tensor::Bytes::from_bytes_vec(bytes))).validate(true);
    model.load_from(&mut store).map_err(|error| ArtifactError::Io(error.to_string()))?;
    Ok(model)
}

/// Loads the committed trained weights (embedded at compile time), with
/// the same binding verification as [`load`].
///
/// # Panics
///
/// Panics when the committed artifact does not match the runtime's
/// vocabulary or feature schema — that is a build defect (the weights
/// were promoted against a different encoding), not caller input.
#[expect(
    clippy::expect_used,
    reason = "the committed artifact is part of the build; a binding mismatch is a \
              promotion defect that must surface as a panic, not a fallback"
)]
#[must_use]
pub fn load_embedded(device: &Device, vocabulary: &CardVocabulary) -> PlayPolicy {
    load_from_bytes(include_bytes!("../assets/trained/model.bpk").to_vec(), device, vocabulary)
        .expect("the committed trained artifact must match the runtime encoding")
}

/// Verifies the artifact's binding metadata against the runtime's
/// vocabulary and feature schema.
fn verify_binding(
    metadata: &std::collections::BTreeMap<String, String>,
    vocabulary: &CardVocabulary,
) -> Result<(), ArtifactError> {
    let record =
        |key| metadata.get(key).map(String::as_str).ok_or(ArtifactError::MissingMetadata(key));
    let vocab_hash = record(VOCAB_HASH_KEY)?;
    if vocab_hash != vocabulary.content_sha256() {
        return Err(ArtifactError::VocabHash {
            artifact: vocab_hash.to_owned(),
            expected: vocabulary.content_sha256().to_owned(),
        });
    }
    let feature_schema: u32 = record(FEATURE_SCHEMA_KEY)?
        .parse()
        .map_err(|_| ArtifactError::MissingMetadata(FEATURE_SCHEMA_KEY))?;
    if feature_schema != FEATURE_SCHEMA_VERSION {
        return Err(ArtifactError::FeatureSchema {
            artifact: feature_schema,
            expected: FEATURE_SCHEMA_VERSION,
        });
    }
    let vocab_schema: u32 = record(VOCAB_SCHEMA_KEY)?
        .parse()
        .map_err(|_| ArtifactError::MissingMetadata(VOCAB_SCHEMA_KEY))?;
    if vocab_schema != vocabulary.schema_version {
        return Err(ArtifactError::VocabularySchema {
            artifact: vocab_schema,
            expected: vocabulary.schema_version,
        });
    }
    Ok(())
}

/// Builds a freshly initialized model sized from the vocabulary.
fn init_model(device: &Device, vocabulary: &CardVocabulary) -> PlayPolicy {
    let config = crate::model::PlayPolicyConfig {
        card_row_width: crate::card_table::CardTable::row_width(vocabulary),
        definition_rows: vocabulary.definitions.len() + 1,
    };
    config.init(device)
}
