//! Turning input and focus changes into [`FeedbackEvent`]s.

use egui::{Event, Id, Key};

use super::{Feedback, FeedbackEvent, FeedbackSource};
use crate::Action;

/// What the input of one pass asked for, before egui applies it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Intent {
    /// A focus move, and whether it repeats a held direction.
    pub moves: Option<bool>,
    pub activates: bool,
    pub back: bool,
}

impl Intent {
    /// The intent of gamepad (or pushed) `actions`; `repeated` tells whether
    /// their navigation was an auto-repeat step.
    pub fn of_actions(actions: &[Action], repeated: bool) -> Self {
        let moves = actions
            .iter()
            .any(|a| matches!(a, Action::Navigate(_) | Action::Next | Action::Previous));
        Self {
            moves: moves.then_some(repeated),
            activates: actions.contains(&Action::Activate),
            back: actions.contains(&Action::Back),
        }
    }

    /// The intent of keyboard `events`. `editing` tells whether a text
    /// field is being edited, where Enter and Space are text, not a click.
    pub fn of_keys(events: &[Event], editing: bool) -> Self {
        let mut intent = Self::default();
        for event in events {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            let shift_tab = *key == Key::Tab && modifiers.shift_only();
            if modifiers.any() && !shift_tab {
                continue;
            }
            match key {
                Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Tab => {
                    let repeated = intent.moves.unwrap_or(true) && *repeat;
                    intent.moves = Some(repeated);
                }
                Key::Enter | Key::Space if !editing => intent.activates = true,
                Key::Escape => intent.back = true,
                _ => {}
            }
        }
        intent
    }
}

/// Turns input into [`FeedbackEvent`]s from its effect.
///
/// Activate and Back are reported at once. A move is checked once egui has
/// applied it: egui moves the focus at the end of the pass that received
/// the input, so the result is known at the start of the next one.
#[derive(Debug, Default)]
pub(crate) struct FeedbackTracker {
    pending: Option<PendingMove>,
}

#[derive(Debug)]
struct PendingMove {
    /// The focus before the move.
    before: Option<Id>,
    repeated: bool,
    source: FeedbackSource,
    /// Whether the pass that applies the move has begun.
    applying: bool,
}

impl FeedbackTracker {
    /// For the input of a pass, before it is applied, with `focused` the
    /// widget that has the focus. Appends the events known at once to `out`.
    pub fn on_input(
        &mut self,
        intent: Intent,
        source: FeedbackSource,
        focused: Option<Id>,
        out: &mut Vec<FeedbackEvent>,
    ) {
        let mut push = |feedback| out.push(FeedbackEvent { feedback, source });
        if intent.activates && focused.is_some() {
            push(Feedback::Activated);
        }
        if intent.back {
            push(Feedback::Back);
        }
        if let Some(repeated) = intent.moves {
            self.pending = Some(PendingMove {
                before: focused,
                repeated,
                source,
                applying: false,
            });
        }
    }

    /// At the start of every pass, with `focused` the widget that has the
    /// focus. Appends the move, if one was applied, to `out`.
    pub fn on_begin_pass(&mut self, focused: Option<Id>, out: &mut Vec<FeedbackEvent>) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        if !pending.applying {
            pending.applying = true;
            return;
        }
        let Some(pending) = self.pending.take() else {
            return;
        };
        if focused.is_some() && focused != pending.before {
            out.push(FeedbackEvent {
                feedback: if pending.repeated {
                    Feedback::Repeated
                } else {
                    Feedback::Moved
                },
                source: pending.source,
            });
        }
    }

    /// Whether a move waits for the next pass to be checked.
    pub fn is_waiting(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Direction;
    use egui::Modifiers;

    const DOWN: Action = Action::Navigate(Direction::Down);
    const PAD: FeedbackSource = FeedbackSource::Gamepad;

    fn id(n: u64) -> Option<Id> {
        Some(Id::unique(n))
    }

    fn event(feedback: Feedback, source: FeedbackSource) -> FeedbackEvent {
        FeedbackEvent { feedback, source }
    }

    /// A move from focus `before` that egui turns into `after`. Returns the
    /// events of each pass: input and applying pass together, then the next.
    fn events_of_move(
        intent: Intent,
        before: Option<Id>,
        after: Option<Id>,
    ) -> (Vec<FeedbackEvent>, Vec<FeedbackEvent>) {
        let mut tracker = FeedbackTracker::default();
        let mut early = Vec::new();
        tracker.on_input(intent, PAD, before, &mut early);
        tracker.on_begin_pass(before, &mut early);
        assert!(tracker.is_waiting());
        let mut next = Vec::new();
        tracker.on_begin_pass(after, &mut next);
        assert!(!tracker.is_waiting());
        (early, next)
    }

    #[test]
    fn a_move_is_reported_once_the_focus_moved() {
        let (early, next) = events_of_move(Intent::of_actions(&[DOWN], false), id(1), id(2));
        assert!(early.is_empty(), "too early: {early:?}");
        assert_eq!(next, [event(Feedback::Moved, PAD)]);
    }

    #[test]
    fn a_held_direction_is_reported_as_repeated() {
        let (_, next) = events_of_move(Intent::of_actions(&[DOWN], true), id(1), id(2));
        assert_eq!(next, [event(Feedback::Repeated, PAD)]);
    }

    #[test]
    fn a_move_against_the_edge_is_not_reported() {
        let (_, next) = events_of_move(Intent::of_actions(&[DOWN], false), id(1), id(1));
        assert!(next.is_empty());
    }

    #[test]
    fn the_first_focus_counts_as_a_move() {
        let (_, next) = events_of_move(Intent::of_actions(&[DOWN], false), None, id(1));
        assert_eq!(next, [event(Feedback::Moved, PAD)]);
    }

    #[test]
    fn activate_is_reported_only_on_a_focused_widget() {
        let mut tracker = FeedbackTracker::default();
        let intent = Intent::of_actions(&[Action::Activate], false);
        let mut out = Vec::new();
        tracker.on_input(intent, PAD, None, &mut out);
        assert!(out.is_empty());
        tracker.on_input(intent, PAD, id(1), &mut out);
        assert_eq!(out, [event(Feedback::Activated, PAD)]);
    }

    #[test]
    fn back_is_reported() {
        let mut tracker = FeedbackTracker::default();
        let mut out = Vec::new();
        tracker.on_input(Intent::of_actions(&[Action::Back], false), PAD, None, &mut out);
        assert_eq!(out, [event(Feedback::Back, PAD)]);
    }

    fn key(key: Key, repeat: bool, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        }
    }

    #[test]
    fn keys_are_read_as_intents() {
        let none = Modifiers::NONE;
        let of = |events: &[Event]| Intent::of_keys(events, false);
        assert_eq!(of(&[key(Key::ArrowDown, false, none)]).moves, Some(false));
        assert_eq!(of(&[key(Key::ArrowDown, true, none)]).moves, Some(true));
        assert_eq!(of(&[key(Key::Tab, false, Modifiers::SHIFT)]).moves, Some(false));
        assert_eq!(of(&[key(Key::ArrowDown, false, Modifiers::CTRL)]).moves, None);
        assert!(of(&[key(Key::Enter, false, none)]).activates);
        assert!(of(&[key(Key::Space, false, none)]).activates);
        assert!(of(&[key(Key::Escape, false, none)]).back);
        let released = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: none,
        };
        assert_eq!(of(&[released]), Intent::default());
    }

    #[test]
    fn enter_and_space_are_text_while_editing() {
        let none = Modifiers::NONE;
        let events = [key(Key::Enter, false, none), key(Key::Space, false, none)];
        assert!(!Intent::of_keys(&events, true).activates);
    }
}
