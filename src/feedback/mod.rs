//! Feedback: what keyboard and gamepad input did, reported as events for
//! the application's sounds, and turned into gamepad vibration.

#[cfg(feature = "gilrs")]
mod haptics;
#[cfg(feature = "egui")]
mod tracker;

#[cfg(feature = "gilrs")]
pub use haptics::Haptics;
#[cfg(feature = "egui")]
pub(crate) use tracker::{FeedbackTracker, Intent};

/// Something keyboard or gamepad input did, worth a sound (or any other
/// feedback). Read them with [`crate::EguiPad::feedback`].
///
/// They follow what happened, not which key was pressed: pressing a
/// direction at the edge of the UI, where the focus cannot move, gives no
/// [`Feedback::Moved`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Feedback {
    /// The focus moved (arrows, Tab, D-pad, left stick, LB / RB).
    Moved,
    /// The focus moved again while a direction is held down.
    Repeated,
    /// A focused widget was activated: clicked, or a text field started or
    /// stopped editing.
    Activated,
    /// Back (B, or Escape on the keyboard): it stopped editing a text field
    /// or closed a popup, or the app handled it.
    Back,
    /// [`crate::Action::Menu`] (Start), handled by the app. Like the
    /// actions below (and Back when it reaches the app), reported only once
    /// the app handles it with [`crate::EguiPad::handle`].
    Menu,
    /// [`crate::Action::View`] (Select).
    View,
    /// [`crate::Action::PreviousTab`] (LT, or Alt + Left).
    PreviousTab,
    /// [`crate::Action::NextTab`] (RT, or Alt + Right).
    NextTab,
}

impl Feedback {
    /// The feedback of an action the app handles (see
    /// [`crate::Action::is_handled_by_app`]).
    pub fn of_app_action(action: crate::Action) -> Option<Self> {
        use crate::Action;
        match action {
            Action::Back => Some(Self::Back),
            Action::Menu => Some(Self::Menu),
            Action::View => Some(Self::View),
            Action::PreviousTab => Some(Self::PreviousTab),
            Action::NextTab => Some(Self::NextTab),
            _ => None,
        }
    }

    /// Whether this is the feedback of an action the app handles: reported
    /// only once the app handles it (see [`crate::EguiPad::handle`]).
    pub fn is_for_app(self) -> bool {
        matches!(
            self,
            Self::Back | Self::Menu | Self::View | Self::PreviousTab | Self::NextTab
        )
    }
}

/// Where the input behind a [`FeedbackEvent`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FeedbackSource {
    /// A gamepad button or stick.
    Gamepad,
    /// The keyboard, and actions pushed with [`crate::EguiPad::push_action`].
    Keyboard,
}

/// One thing keyboard or gamepad input did, reported by
/// [`crate::EguiPad::feedback`] for the app to play a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FeedbackEvent {
    /// What happened.
    pub feedback: Feedback,
    /// Which device did it.
    pub source: FeedbackSource,
}

/// All feedback, in one place: which [`FeedbackEvent`]s
/// [`crate::EguiPad::feedback`] reports to the app (for sounds), and the
/// gamepad vibration ([`FeedbackConfig::haptics`]).
///
/// The switches below filter the reported events only: everything is on by
/// default, since events do nothing until the app reads them. Mouse and
/// touch never produce events.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct FeedbackConfig {
    /// Whether any event is reported.
    pub enabled: bool,
    /// Events from the gamepad.
    pub gamepad: bool,
    /// Events from the keyboard (and pushed actions).
    pub keyboard: bool,
    /// [`Feedback::Moved`].
    pub moved: bool,
    /// [`Feedback::Repeated`].
    pub repeated: bool,
    /// [`Feedback::Activated`].
    pub activated: bool,
    /// [`Feedback::Back`].
    pub back: bool,
    /// [`Feedback::Menu`].
    pub menu: bool,
    /// [`Feedback::View`].
    pub view: bool,
    /// Both [`Feedback::PreviousTab`] and [`Feedback::NextTab`].
    pub tabs: bool,
    /// Vibration of the gamepad for the same events, coming from the
    /// gamepad. Off by default.
    #[cfg(feature = "gilrs")]
    pub haptics: Haptics,
}

impl Default for FeedbackConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            gamepad: true,
            keyboard: true,
            moved: true,
            repeated: true,
            activated: true,
            back: true,
            menu: true,
            view: true,
            tabs: true,
            #[cfg(feature = "gilrs")]
            haptics: Haptics::default(),
        }
    }
}

impl FeedbackConfig {
    /// Whether `event` is reported.
    pub fn allows(&self, event: &FeedbackEvent) -> bool {
        let source = match event.source {
            FeedbackSource::Gamepad => self.gamepad,
            FeedbackSource::Keyboard => self.keyboard,
        };
        let kind = match event.feedback {
            Feedback::Moved => self.moved,
            Feedback::Repeated => self.repeated,
            Feedback::Activated => self.activated,
            Feedback::Back => self.back,
            Feedback::Menu => self.menu,
            Feedback::View => self.view,
            Feedback::PreviousTab | Feedback::NextTab => self.tabs,
        };
        self.enabled && source && kind
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(feedback: Feedback, source: FeedbackSource) -> FeedbackEvent {
        FeedbackEvent { feedback, source }
    }

    const PAD: FeedbackSource = FeedbackSource::Gamepad;

    #[test]
    fn config_filters_by_source_and_kind() {
        let all = FeedbackConfig::default();
        let pad_move = event(Feedback::Moved, PAD);
        let key_back = event(Feedback::Back, FeedbackSource::Keyboard);
        assert!(all.allows(&pad_move) && all.allows(&key_back));

        let no_keyboard = FeedbackConfig {
            keyboard: false,
            ..all.clone()
        };
        assert!(no_keyboard.allows(&pad_move) && !no_keyboard.allows(&key_back));

        let no_moves = FeedbackConfig {
            moved: false,
            ..all.clone()
        };
        assert!(!no_moves.allows(&pad_move) && no_moves.allows(&key_back));

        let no_tabs = FeedbackConfig {
            tabs: false,
            ..all.clone()
        };
        assert!(!no_tabs.allows(&event(Feedback::NextTab, PAD)));
        assert!(!no_tabs.allows(&event(Feedback::PreviousTab, PAD)));
        assert!(no_tabs.allows(&event(Feedback::Menu, PAD)));

        let off = FeedbackConfig {
            enabled: false,
            ..all
        };
        assert!(!off.allows(&pad_move) && !off.allows(&key_back));
    }
}
