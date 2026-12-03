//! Gamepad vibration for feedback events.

use super::{Feedback, FeedbackEvent, FeedbackSource};
use crate::Rumble;

/// Haptic feedback: the gamepad vibrates when gamepad input has an effect.
///
/// It follows what happens, not which button was pressed: a move vibrates
/// only if the focus actually moved (nothing at the edge of the UI), and
/// Activate only if a widget had the focus. Keyboard input never vibrates.
/// Each kind of feedback can be turned off with `None`. Off by default.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Haptics {
    /// Whether the gamepad vibrates at all. Off by default.
    pub enabled: bool,
    /// The focus moved (D-pad, left stick, LB / RB).
    pub moved: Option<Rumble>,
    /// The focus moved again while a direction is held. Keep it short, so
    /// that fast steps do not merge into a buzz.
    pub repeated: Option<Rumble>,
    /// A widget was activated (clicked, or a text field started or stopped
    /// editing).
    pub activated: Option<Rumble>,
    /// Back was pressed.
    pub back: Option<Rumble>,
    /// Menu (Start) was pressed.
    pub menu: Option<Rumble>,
    /// View (Select) was pressed.
    pub view: Option<Rumble>,
    /// Previous or next tab (LT / RT) was pressed.
    pub tab: Option<Rumble>,
}

impl Default for Haptics {
    fn default() -> Self {
        let rumble = Rumble::default();
        Self {
            enabled: false,
            moved: Some(rumble.with_steps(1)),
            repeated: Some(rumble.with_steps(1)),
            activated: Some(rumble.with_steps(3)),
            back: Some(rumble.with_steps(2)),
            menu: Some(rumble.with_steps(2)),
            view: Some(rumble.with_steps(2)),
            tab: Some(rumble.with_steps(2)),
        }
    }
}

impl Haptics {
    /// The vibration for the first of `events` that came from the gamepad,
    /// if haptic feedback is on.
    pub fn rumble_for(&self, events: &[FeedbackEvent]) -> Option<Rumble> {
        if !self.enabled {
            return None;
        }
        events
            .iter()
            .filter(|e| e.source == FeedbackSource::Gamepad)
            .find_map(|e| match e.feedback {
                Feedback::Moved => self.moved,
                Feedback::Repeated => self.repeated,
                Feedback::Activated => self.activated,
                Feedback::Back => self.back,
                Feedback::Menu => self.menu,
                Feedback::View => self.view,
                Feedback::PreviousTab | Feedback::NextTab => self.tab,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haptics_follow_the_proposed_durations() {
        let haptics = Haptics::default();
        assert!(!haptics.enabled, "off unless the app asks");
        let steps = |r: Option<Rumble>| r.unwrap().duration.as_millis() / 50;
        assert_eq!(steps(haptics.moved), 1);
        assert_eq!(steps(haptics.repeated), 1);
        assert_eq!(steps(haptics.activated), 3);
        assert_eq!(steps(haptics.back), 2);
        assert_eq!(steps(haptics.menu), 2);
        assert_eq!(steps(haptics.view), 2);
        assert_eq!(steps(haptics.tab), 2);
    }

    #[test]
    fn only_gamepad_events_vibrate() {
        let haptics = Haptics {
            enabled: true,
            ..Default::default()
        };
        let event = |feedback, source| FeedbackEvent { feedback, source };
        let keyboard = [event(Feedback::Activated, FeedbackSource::Keyboard)];
        assert_eq!(haptics.rumble_for(&keyboard), None);
        let gamepad = [event(Feedback::Back, FeedbackSource::Gamepad)];
        assert_eq!(haptics.rumble_for(&gamepad), haptics.back);
        assert_eq!(
            Haptics::default().rumble_for(&gamepad),
            None,
            "off by default"
        );
    }
}
