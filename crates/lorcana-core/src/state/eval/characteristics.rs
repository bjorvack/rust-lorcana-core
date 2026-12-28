//! Effective characteristics, static-ability application, and prevention checks.

use crate::expression::keyword::{Keyword, KeywordKind};
use crate::expression::values::{CardQuery, Characteristic, Duration, KindFilter, PlayerRef, Zone};
use crate::schema::{CardDefinitionId, CardKind};

use crate::state::game::{GameState, GameStateError};
use crate::state::id::{CardInstanceId, ModifierId, ObjectInstanceId, PlayerId};
use crate::state::modifier::{AmountTiming, Modifier, ModifierOperation};

use super::EvalScope;

impl GameState {
    /// The effective value of `characteristic` for `object_id`, clamped to
    /// non-negative gameplay values.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `object_id` is not in play,
    /// or other errors from value evaluation.
    pub fn effective_characteristic(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
    ) -> Result<i32, GameStateError> {
        let raw = self.raw_characteristic_with(object_id, characteristic, &[], 0)?;
        let clamped = raw.clamp(0, i64::from(i32::MAX));
        i32::try_from(clamped).map_err(|_| GameStateError::IntegerOverflow)
    }

    /// The raw signed value of `characteristic` for `object_id`, before
    /// clamping.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError::UnknownObject`] when `object_id` is not in play.
    pub fn raw_characteristic(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
    ) -> Result<i64, GameStateError> {
        self.raw_characteristic_with(object_id, characteristic, &[], 0)
    }

    /// The amount `modifier` currently contributes: the stored amount for a
    /// [`AmountTiming::ResolvedOnce`] modifier, the re-evaluated expression
    /// for a continuous or historical one. Views report this amount for
    /// modifiers whose target is visible; the evaluation may read other
    /// objects and the event log.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when the amount expression cannot be
    /// evaluated or overflows the report range.
    pub fn modifier_display_amount(&self, modifier: &Modifier) -> Result<i32, GameStateError> {
        let amount = match modifier.timing {
            AmountTiming::ResolvedOnce => modifier
                .resolved_amount
                .ok_or(GameStateError::UnsupportedValue("resolved amount missing"))?,
            AmountTiming::Continuous | AmountTiming::Historical => {
                let raw = self.modifier_amount(modifier, &[], 0)?;
                i32::try_from(raw).map_err(|_| GameStateError::IntegerOverflow)?
            }
        };
        Ok(amount)
    }

    pub(super) fn raw_characteristic_with(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
        excluded: &[ModifierId],
        depth: usize,
    ) -> Result<i64, GameStateError> {
        if depth >= 64 {
            return Err(GameStateError::UnsupportedValue(
                "characteristic evaluation depth exceeded: cyclic modifier or static dependency",
            ));
        }
        let object =
            self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        let top = object.stack.top().ok_or(GameStateError::InvalidMove("empty stack"))?;
        let instance = self
            .instances
            .get(&top.instance_id)
            .ok_or(GameStateError::UnknownCard(top.instance_id))?;
        let printed = self.printed_characteristic(&instance.definition_id, characteristic)?;
        let mut current = printed;
        for modifier in self.modifier_registry.characteristic.values() {
            if modifier.target != object_id || modifier.characteristic != characteristic {
                continue;
            }
            if !self.is_modifier_active_at(modifier, depth)? {
                continue;
            }
            if excluded.contains(&modifier.id) {
                continue;
            }
            let amount = self.modifier_amount(modifier, excluded, depth)?;
            current = match modifier.operation {
                ModifierOperation::Add => {
                    current.checked_add(amount).ok_or(GameStateError::IntegerOverflow)?
                }
                ModifierOperation::Subtract => {
                    current.checked_sub(amount).ok_or(GameStateError::IntegerOverflow)?
                }
                ModifierOperation::Set => amount,
                ModifierOperation::Min => current.min(amount),
                ModifierOperation::Max => current.max(amount),
            };
        }
        self.apply_static_modifiers(object_id, characteristic, current, excluded, depth)
    }

    /// Applies the continuous static abilities of every in-play card to a
    /// characteristic calculation. Statics evaluate from current state at
    /// query time rather than snapshotting, so amounts, conditions, and
    /// target scopes react immediately and cease when their source leaves
    /// play. Only the numeric characteristics are applied here; permission
    /// statics belong to the legality paths.
    ///
    /// Cyclic dependency boundary: a static whose amount or target query
    /// reads characteristics re-enters this function. Re-entry depth is
    /// capped so a cyclic encoding — "this character gets +1 strength per
    /// point of its own strength" — fails loudly instead of recursing
    /// forever; acyclic indirection such as counting characters filtered
    /// by a different characteristic evaluates normally.
    fn apply_static_modifiers(
        &self,
        object_id: ObjectInstanceId,
        characteristic: Characteristic,
        mut current: i64,
        excluded: &[ModifierId],
        depth: usize,
    ) -> Result<i64, GameStateError> {
        use crate::expression::ability::StaticModifier;
        use crate::expression::effects::{ModifierCharacteristic, ModifierOperation as StaticOp};

        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::Characteristic {
                target,
                characteristic: modifier_characteristic,
                operation,
                amount,
            } = &static_ability.modifier
            else {
                continue;
            };
            let applies = matches!(
                (modifier_characteristic, characteristic),
                (ModifierCharacteristic::Strength, Characteristic::Strength)
                    | (ModifierCharacteristic::Willpower, Characteristic::Willpower)
                    | (ModifierCharacteristic::Lore, Characteristic::Lore)
            );
            if !applies {
                continue;
            }
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            )
            .with_excluded(excluded)
            .with_depth(depth);
            if !self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                continue;
            }
            let amount_value = self.evaluate_value_with(amount, &scope)?;
            current = match operation {
                StaticOp::Add => {
                    current.checked_add(amount_value).ok_or(GameStateError::IntegerOverflow)?
                }
                StaticOp::Subtract => {
                    current.checked_sub(amount_value).ok_or(GameStateError::IntegerOverflow)?
                }
                StaticOp::Set => amount_value,
            };
        }
        Ok(current)
    }

    /// Every in-play card-printed static ability paired with its source
    /// object, validating the duration rule shared by all static scans. A
    /// card-printed static is continuous while its source is in play; the
    /// in-play scan already establishes that, so any other duration has no
    /// printed meaning and must not silently drop.
    pub(crate) fn in_play_static_abilities(
        &self,
    ) -> Vec<(&crate::state::stack::Object, &crate::expression::ability::StaticAbility)> {
        use crate::expression::ability::AbilityExpr;
        let mut found = Vec::new();
        for source_object in self.objects.values() {
            if !source_object.is_in_play() {
                continue;
            }
            let Some(top) = source_object.stack.top() else { continue };
            let Some(instance) = self.instances.get(&top.instance_id) else { continue };
            let Some(definition) = self.definitions.get(&instance.definition_id) else {
                continue;
            };
            for ability in &definition.abilities {
                if let AbilityExpr::Static(static_ability) = ability {
                    found.push((source_object, static_ability.as_ref()));
                }
            }
        }
        found
    }

    /// Whether one static ability's target matches `object_id`, checking the
    /// printed-duration rule, the ability's condition, and the target scope
    /// against the source object's controller perspective.
    fn static_target_matches(
        &self,
        static_ability: &crate::expression::ability::StaticAbility,
        target: &crate::expression::ability::StaticTarget,
        source_object: &crate::state::stack::Object,
        object_id: ObjectInstanceId,
        scope: &EvalScope,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::StaticTarget;
        if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
            return Err(GameStateError::UnsupportedValue(
                "card static abilities with durations other than while-source-in-play",
            ));
        }
        if let Some(condition) = &static_ability.condition {
            if !self.evaluate_condition_with(condition, scope)? {
                return Ok(false);
            }
        }
        match target {
            StaticTarget::Source => Ok(source_object.id == object_id),
            StaticTarget::Query(query) => {
                self.static_query_matches(object_id, query, source_object, scope)
            }
            StaticTarget::AnyOf(queries) => {
                for query in queries {
                    if self.static_query_matches(object_id, query, source_object, scope)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    /// The keyword instances continuously granted to `object` by in-play
    /// static abilities. Unlike effect-created grants these carry no runtime
    /// identity or duration of their own: they exist exactly while the source
    /// is in play and the ability's condition holds, so object-leaves-play
    /// cleanup and expiry never apply to them.
    ///
    /// Keyword evaluation is a fresh root at depth zero: no characteristic
    /// calculation reads keywords, so a grant's condition or target query can
    /// never cycle back into this scan.
    pub(super) fn static_keyword_instances(
        &self,
        object_id: ObjectInstanceId,
        kind: KeywordKind,
        depth: usize,
    ) -> Result<Vec<&Keyword>, GameStateError> {
        use crate::expression::ability::StaticModifier;
        let mut granted = Vec::new();
        for (source_object, static_ability) in self.in_play_static_abilities() {
            // Every listed keyword applies exactly like a separate
            // single-keyword grant, so a multi-keyword static only
            // evaluates its target when it grants the queried kind.
            let (target, keywords): (&crate::expression::ability::StaticTarget, Vec<&Keyword>) =
                match &static_ability.modifier {
                    StaticModifier::GrantKeyword { target, keyword } => {
                        if keyword.kind() != kind {
                            continue;
                        }
                        (target, vec![keyword])
                    }
                    StaticModifier::GrantKeywords { target, keywords } => {
                        let matching: Vec<&Keyword> =
                            keywords.iter().filter(|keyword| keyword.kind() == kind).collect();
                        if matching.is_empty() {
                            continue;
                        }
                        (target, matching)
                    }
                    _ => continue,
                };
            // Only a static granting the queried kind evaluates its target
            // at all. Besides being semantically identical for the boolean
            // and valued-sum callers, this is what makes acyclic
            // cross-static chains terminate: a Reckless granter's
            // Evasive-filtered target is never evaluated while answering an
            // Evasive question, so only genuine keyword cycles hit the cap.
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            )
            .with_depth(depth);
            if self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                granted.extend(keywords);
            }
        }
        Ok(granted)
    }

    /// The activated ability a static `StaticModifier::GrantAbility`
    /// grants to `object_id`, resolved from the granting card's definition
    /// while the static's source is in play, its condition holds, and the
    /// object matches the target. Continuous by construction: the bearer
    /// set re-evaluates from current state at every query.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a target scope or condition cannot
    /// be evaluated.
    pub(crate) fn statically_granted_activated_ability(
        &self,
        object_id: ObjectInstanceId,
        ability: &crate::expression::ability::AbilityId,
    ) -> Result<Option<crate::expression::ability::ActivatedAbility>, GameStateError> {
        use crate::expression::ability::{AbilityExpr, StaticModifier};
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::GrantAbility { target, ability: granted } =
                &static_ability.modifier
            else {
                continue;
            };
            if granted != ability {
                continue;
            }
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            );
            if !self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                continue;
            }
            let Some(top) = source_object.stack.top() else { continue };
            let Some(instance) = self.instances.get(&top.instance_id) else { continue };
            let Some(definition) = self.definitions.get(&instance.definition_id) else { continue };
            for expr in &definition.abilities {
                if let AbilityExpr::Activated(activated) = expr {
                    let id = crate::expression::ability::effective_ability_id(
                        Some(&activated.id),
                        activated.name.as_deref(),
                    );
                    if id.as_ref() == Some(ability) {
                        return Ok(Some((**activated).clone()));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Whether any in-play static prevention denies `permission` to
    /// `object`. Prevention supersedes permissions (CR 1.2.2) and is
    /// monotonic — one matching source is enough — so no stacking or
    /// duration comparison applies. Like continuous keyword grants this is
    /// a fresh evaluation root at depth zero: no characteristic or keyword
    /// calculation reads prevention state.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition or target query
    /// cannot be evaluated.
    pub fn prevention_applies(
        &self,
        object_id: ObjectInstanceId,
        permission: crate::expression::ability::Permission,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::StaticModifier;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::Prevent { target, permission: denied } = &static_ability.modifier
            else {
                continue;
            };
            if *denied != permission {
                continue;
            }
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            );
            if self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The total continuous singing-cost modification in-play statics apply
    /// to `object` ("characters count as having +2 cost to sing songs while
    /// here"), summed over every matching
    /// [`StaticModifier::SingingCost`](crate::expression::ability::StaticModifier::SingingCost).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition, target query,
    /// or amount cannot be evaluated, or the sum overflows.
    pub fn static_singing_cost_modification(
        &self,
        object_id: ObjectInstanceId,
    ) -> Result<i64, GameStateError> {
        use crate::expression::ability::StaticModifier;
        let mut total = 0_i64;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::SingingCost { target, amount } = &static_ability.modifier else {
                continue;
            };
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            );
            if !self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                continue;
            }
            total = total
                .checked_add(self.evaluate_value_with(amount, &scope)?)
                .ok_or(GameStateError::IntegerOverflow)?;
        }
        Ok(total)
    }

    /// Whether any in-play static permission grant permits `grant` on
    /// `object` ("while you have no cards in your hand, this character can
    /// challenge ready characters"). Mirrors [`Self::prevention_applies`]:
    /// monotonic, one matching source is enough, and a fresh evaluation root
    /// at depth zero.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition or target query
    /// cannot be evaluated.
    pub fn static_permission_grant_applies(
        &self,
        object_id: ObjectInstanceId,
        grant: crate::expression::ability::PermissionGrant,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::StaticModifier;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::GrantPermission { target, grant: granted } =
                &static_ability.modifier
            else {
                continue;
            };
            if *granted != grant {
                continue;
            }
            let scope = EvalScope::state_only(
                Some(source_object.id),
                Some(object_id),
                source_object.controller,
            );
            if self.static_target_matches(
                static_ability,
                target,
                source_object,
                object_id,
                &scope,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether any in-play static prevention denies playing `definition` to
    /// `player`. Prevention supersedes permissions (CR 1.2.2): the denial is
    /// checked at the play's declaration like the other preventions, so an
    /// affected play is illegal, not merely more expensive.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition cannot be
    /// evaluated or its player scope cannot resolve.
    pub fn play_prevention_applies(
        &self,
        player: PlayerId,
        definition: &crate::schema::CardDefinition,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::StaticModifier;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::PreventPlay { players, kind } = &static_ability.modifier else {
                continue;
            };
            if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
                return Err(GameStateError::UnsupportedValue(
                    "card static abilities with durations other than while-source-in-play",
                ));
            }
            let scope =
                EvalScope::state_only(Some(source_object.id), None, source_object.controller);
            if let Some(condition) = &static_ability.condition {
                if !self.evaluate_condition_with(condition, &scope)? {
                    continue;
                }
            }
            let covered = match players {
                PlayerRef::You => source_object.controller == player,
                PlayerRef::Opponent => {
                    self.players.opponents_of(source_object.controller)?.contains(&player)
                }
                PlayerRef::Any => true,
                PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                    return Err(GameStateError::UnsupportedValue(
                        "prevent-play statics cannot scope to the iterated player or a bound \
                         card's owner",
                    ));
                }
            };
            if !covered {
                continue;
            }
            let kind_matches = match kind {
                KindFilter::Any => true,
                required => self.kind_matches(&definition.id, *required),
            };
            if kind_matches {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The number of normal ink actions `player` may take this turn.
    ///
    /// The base allowance is one; every active continuous additional-ink
    /// static adds its own allowance, so duplicate copies stack by card
    /// text. Normal uses are counted from command-caused `InkedCard`
    /// events in the current turn, which means direct effect insertion
    /// neither consumes nor resets the allowance and replaying the source
    /// cannot refresh uses already taken.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static condition or player scope
    /// cannot be evaluated.
    pub fn normal_ink_allowance(&self, player: PlayerId) -> Result<u32, GameStateError> {
        use crate::expression::ability::StaticModifier;
        let mut allowance = 1_u32;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::AdditionalInk { player: player_ref, amount } =
                &static_ability.modifier
            else {
                continue;
            };
            if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
                return Err(GameStateError::UnsupportedValue(
                    "card static abilities with durations other than while-source-in-play",
                ));
            }
            let scope =
                EvalScope::state_only(Some(source_object.id), None, source_object.controller);
            if let Some(condition) = &static_ability.condition {
                if !self.evaluate_condition_with(condition, &scope)? {
                    continue;
                }
            }
            let applies = match player_ref {
                PlayerRef::You => player == source_object.controller,
                PlayerRef::Opponent => {
                    self.players.opponents_of(source_object.controller)?.contains(&player)
                }
                PlayerRef::Any => true,
                PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                    return Err(GameStateError::UnsupportedValue(
                        "binding and iterated player references are not valid in an additional-ink static",
                    ));
                }
            };
            if applies {
                allowance =
                    allowance.checked_add(*amount).ok_or(GameStateError::IntegerOverflow)?;
            }
        }
        Ok(allowance)
    }

    /// Whether the hand card `card` of `player` counts as inkable under an
    /// in-play static ("all cards in your hand count as having ◉", CR
    /// 4.2.2). The ink action's legality check consults this for cards
    /// whose printed definition is not inkable. Two static shapes grant it:
    /// the dedicated whole-hand
    /// [`crate::expression::ability::StaticModifier::HandInkable`], and the
    /// generic [`crate::expression::ability::StaticModifier::Characteristic`]
    /// carrying
    /// [`crate::expression::effects::ModifierCharacteristic::Inkable`] over a
    /// hand-zone query, which covers every hand card the query matches. One
    /// matching source is enough.
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition, duration, or
    /// scope cannot be evaluated.
    pub fn hand_card_counts_as_inkable(
        &self,
        card: CardInstanceId,
        player: PlayerId,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::{StaticModifier, StaticTarget};
        use crate::expression::effects::ModifierCharacteristic;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            // `None` targets the whole hand (the dedicated grant); `Some`
            // names the hand query an inkable characteristic static scopes.
            let (player_ref, hand_query) = match &static_ability.modifier {
                StaticModifier::HandInkable { player: player_ref } => (player_ref, None),
                StaticModifier::Characteristic {
                    target: StaticTarget::Query(query),
                    characteristic: ModifierCharacteristic::Inkable,
                    operation: crate::expression::effects::ModifierOperation::Set,
                    ..
                } => (&query.owner, Some(query)),
                StaticModifier::Characteristic {
                    characteristic: ModifierCharacteristic::Inkable,
                    ..
                } => {
                    return Err(GameStateError::UnsupportedValue(
                        "an inkable rule modifier needs a hand-zone query target and a set \
                         operation",
                    ));
                }
                _ => continue,
            };
            if static_ability.duration != Duration::IndefiniteWhileSourceInPlay {
                return Err(GameStateError::UnsupportedValue(
                    "card static abilities with durations other than while-source-in-play",
                ));
            }
            let scope =
                EvalScope::state_only(Some(source_object.id), None, source_object.controller);
            if let Some(condition) = &static_ability.condition {
                if !self.evaluate_condition_with(condition, &scope)? {
                    continue;
                }
            }
            let covers_player = match player_ref {
                PlayerRef::You => player == source_object.controller,
                PlayerRef::Opponent => {
                    self.players.opponents_of(source_object.controller)?.contains(&player)
                }
                PlayerRef::Any => true,
                PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                    return Err(GameStateError::UnsupportedValue(
                        "binding and iterated player references are not valid in a hand-inkable static",
                    ));
                }
            };
            if !covers_player {
                continue;
            }
            match hand_query {
                // The dedicated grant covers the whole hand.
                None => return Ok(true),
                Some(query) => {
                    if query.zone != Zone::Hand {
                        return Err(GameStateError::UnsupportedValue(
                            "the inkable rule modifier is scoped to the hand only",
                        ));
                    }
                    if self.card_matches_query(card, None, query, &scope)? {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Whether any continuous static challenge limiter prevents the
    /// proposed challenger/defender pair. The relation is evaluated at
    /// challenge declaration rather than precomputed on either object (CR
    /// 4.6.4.3); prevention supersedes permission (CR 1.2.2).
    ///
    /// # Errors
    ///
    /// Returns [`GameStateError`] when a static's condition or target query
    /// cannot be evaluated.
    pub fn relational_challenge_prevention_applies(
        &self,
        challenger: ObjectInstanceId,
        defender: ObjectInstanceId,
    ) -> Result<bool, GameStateError> {
        use crate::expression::ability::StaticModifier;
        for (source_object, static_ability) in self.in_play_static_abilities() {
            let StaticModifier::PreventChallenge { challenger: challenger_query, protected } =
                &static_ability.modifier
            else {
                continue;
            };
            let defender_scope = EvalScope::state_only(
                Some(source_object.id),
                Some(defender),
                source_object.controller,
            );
            if !self.static_target_matches(
                static_ability,
                protected,
                source_object,
                defender,
                &defender_scope,
            )? {
                continue;
            }
            let challenger_scope = EvalScope::state_only(
                Some(source_object.id),
                Some(challenger),
                source_object.controller,
            );
            if self.static_query_matches(
                challenger,
                challenger_query,
                source_object,
                &challenger_scope,
            )? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a static ability's target query matches one in-play object.
    /// Zone and owner are scan-level constraints, so they are evaluated
    /// here relative to the source object; the remaining filters reuse the
    /// ordinary per-card matcher with the source object as the reference
    /// scope, which is what makes `exclude: Source` mean the source card.
    fn static_query_matches(
        &self,
        object_id: ObjectInstanceId,
        query: &CardQuery,
        source_object: &crate::state::stack::Object,
        scope: &EvalScope<'_>,
    ) -> Result<bool, GameStateError> {
        // Only in-play objects carry effective characteristics, so a
        // non-play zone or a stack-position constraint can never match;
        // that is vacuity, not a dropped clause.
        if query.zone != Zone::Play || query.stack_position.is_some() {
            return Ok(false);
        }
        let target_object =
            self.objects.get(&object_id).ok_or(GameStateError::UnknownObject(object_id))?;
        let owner_matches = match &query.owner {
            PlayerRef::You => target_object.controller == source_object.controller,
            PlayerRef::Opponent => self
                .players
                .opponents_of(source_object.controller)?
                .contains(&target_object.controller),
            PlayerRef::Any => true,
            PlayerRef::Iterated | PlayerRef::OwnerOf(_) => {
                return Err(GameStateError::UnsupportedValue(
                    "binding and iterated player references are not valid in a static ability target query",
                ))
            }
        };
        if !owner_matches {
            return Ok(false);
        }
        let top = target_object.stack.top().ok_or(GameStateError::InvalidMove("empty stack"))?;
        self.card_matches_query(top.instance_id, Some(object_id), query, scope)
    }
    fn printed_characteristic(
        &self,
        definition_id: &CardDefinitionId,
        characteristic: Characteristic,
    ) -> Result<i64, GameStateError> {
        let definition = self
            .definitions
            .get(definition_id)
            .ok_or_else(|| GameStateError::UnknownDefinition(definition_id.clone()))?;
        match &definition.kind {
            CardKind::Character { strength, willpower, lore, .. } => match characteristic {
                Characteristic::Strength => Ok(i64::from(*strength)),
                Characteristic::Willpower => Ok(i64::from(*willpower)),
                Characteristic::Lore => Ok(i64::from(*lore)),
            },
            // Locations have Willpower and Lore but no Strength (CR 5.6.5,
            // CR 4.6.8.3); a Strength read yields zero.
            CardKind::Location { willpower, lore, .. } => match characteristic {
                Characteristic::Strength => Ok(0),
                Characteristic::Willpower => Ok(i64::from(*willpower)),
                Characteristic::Lore => Ok(i64::from(*lore)),
            },
            _ => Ok(0),
        }
    }

    fn modifier_amount(
        &self,
        modifier: &Modifier,
        excluded: &[ModifierId],
        depth: usize,
    ) -> Result<i64, GameStateError> {
        match modifier.timing {
            AmountTiming::ResolvedOnce => modifier
                .resolved_amount
                .map(i64::from)
                .ok_or(GameStateError::UnsupportedValue("resolved amount missing")),
            AmountTiming::Continuous | AmountTiming::Historical => {
                // Continuous and historical amounts are re-evaluated on each query;
                // historical expressions read from the event log.
                let source_object = modifier
                    .source
                    .and_then(|s| self.durations.generated.get(&s))
                    .and_then(|e| e.source);
                let controller = modifier
                    .source
                    .and_then(|s| self.durations.generated.get(&s))
                    .map_or(self.players.active(), |e| e.controller);
                let mut next_excluded = excluded.to_vec();
                next_excluded.push(modifier.id);
                let scope = EvalScope::state_only(source_object, Some(modifier.target), controller)
                    .with_excluded(&next_excluded)
                    .with_depth(depth);
                self.evaluate_value_with(&modifier.amount, &scope)
            }
        }
    }
}
