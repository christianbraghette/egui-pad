//! The configuration of [`super::ActionInjector`].

use std::time::Duration;

use egui::{Key, Modifiers};

use crate::{Action, Direction};

/// The kind of device the user is currently driving the UI with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum InputModality {
    /// Mouse, touch, pen.
    #[default]
    Pointer,
    /// Keyboard or gamepad: focus-driven navigation.
    Directional,
}

/// When a widget should hold the focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FocusPolicy {
    /// Nothing is focused until the first arrow press or gamepad direction.
    /// Suits pointer-first UIs that also work with keyboard and gamepad.
    #[default]
    OnInput,
    /// A widget is focused from the first frame. Whenever the focus is lost
    /// while using keyboard or gamepad (a screen changes, a dialog closes),
    /// it comes back at once. Suits keyboard- and gamepad-first UIs.
    Always,
}

/// A key together with the exact modifiers that must be held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct KeyBinding {
    /// The modifiers, all of which and no others must be held.
    pub modifiers: Modifiers,
    /// The key.
    pub key: Key,
}

impl KeyBinding {
    /// `key` with exactly `modifiers` held.
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }

    fn matches(&self, key: Key, modifiers: Modifiers) -> bool {
        self.key == key && modifiers.matches_exact(self.modifiers)
    }
}

/// Keyboard shortcuts for the actions of gamepad buttons. By default:
///
/// - Escape: Back (B); Shift + Escape: close everything and go back (X),
///   also by holding Escape where [`InjectorConfig::escape_hold`] is set;
/// - Alt + M: Menu (Start); Alt + V: View (Select);
/// - Shift + F10: context menu (Y);
/// - Alt + Left / Right: previous / next tab;
/// - Alt + Up / Down: scroll up / down;
/// - Alt + Shift + Left / Right: scroll sideways (Shift turns scrolling
///   sideways, as with the mouse wheel).
///
/// Alt rather than Ctrl: Ctrl + arrows are taken by macOS (Spaces, Mission
/// Control), and Ctrl + Alt + arrows by many Linux desktops (workspaces) and
/// by AltGr on Windows. Any [`Action`] can be bound, e.g. [`Action::Menu`].
///
/// While a text field is being edited, only the shortcuts on Escape work:
/// the other keys belong to the text (Alt or Ctrl + arrows move the cursor
/// by word). Holding a shortcut repeats only scrolling.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct KeyMap {
    /// The shortcuts, each a key with its modifiers and its action. The
    /// first that matches wins.
    pub bindings: Vec<(KeyBinding, Action)>,
}

impl Default for KeyMap {
    fn default() -> Self {
        let alt = |key| KeyBinding::new(Modifiers::ALT, key);
        let alt_shift = |key| KeyBinding::new(Modifiers::ALT | Modifiers::SHIFT, key);
        Self {
            bindings: vec![
                (KeyBinding::new(Modifiers::NONE, Key::Escape), Action::Back),
                (
                    KeyBinding::new(Modifiers::SHIFT, Key::Escape),
                    Action::CloseAll,
                ),
                (alt(Key::M), Action::Menu),
                (alt(Key::V), Action::View),
                (alt(Key::ArrowLeft), Action::PreviousTab),
                (alt(Key::ArrowRight), Action::NextTab),
                (alt(Key::ArrowUp), Action::Scroll(Direction::Up)),
                (alt(Key::ArrowDown), Action::Scroll(Direction::Down)),
                (alt_shift(Key::ArrowLeft), Action::Scroll(Direction::Left)),
                (alt_shift(Key::ArrowRight), Action::Scroll(Direction::Right)),
                // The context menu shortcut of Windows and most Linux
                // desktops.
                (
                    KeyBinding::new(Modifiers::SHIFT, Key::F10),
                    Action::ContextMenu,
                ),
            ],
        }
    }
}

impl KeyMap {
    /// The action bound to `key` with `modifiers`, if any.
    pub fn action_for(&self, key: Key, modifiers: Modifiers) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(binding, _)| binding.matches(key, modifiers))
            .map(|(_, action)| *action)
    }
}

/// Configuration for [`super::ActionInjector`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct InjectorConfig {
    /// When a widget holds the focus.
    pub focus_policy: FocusPolicy,
    /// When nothing has the focus, the first arrow key gives it to a widget
    /// instead of being ignored. Gamepad navigation always behaves this way.
    pub focus_on_first_arrow: bool,
    /// When the focus has to be given to a widget, prefer the one that had it
    /// most recently and is still on screen (e.g. the button that opened a
    /// closed dialog) over the first widget.
    pub restore_focus: bool,
    /// Scroll the focused widget into view when focus moves by keyboard or
    /// gamepad.
    pub scroll_to_focus: bool,
    /// Keyboard shortcuts for tabs, scrolling and other actions.
    pub keys: KeyMap,
    /// How sliders (and custom widgets that use the arrows) take the
    /// arrows of their axis.
    pub slider_mode: SliderMode,
    /// Show the tooltip of the focused widget, as if the mouse rested on
    /// it, when the focus moves by keyboard or gamepad. egui-pad puts the
    /// pointer on the widget; the tooltip appears after egui's own delay
    /// (`Style::interaction::tooltip_delay`).
    pub tooltip_on_focus: bool,
    /// Holding Escape this long does what X does ([`Action::CloseAll`]); a
    /// shorter press is Back, sent when Escape is released. `None`: Escape
    /// is Back as soon as it is pressed.
    ///
    /// On by default (half a second) on the web only, where browsers based
    /// on Chromium keep Shift + Escape, the shortcut of X, for themselves.
    #[cfg_attr(feature = "serde", serde(with = "optional_seconds"))]
    pub escape_hold: Option<Duration>,
}

#[cfg(feature = "serde")]
mod optional_seconds {
    use std::time::Duration;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Duration>, s: S) -> Result<S::Ok, S::Error> {
        value.map(|d| d.as_secs_f64()).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Duration>, D::Error> {
        Ok(Option::<f64>::deserialize(d)?.map(Duration::from_secs_f64))
    }
}

/// How a focused slider takes the arrows of its axis (Left / Right for a
/// horizontal one), and custom widgets that use the arrows
/// ([`super::ActionInjector::set_focus_lock_filter`]) too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SliderMode {
    /// Like a text field: focusing the slider does not adjust it, every
    /// arrow moves the focus. Activate starts adjusting, Activate or Back
    /// stops.
    #[default]
    Activate,
    /// At once: the arrows of its axis change the value, the others leave
    /// it. Quick, but those arrows cannot leave it: a widget beside a
    /// horizontal slider is reached from the rows above or below, and a
    /// vertical slider with nothing beside it is left with Next / Previous.
    Direct,
}

impl Default for InjectorConfig {
    fn default() -> Self {
        Self {
            focus_policy: FocusPolicy::OnInput,
            focus_on_first_arrow: true,
            restore_focus: true,
            scroll_to_focus: true,
            keys: KeyMap::default(),
            slider_mode: SliderMode::default(),
            tooltip_on_focus: true,
            escape_hold: cfg!(target_arch = "wasm32").then_some(Duration::from_millis(500)),
        }
    }
}
