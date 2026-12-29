//! Bound banish costs: a `BanishBound` cost part banishes the selected
//! cards, records them under its payment binding together with their
//! last-known characteristics (CR 6.7.7), and the paying ability's effect
//! compares against what the paid card was — the "Banish one of your
//! characters with Reckless to banish chosen character with less {S} than
//! that character" wording the primitive exists for.
#![expect(clippy::expect_used, reason = "integration fixtures stay loud by design")]

use crate::support::{
    arrange_in_play, character, clear_hand, item, machine, player_ids, rejection,
};
use lorcana_core::expression::ability::{
    AbilityExpr, AbilityId, ActivatedAbility, StaticAbility, StaticModifier, StaticTarget,
};
use lorcana_core::expression::cost::CostExpr;
use lorcana_core::expression::effects::{EffectExpr, ModifierOperation, ObjectTarget};
use lorcana_core::expression::keyword::{Keyword, KeywordKind};
use lorcana_core::expression::values::{
    BindingId, CardQuery, CardSelection, Characteristic, Chooser, ComparisonOp, Distinctness,
    Duration, KindFilter, PaymentPurpose, PlayerRef, Quantity, ReferenceExpr, SelectionVisibility,
    StatFilter, UsagePolicy, ValueExpr, Zone,
};
use lorcana_core::schema::CardDefinition;
use lorcana_core::state::events::EventCause;
use lorcana_core::state::planner::{plan_payment, DeterministicChoices, PaymentContext};
use lorcana_core::state::GameState;
use lorcana_core::state::Visibility;
use lorcana_core::turn::{RejectionKind, TurnCommand};

/// A Reckless character with printed strength 2.
fn reckless(id: &str) -> CardDefinition {
    let mut def = character(id, "Reckless Raider", "Test", 2, [2, 3, 1], vec![]);
    def.keywords = vec![Keyword::Reckless];
    def
}

/// "Your characters with Reckless get +2 {S}": a continuous static whose
/// target query keyword-filters Reckless characters of the source's
/// controller.
fn strength_booster() -> CardDefinition {
    let mut query = CardQuery::new(Zone::Play, PlayerRef::You, KindFilter::Character);
    query.keyword = Some(KeywordKind::Reckless);
    let mut def = character("test-booster", "War Banner", "Test", 2, [1, 3, 1], vec![]);
    def.abilities = vec![AbilityExpr::Static(Box::new(StaticAbility {
        id: None,
        name: None,
        text: None,
        condition: None,
        duration: Duration::IndefiniteWhileSourceInPlay,
        modifier: StaticModifier::Characteristic {
            target: StaticTarget::Query(Box::new(query)),
            characteristic: lorcana_core::expression::effects::ModifierCharacteristic::Strength,
            operation: ModifierOperation::Add,
            amount: Box::new(ValueExpr::Fixed(2)),
        },
    }))];
    def
}

/// A plain character the cost cannot select and the effect can target.
fn plain(id: &str) -> CardDefinition {
    character(id, "Plain Bystander", "Test", 3, [3, 4, 1], vec![])
}

/// The DiveBomb-shaped activated ability: "Banish one of your characters
/// with Reckless to banish chosen character with less {S} than that
/// character." The dependent effect targets a character whose strength is
/// less than the paid card's; the cost's kind and keyword filters are
/// parameters so the fixture can select other shapes.
fn banisher(
    target_owner: PlayerRef,
    cost_kind: KindFilter,
    cost_keyword: Option<KeywordKind>,
) -> CardDefinition {
    let mut def = character("test-banisher", "Dive Bomber", "Test", 3, [2, 4, 1], vec![]);
    def.abilities = vec![AbilityExpr::Activated(Box::new(ActivatedAbility {
        id: AbilityId::new("divebomb").expect("ability id"),
        name: Some("DIVEBOMB".to_owned()),
        text: Some(
            "Banish one of your characters with Reckless to banish chosen \
             character with less {S} than that character."
                .to_owned(),
        ),
        cost: CostExpr::BanishBound {
            selection: Box::new(CardSelection {
                query: CardQuery {
                    keyword: cost_keyword,
                    zone: Zone::Play,
                    owner: PlayerRef::You,
                    card_type: cost_kind,
                    not_card_type: None,
                    classifications: None,
                    name: None,
                    inks: None,
                    cost: None,
                    state: None,
                    stack_position: None,
                    stat: None,
                    group: None,
                    filter_group: None,
                    exclude: None,
                    at_location: None,
                    dynamic_cost: None,
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            }),
            bind: BindingId::new("paid_reckless").expect("binding"),
        },
        usage_policy: UsagePolicy::Unlimited,
        effect: EffectExpr::Banish {
            target: ObjectTarget::Select(Box::new(CardSelection {
                query: CardQuery {
                    stat: Some(StatFilter {
                        characteristic: Characteristic::Strength,
                        op: ComparisonOp::Less,
                        value: Box::new(ValueExpr::Stat {
                            characteristic: Characteristic::Strength,
                            of: Box::new(ReferenceExpr::PaidWith(
                                BindingId::new("paid_reckless").expect("binding"),
                            )),
                        }),
                    }),
                    ..CardQuery::new(Zone::Play, target_owner, KindFilter::Character)
                },
                quantity: Quantity::Exactly(1),
                chooser: Chooser::default(),
                visibility: SelectionVisibility::default(),
                distinct_by: Distinctness::default(),
            })),
            bind: None,
        },
    }))];
    def
}

#[test]
fn the_comparison_reads_the_paid_cards_last_known_strength() {
    let (p1, p2) = player_ids();
    let (mut machine, _f) = machine();
    let booster = strength_booster();
    let raider = reckless("test-raider");
    let victim = plain("test-victim");
    let banisher_def =
        banisher(PlayerRef::Opponent, KindFilter::Character, Some(KeywordKind::Reckless));
    machine.state_mut().add_definition(booster.clone());
    machine.state_mut().add_definition(raider.clone());
    machine.state_mut().add_definition(victim.clone());
    machine.state_mut().add_definition(banisher_def.clone());
    clear_hand(&mut machine, p1);
    // The raider's printed strength is 2; the banner's static raises it to
    // 4 while it is in play. The victim's 3 is only less than 4: a read of
    // the printed 2 would find no legal target at all.
    let (_, banner) = arrange_in_play(&mut machine, p1, &booster);
    let (raider_card, _) = arrange_in_play(&mut machine, p1, &raider);
    let (_, victim_object) = arrange_in_play(&mut machine, p2, &victim);
    let (_, banisher_object) = arrange_in_play(&mut machine, p1, &banisher_def);
    let victim_card = machine
        .state()
        .objects
        .get(&victim_object)
        .expect("victim object")
        .top_instance()
        .expect("victim top card");
    assert_eq!(
        machine.state().effective_characteristic(banner, Characteristic::Strength).expect("stat"),
        1
    );
    let raider_object = machine.state().object_for_instance(raider_card).expect("object");
    assert_eq!(
        machine
            .state()
            .effective_characteristic(raider_object, Characteristic::Strength)
            .expect("stat"),
        4,
        "the static boost applies while the raider is in play"
    );

    machine
        .submit(TurnCommand::ActivateAbility {
            object: banisher_object,
            ability: AbilityId::new("divebomb").expect("ability id"),
        })
        .expect("activate");
    // The dependent effect chooses its target from one candidate: the
    // victim is the only opposing character still in play.
    machine.submit_cards(&[victim_card]).expect("choose the weaker character");

    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&raider_card),
        "the cost banished the Reckless character"
    );
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p2)
            .expect("discard")
            .contains(&victim_card),
        "the dependent banish read the paid card's last-known strength: 3 < 4"
    );

    // The payment record itself carries the last-known snapshot.
    let record = machine.state().payments.history.last().expect("payment");
    assert_eq!(record.purpose, PaymentPurpose::ActivateAbility);
    let paid = record
        .payment_bindings
        .get(&BindingId::new("paid_reckless").expect("binding"))
        .expect("the bound banish recorded its payment");
    assert_eq!(paid.cards, vec![raider_card]);
    assert_eq!(
        paid.last_known.get(&(raider_card, Characteristic::Strength)),
        Some(&4),
        "the record holds the boosted strength, not the printed 2 (CR 6.7.7)"
    );
}

#[test]
fn a_read_of_an_unrecorded_characteristic_fails_loudly() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // The cost banishes an item in play; items carry no characteristics, so
    // the strength read has no recorded or printed answer.
    let trinket = item("test-trinket", "Banishable Trinket", 1);
    let banisher_def = banisher(PlayerRef::You, KindFilter::Item, None);
    machine.state_mut().add_definition(trinket.clone());
    machine.state_mut().add_definition(banisher_def.clone());
    clear_hand(&mut machine, p1);
    let (trinket_card, _) = arrange_in_play(&mut machine, p1, &trinket);
    let (_, banisher_object) = arrange_in_play(&mut machine, p1, &banisher_def);

    let error = machine
        .submit(TurnCommand::ActivateAbility {
            object: banisher_object,
            ability: AbilityId::new("divebomb").expect("ability id"),
        })
        .expect_err("an item payment cannot answer a strength read");
    assert!(
        matches!(error, lorcana_core::turn::TurnError::Resolution(_)),
        "the unanswerable read fails loudly: {error:?}"
    );
    assert_eq!(machine.state().lore_of(p1).expect("lore"), 0, "the failed read gained nothing");
    assert!(
        machine
            .state()
            .zones
            .cards_in_zone(Zone::Discard, p1)
            .expect("discard")
            .contains(&trinket_card),
        "the banish payment itself applied before the loud failure"
    );
}

#[test]
fn an_unpayable_bound_banish_rejects_the_activation() {
    let (p1, _p2) = player_ids();
    let (mut machine, _f) = machine();
    // No Reckless character is in play, so the cost cannot be paid; the
    // activation is rejected before any part applies (CR 4.4.3.4).
    let bystander = plain("test-bystander");
    let banisher_def =
        banisher(PlayerRef::Opponent, KindFilter::Character, Some(KeywordKind::Reckless));
    machine.state_mut().add_definition(bystander.clone());
    machine.state_mut().add_definition(banisher_def.clone());
    let (_, _) = arrange_in_play(&mut machine, p1, &bystander);
    let (_, banisher_object) = arrange_in_play(&mut machine, p1, &banisher_def);
    let before = machine.state().clone();

    let rejection = rejection(machine.submit(TurnCommand::ActivateAbility {
        object: banisher_object,
        ability: AbilityId::new("divebomb").expect("ability id"),
    }));
    assert!(
        matches!(rejection.kind, RejectionKind::UnpayableCost { .. }),
        "the bound banish has no candidate: {rejection:?}"
    );
    assert_eq!(*machine.state(), before, "nothing was applied");
}

#[test]
fn a_planned_banish_bound_records_its_paid_card_and_last_known_strength() {
    // The plan-level seam: planning is pure, so the snapshot reads the
    // pre-payment state — exactly what the cards were just before the
    // payment moved them out of play.
    let (p1, _p2) = player_ids();
    let mut state = GameState::new(7, &[lorcana_core::state::Player::new(p1)]).expect("state");
    let booster = strength_booster();
    let raider = reckless("test-plan-raider");
    state.add_definition(booster.clone());
    state.add_definition(raider.clone());
    let (_, banner) = arrange_in_play_state(&mut state, p1, &booster);
    let (raider_card, _) = arrange_in_play_state(&mut state, p1, &raider);
    let _ = banner;

    let mut cost_query = CardQuery::new(Zone::Play, PlayerRef::You, KindFilter::Character);
    cost_query.keyword = Some(KeywordKind::Reckless);
    let cost = CostExpr::BanishBound {
        selection: Box::new(CardSelection {
            query: cost_query,
            quantity: Quantity::Exactly(1),
            chooser: Chooser::default(),
            visibility: SelectionVisibility::default(),
            distinct_by: Distinctness::default(),
        }),
        bind: BindingId::new("paid_reckless").expect("binding"),
    };
    let ctx =
        PaymentContext::for_effect(PaymentPurpose::ActivateAbility, p1, None, EventCause::Command);
    let plan = plan_payment(&state, &cost, &ctx, &mut DeterministicChoices).expect("plan");
    let binding = plan
        .payment_bindings
        .get(&BindingId::new("paid_reckless").expect("binding"))
        .expect("the planned payment records the card it will banish");
    assert_eq!(binding.cards, vec![raider_card]);
    assert_eq!(
        binding.last_known.get(&(raider_card, Characteristic::Strength)),
        Some(&4),
        "the plan snapshots the boosted strength before the banish applies"
    );
    assert_eq!(
        binding.last_known.get(&(raider_card, Characteristic::Lore)),
        Some(&1),
        "unboosted characteristics are recorded alongside"
    );
}

/// Places a definition's new instance into play for a bare state, mirroring
/// the turn-machine helper without needing a turn machine.
fn arrange_in_play_state(
    state: &mut GameState,
    player: lorcana_core::state::PlayerId,
    definition: &CardDefinition,
) -> (lorcana_core::state::CardInstanceId, lorcana_core::state::ObjectInstanceId) {
    let card = state.create_instance(definition.id.clone(), player).expect("create");
    state.place_card(card, Zone::Play, player, Visibility::FaceUp, Some(player)).expect("play");
    let object = state.object_for_instance(card).expect("object");
    (card, object)
}
