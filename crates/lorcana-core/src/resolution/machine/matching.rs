//! Free predicate helpers: whether an event matches a trigger, whether a
//! played or banished card satisfies its filter, and small query conversions.

use crate::expression::effects::ObjectRef;
use crate::expression::values::{
    CardQuery, ChallengeDeclarationParticipation, Characteristic, DiscardedCardFilter, EventKind,
    HereSubject, KindFilter, NameMatchMode, PaymentAmountBound, PaymentKind, PaymentPurpose,
    PlayedCardFilter, PlayedCardSource, PlayerRef, ReferenceExpr,
};
use crate::resolution::error::ResolutionError;
use crate::state::{CardInstanceId, EvalScope, GameState, ObjectInstanceId, PlayerId};

fn challenge_declaration_role_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    participation: ChallengeDeclarationParticipation,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> bool {
    let defender = event.affected_cards.get(1).and_then(|card| state.object_for_instance(*card));
    let challenger_controller = event
        .source
        .and_then(|challenger| state.objects.get(&challenger))
        .map(|object| object.controller);
    let defender_controller =
        defender.and_then(|defender| state.objects.get(&defender)).map(|object| object.controller);
    match participation {
        ChallengeDeclarationParticipation::Challenger => source.is_some() && event.source == source,
        ChallengeDeclarationParticipation::Defender => source.is_some() && defender == source,
        // Board-wide scopes resolve against the declared participants'
        // controllers, both in play at the declaration (CR 4.6.4).
        ChallengeDeclarationParticipation::ControlledChallenger => {
            challenger_controller == Some(controller)
        }
        ChallengeDeclarationParticipation::ControlledDefender => {
            defender_controller == Some(controller)
        }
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
    player: &PlayerRef,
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
        PlayerRef::OwnerOf(_) => Err(ResolutionError::Unsupported(
            "owner-of-binding references are not valid in trigger scopes",
        )),
    }
}

/// Whether a quest event satisfies card and player filters.
fn quest_trigger_matches(
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    player: Option<&PlayerRef>,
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

/// Whether a readied event satisfies card and player filters. The readied
/// object is derived from the event's affected card, not from
/// `event.source`: the direct `Ready` clause records the ability's own
/// source as the event source, so the affected card is the only uniform
/// link to the readied object across the Ready step and effect readies.
fn ready_trigger_matches(
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    player: Option<&PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
    state: &GameState,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::ObjectReadied {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    let Some(reference) = card else {
        return Ok(true);
    };
    if !matches!(reference, ReferenceExpr::ThisCard | ReferenceExpr::Source) {
        // Validation rejects other references; a misconfigured definition
        // must never match another card's readying either.
        return Ok(false);
    }
    let readied = event.affected_cards.first().and_then(|card| state.object_for_instance(*card));
    Ok(source.is_some() && readied == source)
}

/// Whether a damage-taken event satisfies the victim-owner scope and the
/// source-card filter. The victim's owner decides "opposing" and "your":
/// the event's controller names the damage source's controller (the
/// challenger for challenge damage, the resolving effect for effect
/// damage), so scoping on it would invert the relationship (CR 4.6.6).
fn character_damaged_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    victim: Option<&PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::DamageDealt {
        return Ok(false);
    }
    let Some(damaged) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(damaged) else { return Ok(false) };
    if let Some(victim) = victim {
        if !trigger_player_matches(state, instance.owner, controller, victim)? {
            return Ok(false);
        }
    }
    Ok(damage_card_matches(state, event, card, source))
}

/// Whether a challenge damage deal satisfies the "deals damage to another
/// character in a challenge" trigger (CR 4.6.6). The event must carry
/// challenge provenance, the watcher must be the attacker (the event's
/// source), and the victim must be a character other than the source. The
/// `victim` scope narrows whose characters count, read against the victim's
/// controller.
fn challenge_damage_dealt_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    victim: Option<&PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::DamageDealt || event.challenge.is_none() {
        return Ok(false);
    }
    if event.source != source || source.is_none() {
        return Ok(false);
    }
    let Some(victim_card) = event.affected_cards.first() else {
        return Ok(false);
    };
    let Some(victim_instance) = state.instances.get(victim_card) else {
        return Ok(false);
    };
    if !state.kind_matches(&victim_instance.definition_id, KindFilter::Character) {
        return Ok(false);
    }
    let Some(victim_object) = state.object_for_instance(*victim_card) else {
        return Ok(false);
    };
    // "another character": the victim is not the source itself.
    if Some(victim_object) == source {
        return Ok(false);
    }
    match victim {
        Some(player) => {
            let Some(victim_controller) =
                state.objects.get(&victim_object).map(|object| object.controller)
            else {
                return Ok(false);
            };
            trigger_player_matches(state, victim_controller, controller, player)
        }
        None => Ok(true),
    }
}

/// Whether a damage-removal event satisfies the remover scope and the
/// healed-card query. The event's controller is the remover: the effect
/// that removed the damage (CR 5.2.4). The healed card is in play, so the
/// query reads live state ("from one of your characters").
fn damage_removed_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    card: Option<&CardQuery>,
    player: Option<&PlayerRef>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::DamageRemoved {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    let Some(reference) = card else { return Ok(true) };
    let Some(healed) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(healed) else { return Ok(false) };
    // The query's owner scope resolves against the healed card's owner
    // (CR 1.4.3); the kind filter and the remaining filters read the
    // healed card's definition and live state.
    if !trigger_player_matches(state, instance.owner, controller, &reference.owner)? {
        return Ok(false);
    }
    if !state.kind_matches(&instance.definition_id, reference.card_type) {
        return Ok(false);
    }
    let object = state.object_for_instance(*healed);
    let scope = EvalScope::state_only(None, None, controller);
    Ok(state.card_matches_query(*healed, object, reference, &scope)?)
}

/// The shared damage-trigger card filter: only the ability's own source
/// card can be named, and only damage to that object matches; validation
/// rejects other references, so a misconfigured definition never matches
/// another card's damage either.
fn damage_card_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    source: Option<ObjectInstanceId>,
) -> bool {
    let Some(reference) = card else {
        return true;
    };
    if !matches!(reference, ReferenceExpr::ThisCard | ReferenceExpr::Source) {
        return false;
    }
    let damaged = event.affected_cards.first().and_then(|card| state.object_for_instance(*card));
    source.is_some() && damaged == source
}

/// Whether a departing event satisfies the source-card filter and owner
/// scope. The departing card's owner decides "your": the owner survives
/// the zone change on the card instance, so a source-scoped trigger
/// matches the ability's own object through the event's source.
fn card_left_play_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    card: Option<&ReferenceExpr>,
    player: Option<&PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::CardLeftPlay {
        return Ok(false);
    }
    let Some(departing) = event.affected_cards.first() else { return Ok(false) };
    if let Some(player) = player {
        let owner =
            state.instances.get(departing).map(|instance| instance.owner).ok_or(
                ResolutionError::State(crate::state::GameStateError::UnknownCard(*departing)),
            )?;
        if !trigger_player_matches(state, owner, controller, player)? {
            return Ok(false);
        }
    }
    let Some(reference) = card else {
        return Ok(true);
    };
    if !matches!(reference, ReferenceExpr::ThisCard | ReferenceExpr::Source) {
        // Validation rejects other references; a misconfigured definition
        // must never match another card's departure either.
        return Ok(false);
    }
    Ok(source.is_some() && event.source == source)
}

/// Whether a zone-move event satisfies the origin/destination scopes and
/// the moved-card filter. Both departure kinds carry origin and
/// destination provenance, so a play-to-hand return matches here.
fn card_moved_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    from: Option<crate::expression::values::Zone>,
    to: Option<crate::expression::values::Zone>,
    filter: Option<&crate::expression::values::MovedCardFilter>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    use crate::expression::values::MovedCardSource;
    if !matches!(event.kind, EventKind::CardMoved | EventKind::CardLeftPlay) {
        return Ok(false);
    }
    if from.is_some_and(|zone| event.origin.map(|location| location.zone) != Some(zone)) {
        return Ok(false);
    }
    if to.is_some_and(|zone| event.destination.map(|location| location.zone) != Some(zone)) {
        return Ok(false);
    }
    let Some(moved) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(moved) else { return Ok(false) };
    let Some(filter) = filter else { return Ok(true) };
    let moved_by_source = source.is_some() && event.source == source;
    let source_matches = match filter.source {
        MovedCardSource::Any => true,
        MovedCardSource::Source => moved_by_source,
        MovedCardSource::OtherThanSource => !moved_by_source,
    };
    if !source_matches {
        return Ok(false);
    }
    if let Some(owner) = &filter.owner {
        if !trigger_player_matches(state, instance.owner, controller, owner)? {
            return Ok(false);
        }
    }
    if let Some(kind) = filter.kind {
        if !state.kind_matches(&instance.definition_id, kind) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether an ink event satisfies a `CardInked` trigger's inkwell and card
/// scopes (CR 4.2). The inkwell scope reads the destination inkwell's owner
/// — the player whose inkwell accepted the card — and the card scope reads
/// the inked card's owner. An ink event without a destination can never
/// satisfy an inkwell scope, which fails loudly.
fn card_inked_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    inkwell: Option<&PlayerRef>,
    card: Option<&PlayerRef>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::InkedCard {
        return Ok(false);
    }
    if let Some(inkwell) = inkwell {
        let Some(destination) = &event.destination else {
            return Err(ResolutionError::Unsupported(
                "an inked-card event without a destination inkwell",
            ));
        };
        if !trigger_player_matches(state, destination.owner, controller, inkwell)? {
            return Ok(false);
        }
    }
    if let Some(card) = card {
        let Some(inked) = event.affected_cards.first() else {
            return Ok(false);
        };
        let Some(instance) = state.instances.get(inked) else {
            return Ok(false);
        };
        if !trigger_player_matches(state, instance.owner, controller, card)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether a payment event satisfies a `PaymentApplied` trigger's payer
/// scope, resource kind, and amount bound. The trigger is fixed to
/// play-purpose payments; the bound is measured against the total ink paid
/// (exerted ink cards plus removed ink drop counters), read from the
/// completed payment record. A payment event missing its provenance or
/// record fails loudly instead of silently not matching.
fn payment_applied_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    player: Option<&PlayerRef>,
    kind: PaymentKind,
    amount: PaymentAmountBound,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::PaymentApplied {
        return Ok(false);
    }
    // The trigger watches play payments only; alternate costs (Shift,
    // singing, free plays) and every other purpose never match.
    let Some(provenance) = &event.payment else {
        return Err(ResolutionError::Unsupported(
            "a payment trigger requires payment provenance on the event",
        ));
    };
    if !matches!(provenance.purpose, PaymentPurpose::PlayCard | PaymentPurpose::PlayAction) {
        return Ok(false);
    }
    // The completed payment record carries the consumed resources and the
    // played card; a missing record is a loud failure, never a silent no-op.
    let record = state
        .payment_record(provenance.id)
        .ok_or(ResolutionError::Unsupported("a payment-applied event without a payment record"))?;
    if !record.used_kind(kind) {
        return Ok(false);
    }
    let paid_cards = u32::try_from(record.paid_ink_cards.len()).unwrap_or(u32::MAX);
    let total_ink = paid_cards.saturating_add(record.removed_ink_drop_counters);
    if !amount.satisfied_by(total_ink) {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether an event satisfies a trigger expression. `CharacterQuested` and
/// `ChallengeDeclared` match the events the turn actions record; turn
/// boundaries match the phase-start events the turn machine records.
/// `controller` is the watching ability's controller: player-relative
/// scopes such as "whenever you play" resolve against it.
#[expect(
    clippy::too_many_lines,
    reason = "one match arm per trigger kind keeps the dispatch readable"
)]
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
        TriggerExpr::CardPlayed { kind, player, filter } => card_played_trigger_matches(
            state,
            event,
            *kind,
            player,
            filter.as_ref(),
            source,
            controller,
        ),
        TriggerExpr::CardDiscarded { filter, player } => card_discarded_trigger_matches(
            state,
            event,
            filter.as_ref(),
            player.as_ref(),
            controller,
        ),
        TriggerExpr::CharacterQuested { card, player } => quest_trigger_matches(
            event,
            card.as_deref(),
            player.as_ref(),
            source,
            controller,
            state,
        ),
        TriggerExpr::CardChosen { chosen } => {
            if event.kind != EventKind::CardChosen {
                return Ok(false);
            }
            // The chosen cards are the event's affected cards; a scope
            // reads the first chosen card's controller ("one of your
            // characters is chosen"), and an unscoped trigger still needs
            // a real choice to have happened.
            match chosen {
                None => Ok(!event.affected_cards.is_empty()),
                Some(player) => {
                    let Some(card) = event.affected_cards.first() else {
                        return Ok(false);
                    };
                    let instance =
                        state.instances.get(card).ok_or(ResolutionError::Unsupported(
                            "a card-chosen event references an unknown card",
                        ))?;
                    trigger_player_matches(state, instance.controller, controller, player)
                }
            }
        }
        TriggerExpr::CharacterSangSong { card } => {
            if event.kind != EventKind::CharacterSangSong {
                return Ok(false);
            }
            // The singer is the event's source. A `card` reference naming
            // the watcher's own card requires the watcher to be the singer;
            // no reference matches any performance.
            match card {
                Some(reference) => {
                    Ok(matches!(&**reference, ReferenceExpr::ThisCard | ReferenceExpr::Source)
                        && event.source == source
                        && source.is_some())
                }
                None => Ok(true),
            }
        }
        TriggerExpr::CardDrawn { player, own_turn } => {
            if event.kind != EventKind::CardDrawn {
                return Ok(false);
            }
            // The drawer is the owner of the drawn card, which is uniform
            // across the turn draw, the Draw effect, and DrawCardOwners.
            let Some(drawn_card) = event.affected_cards.first() else {
                return Ok(false);
            };
            let Some(instance) = state.instances.get(drawn_card) else {
                return Ok(false);
            };
            let drawer = instance.owner;
            // `own_turn` restricts to draws made during the drawer's own
            // turn, so a draw forced during another player's turn does not
            // fire "during their turn, they draw".
            if *own_turn && drawer != state.players.active() {
                return Ok(false);
            }
            match player {
                Some(scope) => trigger_player_matches(state, drawer, controller, scope),
                None => Ok(true),
            }
        }
        TriggerExpr::ObjectReadied { card, player } => ready_trigger_matches(
            event,
            card.as_deref(),
            player.as_ref(),
            source,
            controller,
            state,
        ),
        TriggerExpr::CharacterDamaged { card, victim } => character_damaged_trigger_matches(
            state,
            event,
            card.as_deref(),
            victim.as_ref(),
            source,
            controller,
        ),
        TriggerExpr::DamageRemoved { card, player } => damage_removed_trigger_matches(
            state,
            event,
            card.as_deref(),
            player.as_ref(),
            controller,
        ),
        TriggerExpr::CardLeftPlay { card, player } => card_left_play_trigger_matches(
            state,
            event,
            card.as_deref(),
            player.as_ref(),
            source,
            controller,
        ),
        TriggerExpr::CardMoved { from, to, filter } => card_moved_trigger_matches(
            state,
            event,
            *from,
            *to,
            filter.as_ref(),
            source,
            controller,
        ),
        TriggerExpr::CardInked { inkwell, card } => {
            card_inked_trigger_matches(state, event, inkwell.as_ref(), card.as_ref(), controller)
        }
        TriggerExpr::PaymentApplied { player, kind, amount } => payment_applied_trigger_matches(
            state,
            event,
            player.as_ref(),
            *kind,
            *amount,
            controller,
        ),
        TriggerExpr::ChallengeDeclared { participation } => Ok(event.kind
            == EventKind::ChallengeDeclared
            && challenge_declaration_role_matches(
                state,
                event,
                *participation,
                source,
                controller,
            )),
        TriggerExpr::ChallengeDamageDealt { victim } => challenge_damage_dealt_trigger_matches(
            state,
            event,
            victim.as_ref(),
            source,
            controller,
        ),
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
        TriggerExpr::CharacterMovedToLocation { location, player } => {
            location_move_trigger_matches(
                event,
                location.as_deref(),
                player.as_ref(),
                source,
                controller,
                state,
            )
        }
        TriggerExpr::StartOfTurn => Ok(event.kind == EventKind::StartOfTurnStarted),
        TriggerExpr::EventAtLocation { subject, trigger } => {
            location_event_at_trigger_matches(state, event, *subject, trigger, source, controller)
        }
        TriggerExpr::EndOfTurn => Ok(event.kind == EventKind::EndOfTurnStarted),
    }
}

/// Whether an event satisfies a "while here" location trigger (CR 5.6.6):
/// the subject character read from the event's provenance must be at the
/// watching location, and the inner trigger then matches with the subject
/// as its watcher, so the inner trigger's filters read the event's
/// character rather than the location.
fn location_event_at_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    subject: HereSubject,
    trigger: &crate::expression::values::TriggerExpr,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    // "Here" is the watcher's location: a watcher without an object has no
    // location, so the wrapper never matches. Card-authored validation
    // restricts this trigger to location-kind definitions.
    let Some(watcher) = source else { return Ok(false) };
    // The subject is read from the event's own provenance: the source
    // object for most event kinds, the challenge provenance's banisher
    // for "the character that banished".
    let subject_object = match subject {
        HereSubject::EventSource => event.source,
        HereSubject::Banisher => event.challenge.as_ref().map(|mark| mark.banisher),
    };
    let Some(subject_object) = subject_object else { return Ok(false) };
    // CR 5.6.6: the subject must be at the watching location. A banished
    // subject's object dissolves before triggers scan, so the event's
    // pre-move snapshot answers for it; a live subject reads the current
    // relation.
    let at = match state.objects.get(&subject_object) {
        Some(object) => object.at_location,
        None => event.subject_at_location,
    };
    if at != Some(watcher) {
        return Ok(false);
    }
    event_matches_trigger(state, event, trigger, Some(subject_object), controller)
}

/// Whether a movement event satisfies a `CharacterMovedToLocation` trigger's
/// location reference and player scope (CR 4.7.4). Only the source reference
/// (or none) is supported, mirroring the card-reference shapes of the other
/// location triggers; anything else fails loudly.
fn location_move_trigger_matches(
    event: &crate::state::events::EventRecord,
    location: Option<&ReferenceExpr>,
    player: Option<&PlayerRef>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
    state: &GameState,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::CharacterMovedToLocation {
        return Ok(false);
    }
    if let Some(player) = player {
        if !trigger_player_matches(state, event.controller, controller, player)? {
            return Ok(false);
        }
    }
    match location {
        None => Ok(true),
        Some(ReferenceExpr::Source | ReferenceExpr::ThisCard) => {
            Ok(source.is_some() && event.location == source)
        }
        Some(_) => Err(ResolutionError::Unsupported(
            "location-move trigger only supports the source or no location reference",
        )),
    }
}

/// Whether a play event satisfies a `CardPlayed` trigger's player scope,
/// source relation, and kind/play-option/classification filters.
fn card_played_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    kind: KindFilter,
    player: &PlayerRef,
    filter: Option<&PlayedCardFilter>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::PlayedCard {
        return Ok(false);
    }
    if !trigger_player_matches(state, event.controller, controller, player)? {
        return Ok(false);
    }
    // The source relation compares the event's source — the in-play object
    // the play created — with the watching ability's object, so "another
    // item" excludes the watcher's own play. A trigger without a source
    // (a floating generated trigger with no bound source) can never
    // establish the relation, so Source/OtherThanSource match nothing
    // instead of matching everything.
    let played_by_source = source.is_some() && event.source == source;
    let relation = filter.map_or(PlayedCardSource::Any, |filter| filter.source);
    let source_matches = match relation {
        PlayedCardSource::Any => true,
        PlayedCardSource::Source => played_by_source,
        PlayedCardSource::OtherThanSource => source.is_some() && !played_by_source,
    };
    if !source_matches {
        return Ok(false);
    }
    // The play-option filter reads event provenance, not the
    // definition: it asks how this play happened (CR 4.3.2.2).
    if let Some(play) = filter.and_then(|filter| filter.play) {
        let option_matches =
            event.play_option.as_ref().is_some_and(|option| option.family() == play);
        if !option_matches {
            return Ok(false);
        }
    }
    // The filters read event provenance: instances keep their
    // definition after leaving play, so an action still matches
    // once it has moved to the discard.
    event.affected_cards.iter().try_fold(false, |matched, card| {
        if matched {
            return Ok(true);
        }
        played_card_matches(state, *card, kind, filter, source, controller)
    })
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
    if let Some(owner) = filter.owner.clone() {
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
            PlayerRef::OwnerOf(_) => {
                return Err(ResolutionError::Unsupported(
                    "owner-of-binding references are not valid in banishment trigger filters",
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
    if !state.kind_matches(&instance.definition_id, KindFilter::Character) {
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
/// filters of a play trigger. `source` and `controller` are the watching
/// ability's object and controller: the stat filter's value expression
/// evaluates from the watcher's perspective.
fn played_card_matches(
    state: &GameState,
    card: CardInstanceId,
    kind: KindFilter,
    filter: Option<&PlayedCardFilter>,
    source: Option<ObjectInstanceId>,
    controller: PlayerId,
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
    if let Some(stat) = &filter.stat {
        // The comparison reads the played card's printed definition, the
        // same provenance discipline as the classification and name
        // filters; the value evaluates at trigger time from the watcher's
        // scope, where no effect bindings exist.
        let printed = printed_definition_characteristic(definition, stat.characteristic)?;
        let scope = EvalScope::state_only(source, None, controller);
        let value = state.evaluate_value_with(&stat.value, &scope)?;
        if !stat.op.holds(printed, value) {
            return Ok(false);
        }
    }
    if let Some(cost) = filter.cost {
        return Ok(cost.op.holds(i64::from(definition.cost), i64::from(cost.value)));
    }
    Ok(true)
}

/// One printed definition characteristic, failing loudly when the
/// definition has no such stat: a characteristic comparison against a
/// definition without that stat is unanswerable, not zero.
fn printed_definition_characteristic(
    definition: &crate::schema::CardDefinition,
    characteristic: Characteristic,
) -> Result<i64, ResolutionError> {
    use crate::schema::CardKind;
    let loud = || {
        ResolutionError::Unsupported(
            "the played card's definition has no such printed characteristic",
        )
    };
    match (&definition.kind, characteristic) {
        (CardKind::Character { strength, .. }, Characteristic::Strength) => {
            Ok(i64::from(*strength))
        }
        (
            CardKind::Character { willpower, .. } | CardKind::Location { willpower, .. },
            Characteristic::Willpower,
        ) => Ok(i64::from(*willpower)),
        (
            CardKind::Character { lore, .. } | CardKind::Location { lore, .. },
            Characteristic::Lore,
        ) => Ok(i64::from(*lore)),
        _ => Err(loud()),
    }
}

/// Whether a discard event satisfies the owner scope and the
/// discarded-card filters. "Whose discard" reads the discarded card's
/// owner — the player whose hand the card left — not the event's
/// controller, which names the discarding effect's controller (mirroring
/// the damage victim's owner scope).
fn card_discarded_trigger_matches(
    state: &GameState,
    event: &crate::state::events::EventRecord,
    filter: Option<&DiscardedCardFilter>,
    player: Option<&PlayerRef>,
    controller: PlayerId,
) -> Result<bool, ResolutionError> {
    if event.kind != EventKind::CardDiscarded {
        return Ok(false);
    }
    let Some(discarded) = event.affected_cards.first() else { return Ok(false) };
    let Some(instance) = state.instances.get(discarded) else { return Ok(false) };
    if let Some(player) = player {
        if !trigger_player_matches(state, instance.owner, controller, player)? {
            return Ok(false);
        }
    }
    let Some(filter) = filter else { return Ok(true) };
    if let Some(kind) = filter.kind {
        if !state.kind_matches(&instance.definition_id, kind) {
            return Ok(false);
        }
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
                    "reference-derived names are not valid in discarded-card trigger filters",
                ));
            }
        };
        if !matched {
            return Ok(false);
        }
    }
    Ok(true)
}
