//! The generated card vocabulary: registry-derived index families with
//! reserved unknown buckets and a recorded canonical content hash.
//!
//! Hash discipline mirrors the legality snapshots: the canonical content
//! is a stable text form of every family, hashed with SHA-256, and the
//! hash is recorded inside the artifact. Verification recomputes the hash
//! from the lists and compares; a mismatch is a loud integrity failure
//! naming both hashes.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use lorcana_core::schema::CardDefinitionId;
use lorcana_core::sha256::sha256_hex;

/// The vocabulary format version. Bump on any semantic change to the
/// families; encoders refuse vocabularies with a different version.
pub const VOCAB_SCHEMA_VERSION: u32 = 1;

/// Why a vocabulary could not be built or verified.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VocabularyError {
    /// The recorded content hash does not match the recomputed one.
    HashMismatch {
        /// The hash recorded in the artifact.
        recorded: String,
        /// The hash recomputed from the families.
        computed: String,
    },
    /// The SHA-256 of the canonical content could not be computed.
    Hash(String),
}

impl std::fmt::Display for VocabularyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HashMismatch { recorded, computed } => write!(
                f,
                "vocabulary content hash mismatch: recorded {recorded}, computed {computed}"
            ),
            Self::Hash(message) => write!(f, "cannot hash vocabulary content: {message}"),
        }
    }
}

impl std::error::Error for VocabularyError {}

/// The generated card vocabulary.
///
/// Index families are sorted, deduplicated lists; the reserved unknown
/// bucket of each family is the index one past its last entry. A lookup
/// miss means the encoding must use the unknown bucket and flag the
/// record low-confidence (the new-set mechanism).
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct CardVocabulary {
    /// The vocabulary format version.
    pub schema_version: u32,
    /// Definition IDs, sorted; the index is the card-embedding row.
    pub definitions: Vec<String>,
    /// Effect-operation variant names (from `EffectExpr` and the static
    /// modifier enum), sorted.
    pub effect_ops: Vec<String>,
    /// Trigger-kind variant names, sorted.
    pub trigger_kinds: Vec<String>,
    /// Keyword-family names, sorted.
    pub keywords: Vec<String>,
    /// Story-classification names, sorted.
    pub classifications: Vec<String>,
    /// Play-option variant names, sorted.
    pub play_options: Vec<String>,
    /// The SHA-256 of the canonical content.
    pub content_sha256: String,
}

impl CardVocabulary {
    /// Builds a vocabulary from raw family values: values are sorted and
    /// deduplicated, and the canonical content hash is computed.
    ///
    /// # Errors
    ///
    /// Returns [`VocabularyError::Hash`] when the content hash cannot be
    /// computed.
    pub fn new(
        definitions: impl IntoIterator<Item = impl Into<String>>,
        effect_ops: impl IntoIterator<Item = impl Into<String>>,
        trigger_kinds: impl IntoIterator<Item = impl Into<String>>,
        keywords: impl IntoIterator<Item = impl Into<String>>,
        classifications: impl IntoIterator<Item = impl Into<String>>,
        play_options: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<Self, VocabularyError> {
        let normalize = |values: Vec<String>| -> Vec<String> {
            values.into_iter().collect::<BTreeSet<_>>().into_iter().collect()
        };
        let mut vocabulary = Self {
            schema_version: VOCAB_SCHEMA_VERSION,
            definitions: normalize(definitions.into_iter().map(Into::into).collect()),
            effect_ops: normalize(effect_ops.into_iter().map(Into::into).collect()),
            trigger_kinds: normalize(trigger_kinds.into_iter().map(Into::into).collect()),
            keywords: normalize(keywords.into_iter().map(Into::into).collect()),
            classifications: normalize(classifications.into_iter().map(Into::into).collect()),
            play_options: normalize(play_options.into_iter().map(Into::into).collect()),
            content_sha256: String::new(),
        };
        vocabulary.content_sha256 =
            sha256_hex(vocabulary.canonical_content().as_bytes()).map_err(VocabularyError::Hash)?;
        Ok(vocabulary)
    }

    /// Recomputes the canonical content hash and compares it with the
    /// recorded one.
    ///
    /// # Errors
    ///
    /// Returns [`VocabularyError::HashMismatch`] naming both hashes when
    /// the lists do not hash to the recorded value.
    pub fn verify(&self) -> Result<(), VocabularyError> {
        let computed =
            sha256_hex(self.canonical_content().as_bytes()).map_err(VocabularyError::Hash)?;
        if computed != self.content_sha256 {
            return Err(VocabularyError::HashMismatch {
                recorded: self.content_sha256.clone(),
                computed,
            });
        }
        Ok(())
    }

    /// The recorded content hash, for binding into model artifacts.
    #[must_use]
    pub fn content_sha256(&self) -> &str {
        &self.content_sha256
    }

    /// The index of a definition, or `None` when unknown.
    #[must_use]
    pub fn definition_index(&self, id: &CardDefinitionId) -> Option<usize> {
        self.definitions.iter().position(|candidate| candidate == id.as_str())
    }

    /// The index of an effect-op name, or `None` when unknown.
    #[must_use]
    pub fn effect_op_index(&self, name: &str) -> Option<usize> {
        self.effect_ops.iter().position(|candidate| candidate == name)
    }

    /// The index of a trigger-kind name, or `None` when unknown.
    #[must_use]
    pub fn trigger_kind_index(&self, name: &str) -> Option<usize> {
        self.trigger_kinds.iter().position(|candidate| candidate == name)
    }

    /// The index of a keyword-family name, or `None` when unknown.
    #[must_use]
    pub fn keyword_index(&self, name: &str) -> Option<usize> {
        self.keywords.iter().position(|candidate| candidate == name)
    }

    /// The index of a classification name, or `None` when unknown.
    #[must_use]
    pub fn classification_index(&self, name: &str) -> Option<usize> {
        self.classifications.iter().position(|candidate| candidate == name)
    }

    /// The index of a play-option name, or `None` when unknown.
    #[must_use]
    pub fn play_option_index(&self, name: &str) -> Option<usize> {
        self.play_options.iter().position(|candidate| candidate == name)
    }

    /// The canonical byte form the content hash covers: the schema
    /// version, then one `key=value` line per family entry, families in a
    /// fixed order. Mirrors the legality-snapshot discipline.
    fn canonical_content(&self) -> String {
        let mut content = String::new();
        content.push_str("schema_version=");
        content.push_str(itoa_small(self.schema_version).as_str());
        content.push('\n');
        for (key, family) in [
            ("definition", &self.definitions),
            ("effect_op", &self.effect_ops),
            ("trigger_kind", &self.trigger_kinds),
            ("keyword", &self.keywords),
            ("classification", &self.classifications),
            ("play_option", &self.play_options),
        ] {
            for value in family {
                content.push_str(key);
                content.push('=');
                content.push_str(value);
                content.push('\n');
            }
        }
        content
    }
}

/// Formats a small integer without pulling in a formatting helper; used so
/// the canonical content never allocates per-number formatting machinery.
fn itoa_small(value: u32) -> String {
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CardVocabulary {
        CardVocabulary::new(
            ["amber-bear", "ruby-fox"],
            ["GainLore", "Draw"],
            ["ThisCardPlayed"],
            ["Evasive"],
            ["Hero"],
            ["Shift", "Sing"],
        )
        .expect("hash computes")
    }

    #[test]
    fn construction_normalizes_families_and_records_the_hash() {
        let vocabulary = sample();
        assert_eq!(vocabulary.definitions, vec!["amber-bear", "ruby-fox"]);
        assert_eq!(vocabulary.effect_ops, vec!["Draw", "GainLore"]);
        assert_ne!(vocabulary.content_sha256, "");
    }

    #[test]
    fn construction_twice_is_byte_identical_including_the_hash() {
        assert_eq!(sample(), sample());
    }

    #[test]
    fn verification_accepts_an_untouched_vocabulary() {
        assert_eq!(sample().verify(), Ok(()));
    }

    #[test]
    fn a_tampered_family_fails_verification_naming_both_hashes() {
        let mut vocabulary = sample();
        let recorded = vocabulary.content_sha256.clone();
        vocabulary.keywords.push("Ward".to_owned());
        let error = vocabulary.verify().expect_err("tampered");
        match error {
            VocabularyError::HashMismatch { recorded: r, computed: c } => {
                assert_eq!(r, recorded);
                assert_ne!(c, recorded);
            }
            other @ VocabularyError::Hash(_) => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn unknown_bucket_is_one_past_the_family_end() {
        let vocabulary = sample();
        assert_eq!(vocabulary.definition_index(&"amber-bear".parse().expect("id")), Some(0));
        assert_eq!(vocabulary.definition_index(&"zz-unknown".parse().expect("id")), None);
        assert_eq!(vocabulary.definitions.len(), 2);
    }
}
