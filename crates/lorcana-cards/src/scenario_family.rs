//! Parameterized scenario families: one declarative behavior shape,
//! instantiated and executed once per member card.
//!
//! A [`ScenarioFamily`] authors a [`ScenarioTemplate`] — the same closed
//! setup/act/expect vocabulary as [`crate::scenario::Scenario`], with typed
//! parameter slots in the positions members vary over — and binds member
//! cards to their parameter values in a manifest. The runner
//! (`crates/lorcana-cards/tests/scenario_families.rs`) instantiates every
//! bound member and executes each instance against the real turn machine,
//! so a family is genuine per-card behavioral evidence, not oracle
//! equality with a verified sibling.
//!
//! # Evidence discipline
//!
//! Each member gets its own executed instance and its own evidence key:
//! [`family_test_bodies`] synthesizes one body per cleanly instantiable
//! member, keyed by [`crate::scenario::scenario_test_name`] — the same
//! `scenario::<card-id>` key space a bespoke scenario for that member
//! would use — and the body quotes only the member's own definition ID, so
//! setup-only cards earn no credit. A member whose parameters cannot be
//! filled gains no body; the runner fails loudly naming it. A member whose
//! behavior diverges fails its instance by name; siblings are unaffected.
//!
//! # Manifest placement
//!
//! The committed registry lives here, as typed Rust data, and is read
//! through the same evidence registry the `gaps` reader uses
//! ([`crate::coverage::devtool::load_evidence`] merges these bodies with
//! the scenario and behavior-source bodies). Keeping the manifest in the
//! evidence registry keeps one source of truth for the runner and the
//! coverage derivation; families are set-scoped, like the per-set
//! representative modules.

use std::collections::{BTreeMap, BTreeSet};

use lorcana_core::expression::keyword::KeywordKind;
use lorcana_core::expression::values::{Characteristic, EventKind};
use lorcana_core::state::Zone;
use serde::{Deserialize, Serialize};

use crate::scenario::{scenario_test_name, Choice, EventExpectation, Scenario};

/// One named parameter slot in a family template.
///
/// The parameter set is closed and typed (design D4): card definitions,
/// ability names, amounts, zones, and readiness are the only dimensions
/// families vary over; anything more exotic stays a bespoke scenario.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Slot {
    /// The member card under test's definition ID.
    CardUnderTest,
    /// A named card-definition slot: filler, setup, and drawn cards.
    Card(String),
    /// A named printed-ability slot.
    Ability(String),
    /// A named amount slot: counts, thresholds, and expected values.
    Amount(String),
    /// A named zone slot.
    Zone(String),
    /// A named readiness slot.
    Ready(String),
}

impl Slot {
    /// The slot's name, or `None` for the implicit card-under-test slot.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::CardUnderTest => None,
            Self::Card(name)
            | Self::Ability(name)
            | Self::Amount(name)
            | Self::Zone(name)
            | Self::Ready(name) => Some(name),
        }
    }
}

/// One member's bound value for a template slot.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum ParamValue {
    /// A card definition ID.
    Card(String),
    /// A printed ability name.
    Ability(String),
    /// A signed amount, converted at instantiation where the target
    /// position is unsigned.
    Amount(i32),
    /// A zone.
    Zone(Zone),
    /// A readiness value.
    Ready(bool),
}

/// The on-disk shape of one family template: a scenario skeleton with
/// typed slots in the positions members vary over.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioTemplate {
    /// The card-under-test position, normally [`Slot::CardUnderTest`].
    pub card: Slot,
    /// Arrangement steps applied before the behavior window opens.
    #[serde(default)]
    pub setup: Vec<TemplateSetup>,
    /// Choices scripted in offer order; concrete, because choice scripting
    /// is not a family parameter.
    #[serde(default)]
    pub choices: Vec<Choice>,
    /// The actions that open and drive the behavior window.
    #[serde(default)]
    pub act: Vec<TemplateAct>,
    /// Assertions checked after the actions resolve. Never empty.
    pub expect: Vec<TemplateExpect>,
}

/// One template arrangement step; mirrors [`crate::scenario::Setup`] with
/// slots in the parameterized positions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum TemplateSetup {
    /// A card placed in a player's hand under a label.
    InHand {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The card-definition slot.
        card: Slot,
    },
    /// A card placed in play under a label.
    InPlay {
        /// The label later steps and assertions refer to.
        label: String,
        /// The controlling player, 1 or 2.
        player: u8,
        /// The card-definition slot.
        card: Slot,
    },
    /// A card placed in a player's discard under a label.
    InDiscard {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The card-definition slot.
        card: Slot,
    },
    /// A card placed on top of a player's deck under a label.
    InDeck {
        /// The label later steps and assertions refer to.
        label: String,
        /// The owning player, 1 or 2.
        player: u8,
        /// The card-definition slot.
        card: Slot,
    },
    /// `count` copies of a card placed facedown and exerted in a player's
    /// inkwell.
    Inkwell {
        /// The inking player, 1 or 2.
        player: u8,
        /// The card-definition slot inked.
        card: Slot,
        /// The count slot.
        count: Slot,
    },
    /// State imposed on an already-placed card.
    Arrangement {
        /// The label of the placed card.
        label: String,
        /// Whether the card ends up ready; `None` leaves the default.
        ready: Option<Slot>,
        /// Whether the card ends up drying; `None` leaves the default.
        drying: Option<bool>,
        /// Damage counters on the card.
        damage: u32,
    },
    /// Sets the active player.
    ActivePlayer(u8),
    /// Sets a player's lore total.
    Lore {
        /// The player, 1 or 2.
        player: u8,
        /// The lore-amount slot.
        amount: Slot,
    },
}

/// One template action; mirrors [`crate::scenario::Act`] with slots in the
/// parameterized positions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum TemplateAct {
    /// Play the labelled card from hand.
    Play(String),
    /// Quest with the labelled character.
    Quest(String),
    /// Declare a challenge between two labelled characters.
    Challenge {
        /// The challenger's label.
        challenger: String,
        /// The defender's label.
        defender: String,
    },
    /// Activate the labelled card's slotted ability.
    Activate {
        /// The card's label.
        label: String,
        /// The ability-name slot.
        ability: Slot,
    },
    /// End the given player's turn.
    EndTurn(u8),
}

/// One template assertion; mirrors [`crate::scenario::Expect`] with slots
/// in the parameterized positions.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub enum TemplateExpect {
    /// The labelled card is in a zone, owned by a player.
    InZone {
        /// The label.
        label: String,
        /// The expected-zone slot.
        zone: Slot,
        /// The owning player, 1 or 2.
        owner: u8,
    },
    /// The labelled card is in play under a controller.
    InPlay {
        /// The label.
        label: String,
        /// The controlling player, 1 or 2.
        controller: u8,
    },
    /// The labelled card's ready / drying / damage state.
    ObjectState {
        /// The label.
        label: String,
        /// The readiness slot.
        ready: Slot,
        /// Whether the card is drying.
        drying: bool,
        /// The damage counters.
        damage: u32,
    },
    /// A player's lore total.
    Lore {
        /// The player, 1 or 2.
        player: u8,
        /// The expected-lore slot.
        amount: Slot,
    },
    /// Whether the labelled card has a keyword.
    Keyword {
        /// The label.
        label: String,
        /// The keyword.
        kind: KeywordKind,
        /// Whether the keyword is present.
        present: bool,
    },
    /// A labelled card's effective characteristic value.
    Characteristic {
        /// The label.
        label: String,
        /// The characteristic.
        which: Characteristic,
        /// The expected value.
        value: i32,
    },
    /// A behavior event matching the expectation.
    Event(EventExpectation),
}

/// One member bound in a family manifest: the card under test plus its
/// parameter values, by slot name.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyMember {
    /// The member card under test's definition ID.
    pub card: String,
    /// The member's bound values, keyed by slot name.
    pub params: BTreeMap<String, ParamValue>,
}

/// One scenario family: a template authored once plus its member manifest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioFamily {
    /// The family's stable ID, unique across the registry.
    pub id: String,
    /// The set the family is scoped to; families never span sets.
    pub set: u8,
    /// The parameterized scenario skeleton.
    pub template: ScenarioTemplate,
    /// The member bindings, each bound to its parameter values.
    pub members: Vec<FamilyMember>,
}

/// The committed family registry: every family manifest, in stable order.
///
/// Families are set-scoped, like the per-set representative modules. The
/// first landing converts the activated count-gate shape — an activated
/// ability gated on a count of card plays this turn, the pattern set 2
/// first verified — for set 3's carrier of that shape.
#[must_use]
pub fn families() -> Vec<ScenarioFamily> {
    vec![activated_count_gate()]
}

/// The activated count-gate family, set 3.
///
/// The shape, mirroring the proven bespoke airfoil scenario: an item in
/// play activates a named ability whose gate counts card plays of a kind
/// this turn. Two plays of the gate filler open the gate, and the
/// activation draws the dealt top card (the event names the item as the
/// draw's source); after the turn boundary — with the count reset and the
/// item re-readied — the same activation exerts the item again and draws
/// nothing. The turn draw takes the middle dealt card, so the three dealt
/// cards pin both windows: the gate draw, the turn draw, and the card the
/// gate must leave in the deck.
fn activated_count_gate() -> ScenarioFamily {
    ScenarioFamily {
        id: "activated_count_gate".to_owned(),
        set: 3,
        template: count_gate_template(),
        members: count_gate_members(),
    }
}

/// The count-gate template: the proven airfoil scenario shape, parameterized.
fn count_gate_template() -> ScenarioTemplate {
    ScenarioTemplate {
        card: Slot::CardUnderTest,
        setup: vec![
            TemplateSetup::InPlay {
                label: "item".to_owned(),
                player: 1,
                card: Slot::CardUnderTest,
            },
            TemplateSetup::InHand {
                label: "act-a".to_owned(),
                player: 1,
                card: Slot::Card("gate_filler".to_owned()),
            },
            TemplateSetup::InHand {
                label: "act-b".to_owned(),
                player: 1,
                card: Slot::Card("gate_filler".to_owned()),
            },
            TemplateSetup::Inkwell {
                player: 1,
                card: Slot::Card("ink_card".to_owned()),
                count: Slot::Amount("ink_count".to_owned()),
            },
            // Dealt bottom-up: the sentinel survives both windows, the
            // turn draw falls to the turn boundary, the target falls to
            // the opened gate.
            TemplateSetup::InDeck {
                label: "gate_sentinel".to_owned(),
                player: 1,
                card: Slot::Card("gate_sentinel".to_owned()),
            },
            TemplateSetup::InDeck {
                label: "turn_draw".to_owned(),
                player: 1,
                card: Slot::Card("turn_draw_card".to_owned()),
            },
            TemplateSetup::InDeck {
                label: "draw_target".to_owned(),
                player: 1,
                card: Slot::Card("draw_target".to_owned()),
            },
        ],
        choices: vec![],
        act: vec![
            // Meet the threshold: play the gate filler twice.
            TemplateAct::Play("act-a".to_owned()),
            TemplateAct::Play("act-b".to_owned()),
            // The gate holds: this activation draws the target.
            TemplateAct::Activate {
                label: "item".to_owned(),
                ability: Slot::Ability("gate_ability".to_owned()),
            },
            // A fresh turn re-readies the item and resets the count;
            // the turn draw takes the middle dealt card.
            TemplateAct::EndTurn(1),
            TemplateAct::EndTurn(2),
            // The gate is shut again: this activation exerts the item
            // and must draw nothing.
            TemplateAct::Activate {
                label: "item".to_owned(),
                ability: Slot::Ability("gate_ability".to_owned()),
            },
        ],
        expect: vec![
            TemplateExpect::Event(EventExpectation {
                kind: EventKind::CardDrawn,
                source: Some("item".to_owned()),
                affected: vec!["draw_target".to_owned()],
            }),
            TemplateExpect::InZone {
                label: "draw_target".to_owned(),
                zone: Slot::Zone("drawn_zone".to_owned()),
                owner: 1,
            },
            // The turn draw lands in the same zone as the gate draw.
            TemplateExpect::InZone {
                label: "turn_draw".to_owned(),
                zone: Slot::Zone("drawn_zone".to_owned()),
                owner: 1,
            },
            TemplateExpect::InZone {
                label: "gate_sentinel".to_owned(),
                zone: Slot::Zone("sentinel_zone".to_owned()),
                owner: 1,
            },
            // The second activation's exert cost left the item exerted.
            TemplateExpect::ObjectState {
                label: "item".to_owned(),
                ready: Slot::Ready("item_ready".to_owned()),
                drying: false,
                damage: 0,
            },
        ],
    }
}

/// The count-gate member manifest: set 3's carrier of the shape.
fn count_gate_members() -> Vec<FamilyMember> {
    vec![FamilyMember {
        card: "airfoil".to_owned(),
        params: BTreeMap::from([
            ("gate_filler".to_owned(), ParamValue::Card("olympus-would-be-that-way".to_owned())),
            ("ink_card".to_owned(), ParamValue::Card("simba-scrappy-cub".to_owned())),
            ("ink_count".to_owned(), ParamValue::Amount(2)),
            ("gate_sentinel".to_owned(), ParamValue::Card("kida-atlantean".to_owned())),
            ("turn_draw_card".to_owned(), ParamValue::Card("robin-hood-beloved-outlaw".to_owned())),
            (
                "draw_target".to_owned(),
                ParamValue::Card("webby-vanderquack-enthusiastic-duck".to_owned()),
            ),
            ("gate_ability".to_owned(), ParamValue::Ability("i_got_to_be_going".to_owned())),
            ("drawn_zone".to_owned(), ParamValue::Zone(Zone::Hand)),
            ("sentinel_zone".to_owned(), ParamValue::Zone(Zone::Deck)),
            ("item_ready".to_owned(), ParamValue::Ready(false)),
        ]),
    }]
}

/// Validates the whole family registry: manifest-level defects refuse the
/// load, the way an empty scenario expectation refuses its catalog.
///
/// # Errors
///
/// Returns a message naming the first offending family or member.
pub fn validate_catalog(families: &[ScenarioFamily]) -> Result<(), String> {
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    for family in families {
        if family.id.is_empty() {
            return Err("a scenario family has an empty id".to_owned());
        }
        if !seen_ids.insert(family.id.clone()) {
            return Err(format!("duplicate scenario family id {}", family.id));
        }
        if family.members.is_empty() {
            return Err(format!(
                "family {} has no members; a member-less manifest is bookkeeping, not evidence",
                family.id
            ));
        }
        if family.template.expect.is_empty() {
            return Err(format!(
                "family {} asserts nothing; every family must carry at least one expectation",
                family.id
            ));
        }
        let mut seen_members: BTreeSet<String> = BTreeSet::new();
        for member in &family.members {
            if member.card.is_empty() {
                return Err(format!("family {} has a member with an empty card id", family.id));
            }
            if !seen_members.insert(member.card.clone()) {
                return Err(format!(
                    "family {} binds member {} more than once",
                    family.id, member.card
                ));
            }
        }
    }
    // Cross-family rule: a member card is bound to exactly one family.
    let mut owner: BTreeMap<&str, &str> = BTreeMap::new();
    for family in families {
        for member in &family.members {
            match owner.get(member.card.as_str()) {
                Some(previous) if *previous != family.id.as_str() => {
                    return Err(format!(
                        "member {} is bound to both families {} and {}",
                        member.card, previous, family.id
                    ));
                }
                _ => {
                    owner.insert(member.card.as_str(), family.id.as_str());
                }
            }
        }
    }
    Ok(())
}

/// Instantiates one member's concrete [`Scenario`] by filling every template
/// slot from the member's bound parameters.
///
/// # Errors
///
/// Returns a message naming the member and the unfillable or wrong-kind
/// parameter when the member's binding cannot fill the family's parameters.
pub fn instantiate(family: &ScenarioFamily, member: &FamilyMember) -> Result<Scenario, String> {
    let card = resolve_slot(family, member, &family.template.card)?;
    let ParamValue::Card(card_id) = card else {
        return Err(format!(
            "family {} member {}: the card-under-test position must hold a card id",
            family.id, member.card
        ));
    };
    let mut setup = Vec::new();
    for step in &family.template.setup {
        setup.push(instantiate_setup(family, member, step)?);
    }
    let mut act = Vec::new();
    for action in &family.template.act {
        act.push(instantiate_act(family, member, action)?);
    }
    let mut expect = Vec::new();
    for assertion in &family.template.expect {
        expect.push(instantiate_expect(family, member, assertion)?);
    }
    let available = template_slot_names(&family.template);
    for name in member.params.keys() {
        if !available.contains(name) {
            return Err(format!(
                "family {} member {}: parameter {name:?} is bound but no template slot uses it",
                family.id, member.card
            ));
        }
    }
    let scenario =
        Scenario { card: card_id, setup, choices: family.template.choices.clone(), act, expect };
    scenario.validate()?;
    Ok(scenario)
}

/// Every named slot a template uses, for stale-parameter detection.
fn template_slot_names(template: &ScenarioTemplate) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    push_slot_name(&mut names, &template.card);
    for step in &template.setup {
        match step {
            TemplateSetup::InHand { card, .. }
            | TemplateSetup::InPlay { card, .. }
            | TemplateSetup::InDiscard { card, .. }
            | TemplateSetup::InDeck { card, .. } => push_slot_name(&mut names, card),
            TemplateSetup::Inkwell { card, count, .. } => {
                push_slot_name(&mut names, card);
                push_slot_name(&mut names, count);
            }
            TemplateSetup::Arrangement { ready, .. } => {
                if let Some(slot) = ready {
                    push_slot_name(&mut names, slot);
                }
            }
            TemplateSetup::ActivePlayer(_) => {}
            TemplateSetup::Lore { amount, .. } => push_slot_name(&mut names, amount),
        }
    }
    for action in &template.act {
        if let TemplateAct::Activate { ability, .. } = action {
            push_slot_name(&mut names, ability);
        }
    }
    for assertion in &template.expect {
        match assertion {
            TemplateExpect::InZone { zone, .. } => push_slot_name(&mut names, zone),
            TemplateExpect::ObjectState { ready, .. } => push_slot_name(&mut names, ready),
            TemplateExpect::Lore { amount, .. } => push_slot_name(&mut names, amount),
            TemplateExpect::InPlay { .. }
            | TemplateExpect::Keyword { .. }
            | TemplateExpect::Characteristic { .. }
            | TemplateExpect::Event(_) => {}
        }
    }
    names
}

fn push_slot_name(names: &mut BTreeSet<String>, slot: &Slot) {
    if let Some(name) = slot.name() {
        names.insert(name.to_owned());
    }
}

fn resolve_slot(
    family: &ScenarioFamily,
    member: &FamilyMember,
    slot: &Slot,
) -> Result<ParamValue, String> {
    match slot {
        Slot::CardUnderTest => Ok(ParamValue::Card(member.card.clone())),
        Slot::Card(name)
        | Slot::Ability(name)
        | Slot::Amount(name)
        | Slot::Zone(name)
        | Slot::Ready(name) => {
            let bound = member.params.get(name.as_str()).ok_or_else(|| {
                format!(
                    "family {} member {}: unfillable parameter {name:?}: no value bound for \
                     slot {slot:?}",
                    family.id, member.card
                )
            })?;
            let kind_ok = matches!(
                (slot, bound),
                (Slot::Card(_), ParamValue::Card(_))
                    | (Slot::Ability(_), ParamValue::Ability(_))
                    | (Slot::Amount(_), ParamValue::Amount(_))
                    | (Slot::Zone(_), ParamValue::Zone(_))
                    | (Slot::Ready(_), ParamValue::Ready(_))
            );
            if !kind_ok {
                return Err(format!(
                    "family {} member {}: parameter {name:?} has the wrong kind for slot \
                     {slot:?}: expected {}, got {bound:?}",
                    family.id,
                    member.card,
                    slot_kind_name(slot)
                ));
            }
            Ok(bound.clone())
        }
    }
}

/// The kind of value a slot demands, for refusal messages.
fn slot_kind_name(slot: &Slot) -> &'static str {
    match slot {
        Slot::CardUnderTest | Slot::Card(_) => "a card definition",
        Slot::Ability(_) => "an ability name",
        Slot::Amount(_) => "an amount",
        Slot::Zone(_) => "a zone",
        Slot::Ready(_) => "a readiness value",
    }
}

fn instantiate_setup(
    family: &ScenarioFamily,
    member: &FamilyMember,
    step: &TemplateSetup,
) -> Result<crate::scenario::Setup, String> {
    use crate::scenario::Setup;
    Ok(match step {
        TemplateSetup::InHand { label, player, card } => Setup::InHand {
            label: label.clone(),
            player: *player,
            card: card_id(family, member, card)?,
        },
        TemplateSetup::InPlay { label, player, card } => Setup::InPlay {
            label: label.clone(),
            player: *player,
            card: card_id(family, member, card)?,
        },
        TemplateSetup::InDiscard { label, player, card } => Setup::InDiscard {
            label: label.clone(),
            player: *player,
            card: card_id(family, member, card)?,
        },
        TemplateSetup::InDeck { label, player, card } => Setup::InDeck {
            label: label.clone(),
            player: *player,
            card: card_id(family, member, card)?,
        },
        TemplateSetup::Inkwell { player, card, count } => Setup::Inkwell {
            player: *player,
            card: card_id(family, member, card)?,
            count: amount_u32(family, member, count)?,
        },
        TemplateSetup::Arrangement { label, ready, drying, damage } => {
            let ready = match ready {
                Some(slot) => Some(bool_of(family, member, slot)?),
                None => None,
            };
            Setup::Arrangement { label: label.clone(), ready, drying: *drying, damage: *damage }
        }
        TemplateSetup::ActivePlayer(player) => Setup::ActivePlayer(*player),
        TemplateSetup::Lore { player, amount } => {
            Setup::Lore { player: *player, amount: amount_u32(family, member, amount)? }
        }
    })
}

fn instantiate_act(
    family: &ScenarioFamily,
    member: &FamilyMember,
    action: &TemplateAct,
) -> Result<crate::scenario::Act, String> {
    use crate::scenario::Act;
    Ok(match action {
        TemplateAct::Play(label) => Act::Play(label.clone()),
        TemplateAct::Quest(label) => Act::Quest(label.clone()),
        TemplateAct::Challenge { challenger, defender } => {
            Act::Challenge { challenger: challenger.clone(), defender: defender.clone() }
        }
        TemplateAct::Activate { label, ability } => {
            Act::Activate { label: label.clone(), ability: ability_name(family, member, ability)? }
        }
        TemplateAct::EndTurn(player) => Act::EndTurn(*player),
    })
}

fn instantiate_expect(
    family: &ScenarioFamily,
    member: &FamilyMember,
    assertion: &TemplateExpect,
) -> Result<crate::scenario::Expect, String> {
    use crate::scenario::Expect;
    Ok(match assertion {
        TemplateExpect::InZone { label, zone, owner } => Expect::InZone {
            label: label.clone(),
            zone: zone_of(family, member, zone)?,
            owner: *owner,
        },
        TemplateExpect::InPlay { label, controller } => {
            Expect::InPlay { label: label.clone(), controller: *controller }
        }
        TemplateExpect::ObjectState { label, ready, drying, damage } => Expect::ObjectState {
            label: label.clone(),
            ready: bool_of(family, member, ready)?,
            drying: *drying,
            damage: *damage,
        },
        TemplateExpect::Lore { player, amount } => {
            Expect::Lore { player: *player, amount: amount_u32(family, member, amount)? }
        }
        TemplateExpect::Keyword { label, kind, present } => {
            Expect::Keyword { label: label.clone(), kind: *kind, present: *present }
        }
        TemplateExpect::Characteristic { label, which, value } => {
            Expect::Characteristic { label: label.clone(), which: *which, value: *value }
        }
        TemplateExpect::Event(event) => Expect::Event(event.clone()),
    })
}

fn card_id(family: &ScenarioFamily, member: &FamilyMember, slot: &Slot) -> Result<String, String> {
    match resolve_slot(family, member, slot)? {
        ParamValue::Card(card) => Ok(card),
        other => Err(slot_kind_error(family, member, slot, &other)),
    }
}

fn ability_name(
    family: &ScenarioFamily,
    member: &FamilyMember,
    slot: &Slot,
) -> Result<String, String> {
    match resolve_slot(family, member, slot)? {
        ParamValue::Ability(name) => Ok(name),
        other => Err(slot_kind_error(family, member, slot, &other)),
    }
}

fn amount_u32(family: &ScenarioFamily, member: &FamilyMember, slot: &Slot) -> Result<u32, String> {
    match resolve_slot(family, member, slot)? {
        ParamValue::Amount(amount) => u32::try_from(amount).map_err(|_| {
            format!(
                "family {} member {}: parameter for slot {slot:?} is negative ({amount})",
                family.id, member.card
            )
        }),
        other => Err(slot_kind_error(family, member, slot, &other)),
    }
}

fn zone_of(family: &ScenarioFamily, member: &FamilyMember, slot: &Slot) -> Result<Zone, String> {
    match resolve_slot(family, member, slot)? {
        ParamValue::Zone(zone) => Ok(zone),
        other => Err(slot_kind_error(family, member, slot, &other)),
    }
}

fn bool_of(family: &ScenarioFamily, member: &FamilyMember, slot: &Slot) -> Result<bool, String> {
    match resolve_slot(family, member, slot)? {
        ParamValue::Ready(ready) => Ok(ready),
        other => Err(slot_kind_error(family, member, slot, &other)),
    }
}

fn slot_kind_error(
    family: &ScenarioFamily,
    member: &FamilyMember,
    slot: &Slot,
    value: &ParamValue,
) -> String {
    format!(
        "family {} member {}: parameter for slot {slot:?} has the wrong kind: expected {}, \
         got {value:?}",
        family.id,
        member.card,
        slot_kind_name(slot)
    )
}

/// Synthesizes one evidence body per cleanly instantiable member, keyed by
/// [`scenario_test_name`].
///
/// A member whose parameters cannot be filled gains no body: the runner
/// fails loudly naming it, and the gaps derivation sees the member without
/// evidence. Two members synthesizing the same key (a duplicate binding
/// that manifest validation should have refused) refuse the load.
///
/// # Errors
///
/// Returns a message when two members synthesize the same evidence key.
pub fn bodies_for(families: &[ScenarioFamily]) -> Result<BTreeMap<String, String>, String> {
    let mut bodies = BTreeMap::new();
    for family in families {
        for member in &family.members {
            let Ok(scenario) = instantiate(family, member) else {
                continue;
            };
            let key = scenario_test_name(&scenario.card);
            let body = format!(
                "family instance of \"{}\": member \"{}\": {} setup steps, {} scripted choices, \
                 {} actions, {} expectations",
                family.id,
                scenario.card,
                scenario.setup.len(),
                scenario.choices.len(),
                scenario.act.len(),
                scenario.expect.len(),
            );
            if bodies.insert(key.clone(), body).is_some() {
                return Err(format!("duplicate family evidence test {key}"));
            }
        }
    }
    Ok(bodies)
}

/// The committed families, validated as one registry.
///
/// # Errors
///
/// Returns a message when the committed registry carries a manifest-level
/// defect.
pub fn committed_families() -> Result<Vec<ScenarioFamily>, String> {
    let families = families();
    validate_catalog(&families)?;
    Ok(families)
}

/// The family evidence bodies for the committed registry: every cleanly
/// instantiable member, keyed by [`scenario_test_name`].
///
/// # Errors
///
/// Returns a message when the registry carries a manifest-level defect or
/// two members synthesize the same evidence key.
pub fn family_test_bodies() -> Result<BTreeMap<String, String>, String> {
    bodies_for(&committed_families()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::{Act, Expect, Setup};

    fn member(card: &str, params: Vec<(&str, ParamValue)>) -> FamilyMember {
        FamilyMember {
            card: card.to_owned(),
            params: params.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        }
    }

    fn amount(name: &str) -> ParamValue {
        ParamValue::Amount(i32::try_from(name.len()).expect("length"))
    }

    #[test]
    fn a_member_less_manifest_refuses_like_empty_expectations() {
        let family = ScenarioFamily {
            id: "empty".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("lore".to_owned()),
                }],
            },
            members: vec![],
        };
        let error = validate_catalog(&[family]).expect_err("member-less manifest must refuse");
        assert!(error.contains("no members"), "{error}");

        let empty_expect = ScenarioFamily {
            id: "quiet".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![],
                expect: vec![],
            },
            members: vec![member("sample", vec![])],
        };
        let error = validate_catalog(&[empty_expect]).expect_err("empty expectations must refuse");
        assert!(error.contains("asserts nothing"), "{error}");
    }

    #[test]
    fn duplicate_and_cross_family_members_refuse() {
        let template = ScenarioTemplate {
            card: Slot::CardUnderTest,
            setup: vec![],
            choices: vec![],
            act: vec![],
            expect: vec![TemplateExpect::Lore {
                player: 1,
                amount: Slot::Amount("lore".to_owned()),
            }],
        };
        let family = |id: &str, cards: Vec<&str>| ScenarioFamily {
            id: id.to_owned(),
            set: 1,
            template: template.clone(),
            members: cards
                .into_iter()
                .map(|card| member(card, vec![("lore", amount("lore"))]))
                .collect(),
        };
        let duplicated = family("dup", vec!["sample", "sample"]);
        let error = validate_catalog(&[duplicated]).expect_err("duplicate member must refuse");
        assert!(error.contains("more than once"), "{error}");

        let split =
            validate_catalog(&[family("one", vec!["shared"]), family("two", vec!["shared"])])
                .expect_err("cross-family member must refuse");
        assert!(split.contains("both families"), "{split}");

        let duplicate_ids =
            validate_catalog(&[family("same", vec!["a"]), family("same", vec!["b"])])
                .expect_err("duplicate family id must refuse");
        assert!(duplicate_ids.contains("duplicate scenario family id"), "{duplicate_ids}");
    }

    #[test]
    fn instantiation_fills_slots_and_is_deterministic() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![TemplateSetup::InPlay {
                    label: "item".to_owned(),
                    player: 1,
                    card: Slot::CardUnderTest,
                }],
                choices: vec![],
                act: vec![TemplateAct::Activate {
                    label: "item".to_owned(),
                    ability: Slot::Ability("ability".to_owned()),
                }],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![member(
                "sample",
                vec![
                    ("ability", ParamValue::Ability("a_b".to_owned())),
                    ("expected_lore", ParamValue::Amount(1)),
                ],
            )],
        };
        let first = instantiate(&family, &family.members[0]).expect("instantiates");
        let second = instantiate(&family, &family.members[0]).expect("instantiates");
        assert_eq!(first, second, "instantiation is deterministic");
        assert_eq!(first.card, "sample");
        assert_eq!(
            first.act,
            vec![Act::Activate { label: "item".to_owned(), ability: "a_b".to_owned() }]
        );
        assert_eq!(
            first.expect,
            vec![Expect::Lore { player: 1, amount: 1 }],
            "amount slots convert to the concrete positions"
        );
        assert!(matches!(first.setup.as_slice(), [Setup::InPlay { .. }]));
    }

    #[test]
    fn an_unfillable_parameter_refuses_naming_member_and_parameter() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![TemplateAct::Activate {
                    label: "item".to_owned(),
                    ability: Slot::Ability("ability".to_owned()),
                }],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![member("sample", vec![("expected_lore", ParamValue::Amount(1))])],
        };
        let error = instantiate(&family, &family.members[0])
            .expect_err("the missing ability parameter must refuse");
        assert!(error.contains("sample"), "names the member: {error}");
        assert!(error.contains("ability"), "names the parameter: {error}");
        assert!(error.contains("unfillable"), "{error}");
    }

    #[test]
    fn a_wrong_kind_parameter_refuses_naming_member_and_parameter() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![member(
                "sample",
                vec![("expected_lore", ParamValue::Card("not-an-amount".to_owned()))],
            )],
        };
        let error = instantiate(&family, &family.members[0])
            .expect_err("the wrong-kind parameter must refuse");
        assert!(error.contains("sample"), "names the member: {error}");
        assert!(error.contains("expected_lore"), "names the parameter: {error}");
        assert!(error.contains("wrong kind"), "{error}");
    }

    #[test]
    fn a_stale_parameter_refuses_instead_of_rotting() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![member(
                "sample",
                vec![("expected_lore", ParamValue::Amount(0)), ("stale", ParamValue::Amount(9))],
            )],
        };
        let error =
            instantiate(&family, &family.members[0]).expect_err("the stale parameter must refuse");
        assert!(error.contains("stale"), "{error}");
    }

    #[test]
    fn a_negative_amount_refuses_loudly() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![TemplateSetup::Inkwell {
                    player: 1,
                    card: Slot::Card("ink".to_owned()),
                    count: Slot::Amount("ink_count".to_owned()),
                }],
                choices: vec![],
                act: vec![],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![member(
                "sample",
                vec![
                    ("ink", ParamValue::Card("ink-card".to_owned())),
                    ("ink_count", ParamValue::Amount(-1)),
                    ("expected_lore", ParamValue::Amount(0)),
                ],
            )],
        };
        let error =
            instantiate(&family, &family.members[0]).expect_err("the negative amount must refuse");
        assert!(error.contains("negative"), "{error}");
    }

    #[test]
    fn evidence_bodies_key_the_member_and_skip_unfillable_members() {
        let family = ScenarioFamily {
            id: "gate".to_owned(),
            set: 1,
            template: ScenarioTemplate {
                card: Slot::CardUnderTest,
                setup: vec![],
                choices: vec![],
                act: vec![],
                expect: vec![TemplateExpect::Lore {
                    player: 1,
                    amount: Slot::Amount("expected_lore".to_owned()),
                }],
            },
            members: vec![
                member("filled", vec![("expected_lore", ParamValue::Amount(1))]),
                member("unfillable", vec![]),
            ],
        };
        let bodies = bodies_for(&[family]).expect("bodies synthesize");
        assert_eq!(bodies.len(), 1, "the unfillable member gains no body: {bodies:?}");
        let body = &bodies["scenario::filled"];
        assert!(body.contains("\"filled\""), "quotes only the member: {body}");
        assert!(!body.contains("unfillable"), "{body}");
    }

    #[test]
    fn the_committed_registry_validates_and_synthesizes() {
        let bodies = family_test_bodies().expect("the committed registry is clean");
        assert!(bodies.contains_key("scenario::airfoil"), "{:?}", bodies.keys());
        let body = &bodies["scenario::airfoil"];
        assert!(body.contains("\"airfoil\""), "{body}");
        // Setup-only cards earn no credit from a family instance.
        for filler in [
            "olympus-would-be-that-way",
            "simba-scrappy-cub",
            "kida-atlantean",
            "robin-hood-beloved-outlaw",
            "webby-vanderquack-enthusiastic-duck",
        ] {
            assert!(
                !bodies.contains_key(&scenario_test_name(filler)),
                "{filler} must not earn credit"
            );
        }
    }
}
