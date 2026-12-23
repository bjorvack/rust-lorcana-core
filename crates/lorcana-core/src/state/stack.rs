//! Shift stacks and in-play objects.
//!
//! A stack is an ordered set of card instances with shared ready, exerted,
//! drying, and damage state. Only the top card supplies current characteristics.
//! Cards underneath are not considered in play even though the stack is in
//! the play zone.

use std::fmt;

use crate::schema::CardDefinitionId;

use super::id::{AbilityInstanceId, CardInstanceId, ObjectInstanceId, PlayerId};
use super::zone::Visibility;

/// One card in a stack.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StackEntry {
    /// The physical card instance in this position.
    pub instance_id: CardInstanceId,
    /// Who can see this card's face. The top card is usually [`Visibility::FaceUp`].
    pub visibility: Visibility,
    /// The original definition of this card, preserved for last-known
    /// information and audit.
    pub definition_id: CardDefinitionId,
}

impl StackEntry {
    /// Creates a stack entry.
    #[must_use]
    pub fn new(
        instance_id: CardInstanceId,
        visibility: Visibility,
        definition_id: CardDefinitionId,
    ) -> Self {
        Self { instance_id, visibility, definition_id }
    }

    /// Whether this entry's face is public.
    #[must_use]
    pub fn is_public(&self) -> bool {
        matches!(self.visibility, Visibility::FaceUp | Visibility::Revealed)
    }
}

/// An ordered stack of card instances.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CardStack {
    /// Entries ordered from bottom (index `0`) to top (last index).
    entries: Vec<StackEntry>,
}

impl CardStack {
    /// Creates a stack containing a single card.
    #[must_use]
    pub fn singleton(entry: StackEntry) -> Self {
        Self { entries: vec![entry] }
    }

    /// The top entry of the stack, if any.
    #[must_use]
    pub fn top(&self) -> Option<&StackEntry> {
        self.entries.last()
    }

    /// The top entry, mutable.
    #[must_use]
    pub fn top_mut(&mut self) -> Option<&mut StackEntry> {
        self.entries.last_mut()
    }

    /// All cards underneath the top card.
    #[must_use]
    pub fn underneath(&self) -> &[StackEntry] {
        if self.entries.is_empty() {
            &[]
        } else {
            let last = self.entries.len() - 1;
            &self.entries[..last]
        }
    }

    /// Places a card on top of the stack.
    pub fn push_top(&mut self, entry: StackEntry) {
        self.entries.push(entry);
    }

    /// Removes the top card and returns it.
    pub fn pop_top(&mut self) -> Option<StackEntry> {
        self.entries.pop()
    }

    /// The number of cards in the stack.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.entries.len()
    }

    /// Extracts a card at `index`. This is an explicit operation; the default
    /// stack move is atomic and should be used instead whenever possible.
    ///
    /// # Errors
    ///
    /// Returns [`StackError::InvalidIndex`] when `index` is out of bounds.
    pub fn extract(&mut self, index: usize) -> Result<StackEntry, StackError> {
        if index >= self.entries.len() {
            return Err(StackError::InvalidIndex);
        }
        Ok(self.entries.remove(index))
    }

    /// All entries from bottom to top.
    #[must_use]
    pub fn entries(&self) -> &[StackEntry] {
        &self.entries
    }

    /// All entries from bottom to top, mutable.
    pub fn entries_mut(&mut self) -> &mut [StackEntry] {
        &mut self.entries
    }
}

/// An error manipulating a stack.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StackError {
    /// The requested stack position does not exist.
    InvalidIndex,
}

impl fmt::Display for StackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIndex => f.write_str("invalid stack index"),
        }
    }
}

impl std::error::Error for StackError {}

/// An in-play game object: a stack plus shared state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Object {
    /// The object lifetime identifier.
    pub id: ObjectInstanceId,
    /// The player controlling this object.
    pub controller: PlayerId,
    /// The ordered card stack.
    pub stack: CardStack,
    /// Whether the object is ready (true) or exerted (false).
    pub ready: bool,
    /// Whether the object has dried this turn.
    pub drying: bool,
    /// Damage currently on the object.
    pub damage: u32,
    /// Challenge damage taken since the last game state check (CR 1.8.1.4);
    /// cleared when a check completes, so only in-window damage attributes
    /// a later banishment to the challenge.
    pub challenge_damage: Option<crate::state::events::ChallengeDamageMark>,
    /// Ability instances currently on this object. Removed when the object
    /// leaves play; generated effects outlive the object.
    pub abilities: Vec<AbilityInstanceId>,
    /// The in-play location this character is at (CR 4.7, CR 5.6.6). Always
    /// `None` for non-character objects and cleared when either the character
    /// or the location leaves play.
    pub at_location: Option<ObjectInstanceId>,
}

impl Object {
    /// Creates a new in-play object from a single card.
    #[must_use]
    pub fn new(id: ObjectInstanceId, controller: PlayerId, entry: StackEntry, ready: bool) -> Self {
        Self {
            id,
            controller,
            stack: CardStack::singleton(entry),
            ready,
            drying: false,
            damage: 0,
            challenge_damage: None,
            abilities: Vec::new(),
            at_location: None,
        }
    }

    /// The top card's instance ID, if any.
    #[must_use]
    pub fn top_instance(&self) -> Option<CardInstanceId> {
        self.stack.top().map(|e| e.instance_id)
    }

    /// Whether this object counts as in play. A face-down object, or an object
    /// with no cards, is not in play.
    #[must_use]
    pub fn is_in_play(&self) -> bool {
        self.stack.top().is_some_and(|entry| {
            entry.visibility == Visibility::FaceUp || entry.visibility == Visibility::Revealed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_card_supplies_characteristics_and_underneath_are_hidden() {
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");
        let top = StackEntry::new(CardInstanceId::new(1), Visibility::FaceUp, def.clone());
        let bottom = StackEntry::new(CardInstanceId::new(2), Visibility::FaceUp, def);

        let mut stack = CardStack::singleton(bottom);
        stack.push_top(top);

        assert_eq!(stack.top().expect("top").instance_id, CardInstanceId::new(1));
        assert_eq!(stack.underneath().len(), 1);
        assert_eq!(stack.underneath()[0].instance_id, CardInstanceId::new(2));
    }

    #[test]
    fn face_down_object_is_not_in_play() {
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");
        let entry = StackEntry::new(CardInstanceId::new(1), Visibility::FaceDown, def);
        let object = Object::new(ObjectInstanceId::new(1), PlayerId::new(1), entry, true);

        assert!(!object.is_in_play());
    }

    #[test]
    fn shifting_onto_an_exerted_stack_inherits_exerted_state() {
        let def = "ariel-spectacular-singer".parse::<CardDefinitionId>().expect("valid id");
        let bottom = StackEntry::new(CardInstanceId::new(2), Visibility::FaceUp, def.clone());
        let mut object = Object::new(ObjectInstanceId::new(1), PlayerId::new(1), bottom, false);

        let top = StackEntry::new(CardInstanceId::new(1), Visibility::FaceUp, def);
        object.stack.push_top(top);

        // The new top card inherits the stack's exerted state.
        assert!(!object.ready);
        assert!(object.is_in_play());
    }
}
