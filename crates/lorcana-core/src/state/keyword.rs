//! Granted keyword instances.
//!
//! A card definition carries configured keywords; effects can grant
//! additional keyword instances at runtime. A grant is a record with its
//! own duration, mirroring [`crate::state::GeneratedEffect`] so expiry
//! works through the same duration machinery.

use crate::expression::keyword::Keyword;
use crate::expression::values::Duration;

use super::id::{EventId, KeywordGrantId, ObjectInstanceId, PlayerId};

/// One keyword granted to an in-play object by an effect.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeywordGrant {
    /// The grant's stable identifier.
    pub id: KeywordGrantId,
    /// The object carrying the granted keyword.
    pub target: ObjectInstanceId,
    /// The typed keyword instance.
    pub keyword: Keyword,
    /// The object whose presence keeps an
    /// [`Duration::IndefiniteWhileSourceInPlay`] grant alive.
    pub source: Option<ObjectInstanceId>,
    /// How long the grant lasts.
    pub duration: Duration,
    /// The controller of the effect that created the grant, captured at
    /// creation so turn-relative durations stay stable.
    pub controller: PlayerId,
    /// The turn the grant was created, for turn-relative durations.
    pub created_turn: u32,
    /// The event sequence position when the grant was created, forming the
    /// watermark for `UntilEvent` durations with
    /// [`KeywordGrant::created_turn`] when `generation_event` is absent.
    pub created_sequence: u32,
    /// The recorded event whose resolution created the grant, if any.
    pub generation_event: Option<EventId>,
}

/// Whether `candidate`'s duration statically reaches at least as far as
/// `incumbent`'s, for the CR 8.1.2 longer-duration rule. Incomparable
/// durations (conditions and event queries) keep the incumbent grant;
/// equal durations do as well, so the first grant wins deterministically.
#[must_use]
pub fn duration_outlasts(candidate: &Duration, incumbent: &Duration) -> bool {
    // Indefinite outlasts every finite duration; equal indefinites keep the
    // incumbent grant.
    if matches!(candidate, Duration::IndefiniteWhileSourceInPlay) {
        return !matches!(incumbent, Duration::IndefiniteWhileSourceInPlay);
    }
    (matches!(candidate, Duration::DuringNextTurn(_))
        && matches!(incumbent, Duration::ThisTurn | Duration::UntilStartOfNextTurn(_)))
        || (matches!(candidate, Duration::UntilStartOfNextTurn(_))
            && matches!(incumbent, Duration::ThisTurn))
}
