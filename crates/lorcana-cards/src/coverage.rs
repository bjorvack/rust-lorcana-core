//! Typed card-coverage records shared by catalog tests and development tooling.
//!
//! [`devtool`] is the development-tooling submodule: the shared
//! behavior-source registry, comment-aware evidence extraction, per-set
//! matrix diagnostics, and the completed-set registry.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub mod devtool;

/// The coverage matrix for one set's gameplay definitions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageMatrix {
    /// One entry per base gameplay definition.
    pub entries: Vec<CoverageEntry>,
}

/// The verified implementation and behavior-test status of one card.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageEntry {
    /// The gameplay definition ID.
    pub id: String,
    /// Behavior families used to organize encoding and review.
    pub family: Vec<Family>,
    /// The last verified status, which must match [`Self::observed_status`].
    pub status: Status,
    /// Official set and collector-number references.
    pub reference: String,
    /// An official-text interpretation, when one was needed.
    pub interpretation: Option<String>,
    /// Behavior tests that are expected to exercise this card.
    pub tests: Vec<String>,
}

impl CoverageEntry {
    /// Derives status from card data and the bodies of the referenced tests.
    ///
    /// An unencoded placeholder always makes the card [`Status::Pending`].
    /// Otherwise at least one referenced test body must mention the quoted
    /// definition ID for [`Status::Verified`]; merely naming a family test is
    /// not evidence that it exercises the card. Bodies passed here are
    /// expected comment-free: the [`devtool`] evidence pipeline strips
    /// comments before extraction, so a quoted ID inside a comment is not
    /// evidence.
    #[must_use]
    pub fn observed_status(
        &self,
        has_unencoded_placeholder: bool,
        test_bodies: &BTreeMap<String, String>,
    ) -> Status {
        if has_unencoded_placeholder {
            return Status::Pending;
        }
        let exercised = self.tests.iter().any(|test| {
            test_bodies.get(test).is_some_and(|body| body.contains(&format!("\"{}\"", self.id)))
        });
        if exercised {
            Status::Verified
        } else {
            Status::Encoded
        }
    }
}

/// Implementation and behavior-verification progress for one card.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Status {
    /// At least one printed ability or effect is still unencoded.
    Pending,
    /// Mechanics are encoded, but no referenced behavior test exercises the card.
    Encoded,
    /// Mechanics are encoded and a referenced behavior test exercises the card.
    Verified,
}

impl Status {
    /// The RON enum tag and CLI display spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Encoded => "Encoded",
            Self::Verified => "Verified",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A closed behavior-family tag used by the coverage matrix.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Family {
    /// No non-keyword printed behavior.
    Vanilla,
    /// Damage prevention, dealing, or modification.
    Damage,
    /// Damage removal.
    Healing,
    /// Drawing or discarding cards.
    DrawDiscard,
    /// Banishing cards.
    Banish,
    /// Gaining or losing lore.
    Lore,
    /// Moving cards between zones.
    Movement,
    /// Readying or exerting cards.
    ReadyExert,
    /// Characteristic modifiers.
    Stats,
    /// Granting keywords or complete abilities.
    KeywordGrant,
    /// Bodyguard behavior.
    Bodyguard,
    /// Challenger behavior.
    Challenger,
    /// Evasive behavior.
    Evasive,
    /// Reckless behavior.
    Reckless,
    /// Rush behavior.
    Rush,
    /// Resist behavior.
    Resist,
    /// Singer behavior.
    Singer,
    /// Support behavior.
    Support,
    /// Ward behavior.
    Ward,
    /// A behavior family that still needs classification.
    Unclassified,
}

impl Family {
    /// The RON enum tag and CLI display spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Damage => "Damage",
            Self::Healing => "Healing",
            Self::DrawDiscard => "DrawDiscard",
            Self::Banish => "Banish",
            Self::Lore => "Lore",
            Self::Movement => "Movement",
            Self::ReadyExert => "ReadyExert",
            Self::Stats => "Stats",
            Self::KeywordGrant => "KeywordGrant",
            Self::Bodyguard => "Bodyguard",
            Self::Challenger => "Challenger",
            Self::Evasive => "Evasive",
            Self::Reckless => "Reckless",
            Self::Rush => "Rush",
            Self::Resist => "Resist",
            Self::Singer => "Singer",
            Self::Support => "Support",
            Self::Ward => "Ward",
            Self::Unclassified => "Unclassified",
        }
    }
}

impl fmt::Display for Family {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix_with(status: &str, family: &str) -> String {
        format!(
            "CoverageMatrix(entries: [CoverageEntry(id: \"sample\", family: [{family}], status: {status}, reference: \"TFC 001\", interpretation: None, tests: [])])"
        )
    }

    #[test]
    fn unknown_status_and_family_are_rejected() {
        let status_error =
            ron::from_str::<CoverageMatrix>(&matrix_with("Authored", "Vanilla")).unwrap_err();
        assert!(status_error.to_string().contains("Authored"), "{status_error}");

        let family_error =
            ron::from_str::<CoverageMatrix>(&matrix_with("Verified", "Teleport")).unwrap_err();
        assert!(family_error.to_string().contains("Teleport"), "{family_error}");
    }

    #[test]
    fn observed_status_requires_encoded_mechanics_and_real_test_evidence() {
        let entry = CoverageEntry {
            id: "sample".to_owned(),
            family: vec![Family::Vanilla],
            status: Status::Encoded,
            reference: "TFC 001".to_owned(),
            interpretation: None,
            tests: vec!["set_one_behavior::sample_test".to_owned()],
        };
        let mut bodies = BTreeMap::new();
        assert_eq!(entry.observed_status(false, &bodies), Status::Encoded);
        assert_eq!(entry.observed_status(true, &bodies), Status::Pending);

        bodies.insert("set_one_behavior::sample_test".to_owned(), "play(\"other\")".to_owned());
        assert_eq!(entry.observed_status(false, &bodies), Status::Encoded);

        bodies.insert("set_one_behavior::sample_test".to_owned(), "play(\"sample\")".to_owned());
        assert_eq!(entry.observed_status(false, &bodies), Status::Verified);
        assert_eq!(entry.observed_status(true, &bodies), Status::Pending);
    }
}
