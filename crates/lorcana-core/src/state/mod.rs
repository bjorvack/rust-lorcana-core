//! Deterministic runtime state for the Lorcana engine.
//!
//! This module owns identity generation, players, zones, stacks, modifiers,
//! events, and the [`GameState`](crate::state::GameState) container.

mod context;
mod eval;
pub mod events;
pub mod game;
pub mod id;
pub mod keyword;
pub mod modifier;
pub mod payment;
pub mod planner;
pub mod player;
pub mod queue;
pub mod rng;
pub mod stack;
pub mod zone;

pub use crate::expression::values::Zone;
pub use context::{Binding, EffectOutcome, PerPlayerPart, ResolutionContext, UsageKey};
pub use eval::{EvalScope, ProposedEventChallenge, ProposedEventFacts};
pub use events::{
    CardInstanceView, Command, EventCause, EventRecord, GameView, ModifierView, ObjectView,
};
pub use game::{
    AbilityInstance, CardInstance, GameEndReason, GameResult, GameState, GameStateError,
    GeneratedEffect, TurnPhase, TurnState, ZoneLocation, ZoneTransition, ZoneTransitionBatch,
};
pub use id::{
    AbilityInstanceId, CardInstanceId, EffectInstanceId, EventId, IdExhausted, IdGenerator,
    KeywordGrantId, ModifierId, ObjectInstanceId, PaymentId, PaymentModifierId, PlayerId,
};
pub use keyword::KeywordGrant;
pub use modifier::{AmountTiming, ApplicationMode, Modifier, ModifierOperation};
pub use payment::{PaymentModifier, PaymentModifierScope, PaymentProvenance, QuotedCost};
pub use planner::{
    DeterministicChoices, ExertEligibility, PayGate, PayThenOutcome, PaymentChoices,
    PaymentContext, PaymentOperation, PaymentPlan, PaymentRecord, ResolvedPlayOption,
};
pub use player::{Player, PlayerOrder, PlayerOrderError};
pub use queue::{BagEntry, EffectContext, QueuedPayload};
pub use rng::DeterministicRng;
pub use stack::{CardStack, Object, StackEntry, StackError};
pub use zone::{PlayerZones, Visibility, ZoneError, ZoneState};
