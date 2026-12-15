//! Free predicate helpers: whether an event matches a trigger, whether a
//! played or banished card satisfies its filter, and small query conversions.

use crate::expression::effects::ObjectRef;
use crate::expression::values::{
    ChallengeDeclarationParticipation, EventKind, PlayerRef, ReferenceExpr,
};
use crate::resolution::error::ResolutionError;
use crate::state::{CardInstanceId, GameState, ObjectInstanceId, PlayerId};

fn challenge_declaration_role_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    participation: ChallengeDeclarationParticipation,
    source: Option<ObjectInstanceId>,
) -> bool {
    let defender = event.affected_cards.get(1).and_then(|card| state.object_for_instance(*card));
    match participation {
        ChallengeDeclarationParticipation::Challenger => source.is_some() && event.source == source,
        ChallengeDeclarationParticipation::Defender => source.is_some() && defender == source,
    }
}

/// Adapts a reference expression to an object reference for damage sources.
pub(super) fn object_ref_from(reference: &ReferenceExpr) -> Result<ObjectRef, ResolutionError> {
    match reference {
        ReferenceExpr::Source => Ok(ObjectRef::Source),
        ReferenceExpr::ThisCard => Ok(ObjectRef::ThisCard),
        ReferenceExpr::TriggeringCard => Ok(ObjectRef::TriggeringCard),
        ReferenceExpr::Binding(name) => Ok(ObjectRef::Binding(name.clone())),
        _ => Err(ResolutionError::Unsupported(
            "this damage source reference is not supported by the resolution machine yet",
        )),
    }
}

/// Whether a triggering event actor satisfies a player scope relative to
/// the trigger controller.
fn trigger_player_matches(
    state: &GameState,
    actor: PlayerId,
    controller: PlayerId,
    player: PlayerRef,
) -> Result<bool, ResolutionError> {
    match player {
        PlayerRef::You => Ok(actor == controller),
        PlayerRef::Opponent => Ok(state
            .players
            .opponents_of(controller)
            .map_err(ResolutionError::from)?
            .contains(&actor)),
        PlayerRef::Any => Ok(true),
        PlayerRef::Iterated => Err(ResolutionError::Unsupported(
            "iterated player references are not valid in trigger scopes",
        )),
    }
}

/// Whether a quest event satisfies card and player filters.
fn quest_trigger_matches(
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    player: Option<PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
    state: &GameState,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::CharacterQuested {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    match card {
        // "Source" and "ThisCard" both denote the ability's own object; a
        // quest trigger naming either must match the questing event's
        // source object.
        Some(reference) => Ok(matches!(reference, ReferenceExpr::ThisCard | ReferenceExpr::Source)
            && event.source == source
            && source.is_some()),
        None => Ok(true),
    }
}

/// Whether an event satisfies a trigger expression. `CharacterQuested` and
/// `ChallengeDeclared` match the events the turn actions record; turn
/// boundaries match the phase-start events the turn machine records.
/// `controller` is the watching ability's controller: player-relative
/// scopes such as "whenever you play" resolve against it.
pub(super) fn event_matches_trigger(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    trigger: &crate::expression::values::TriggerExpr,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    use crate::expression::values::TriggerExpr;
    match trigger {
        TriggerExpr::ThisCardPlayed => {
            if event.kind != EventKind::PlayedCard {
                return Ok(false);
            }
            match source {
                // A source-less floating trigger watches any play.
                None => Ok(event.source.is_some()),
                Some(source) => Ok(event.source == Some(source)),
            }
        }
        TriggerExpr::CardPlayed { kind, player, filter } => {
            if event.kind != EventKind::PlayedCard {
                return Ok(false);
            }
            let actor_matches = match player {
                PlayerRef::You => event.controller == controller,
                PlayerRef::Opponent => state
                    .players
                    .opponents_of(controller)
                    .map_err(ResolutionError::from)?
                    .contains(&event.controller),
                PlayerRef::Any => true,
                PlayerRef::Iterated => {
                    return Err(ResolutionError::Unsupported(
                        "iterated player references are not valid in play trigger scopes",
                    ));
                }
            };
            if !actor_matches {
                return Ok(false);
            }
            // The filters read event provenance: instances keep their
            // definition after leaving play, so an action still matches
            // once it has moved to the discard.
            event.affected_cards.iter().try_fold(false, |matched, card| {
                if matched {
                    return Ok(true);
                }
                played_card_matches(state, *card, *kind, filter.as_ref())
            })
        }
        TriggerExpr::CharacterQuested { card, player } => {
            quest_trigger_matches(event, card.as_deref(), *player, source, controller, state)
        }
        TriggerExpr::ChallengeDeclared { participation } => Ok(event.kind
            == EventKind::ChallengeDeclared
            && challenge_declaration_role_matches(state, event, *participation, source)),
        TriggerExpr::CharacterBanishedInChallenge { participation, filter } => {
            use crate::expression::values::ChallengeParticipation;
            use crate::state::events::ChallengeRole;
            if event.kind != EventKind::CharacterBanishedInChallenge {
                return Ok(false);
            }
            let Some(provenance) = &event.challenge else {
                return Err(ResolutionError::Unsupported(
                    "a challenge banishment event without challenge provenance",
                ));
            };
            let watcher = source;
            let participation_matches = match participation {
                ChallengeParticipation::Banisher => watcher == Some(provenance.banisher),
                ChallengeParticipation::Victim => event.source == watcher && watcher.is_some(),
                ChallengeParticipation::ChallengerVictim => {
                    event.source == watcher
                        && watcher.is_some()
                        && provenance.victim_role == ChallengeRole::Challenger
                }
                ChallengeParticipation::DefenderVictim => {
                    event.source == watcher
                        && watcher.is_some()
                        && provenance.victim_role == ChallengeRole::Defender
                }
                ChallengeParticipation::AnotherControlledVictim => {
                    event.controller == controller && event.source != watcher
                }
            };
            if !participation_matches {
                return Ok(false);
            }
            banished_filter_matches(state, event, filter.as_ref(), source, controller)
        }
        TriggerExpr::CharacterBanished { filter } => {
            if !matches!(event.kind, EventKind::Banished | EventKind::CharacterBanishedInChallenge)
            {
                return Ok(false);
            }
            banished_filter_matches(state, event, Some(filter), source, controller)
        }
        TriggerExpr::StartOfTurn => Ok(event.kind == EventKind::StartOfTurnStarted),
        TriggerExpr::EndOfTurn => Ok(event.kind == EventKind::EndOfTurnStarted),
    }
}

/// Whether a banishment event satisfies victim relationship, controller,
/// classification, printed-name, and effective-keyword filters.
fn banished_filter_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    filter: Option<&crate::expression::values::BanishedCardFilter>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    use crate::expression::values::{BanishedCardSource, NameMatchMode};
    let Some(filter) = filter else { return Ok(true) };
    let source_matches = match filter.source {
        BanishedCardSource::Any => true,
        BanishedCardSource::Source => source.is_some() && event.source == source,
        BanishedCardSource::OtherThanSource => source.is_some() && event.source != source,
    };
    if !source_matches {
        return Ok(false);
    }
    if let Some(owner) = filter.owner {
        let owner_matches = match owner {
            PlayerRef::You => event.controller == controller,
            PlayerRef::Opponent => state
                .players
                .opponents_of(controller)
                .map_err(ResolutionError::from)?
                .contains(&event.controller),
            PlayerRef::Any => true,
            PlayerRef::Iterated => {
                return Err(ResolutionError::Unsupported(
                    "iterated player references are not valid in banishment trigger filters",
                ));
            }
        };
        if !owner_matches {
            return Ok(false);
        }
    }
    if let Some(keyword) = filter.keyword {
        if !event.subject_keywords.contains(&keyword) {
            return Ok(false);
        }
    }
    let Some(card) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(card) else { return Ok(false) };
    if !state
        .kind_matches(&instance.definition_id, crate::expression::values::KindFilter::Character)
    {
        return Ok(false);
    }
    let Some(definition) = state.definitions.get(&instance.definition_id) else {
        return Ok(false);
    };
    if let Some(required) = &filter.classifications {
        let has_all = required
            .iter()
            .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
        if !has_all {
            return Ok(false);
        }
    }
    if let Some(name) = &filter.name {
        let matched = match &name.mode {
            NameMatchMode::PrintedName => definition.name.matches_printed_name(&name.name),
            NameMatchMode::AnyName => definition.name.matches_any_name(&name.name),
            NameMatchMode::AnyNameOf(_) => {
                return Err(ResolutionError::Unsupported(
                    "reference-derived names are not valid in banishment trigger filters",
                ));
            }
        };
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether one played card satisfies the kind and optional printed-definition
/// filters of a play trigger.
fn played_card_matches(
    state: &GameState,
    card: CardInstanceId,
    kind: crate::expression::values::KindFilter,
    filter: Option<&crate::expression::values::PlayedCardFilter>,
) -> Result<bool, ResolutionError> {
    let Some(instance) = state.instances.get(&card) else { return Ok(false) };
    if !state.kind_matches(&instance.definition_id, kind) {
        return Ok(false);
    }
    let Some(definition) = state.definitions.get(&instance.definition_id) else {
        return Ok(false);
    };
    let Some(filter) = filter else { return Ok(true) };
    if let Some(required) = &filter.classifications {
        let has_all = required
            .iter()
            .all(|wanted| definition.classifications.iter().any(|have| have == wanted));
        if !has_all {
            return Ok(false);
        }
    }
    if let Some(name) = &filter.name {
        use crate::expression::values::NameMatchMode;
        let matched = match &name.mode {
            NameMatchMode::PrintedName => definition.name.matches_printed_name(&name.name),
            NameMatchMode::AnyName => definition.name.matches_any_name(&name.name),
            NameMatchMode::AnyNameOf(_) => {
                return Err(ResolutionError::Unsupported(
                    "reference-derived names are not valid in played-card trigger filters",
                ));
            }
        };
        if !matched {
            return Ok(false);
        }
    }
    if let Some(cost) = filter.cost {
        return Ok(cost.op.holds(i64::from(definition.cost), i64::from(cost.value)));
    }
    Ok(true)
}
