//! # egui-pad
//!
//! Makes any [egui](https://docs.rs/egui) UI usable with mouse, touch,
//! keyboard **and gamepad**, without device-specific code in the UI.
//!
//! Write the UI once, as usual. egui-pad turns keyboard and gamepad input
//! into device-independent [`Action`]s (navigate, activate, back…) and hands
//! them to egui, which already knows how to click the focused widget.
//! egui-pad fills in what egui lacks for a couch-friendly UI:
//!
//! - **Arrow navigation like on a TV**: egui-pad moves the focus itself,
//!   along rows and columns. Left and right stay on the row (skipping
//!   disabled widgets, stopping at its end); up and down go to the next
//!   row, preferring the widget in line. egui's own search, which picks the
//!   closest widget in a 90° cone, often jumps between rows. Focus groups
//!   ([`EguiPad::group`]) let areas such as a sidebar move as one block,
//!   and Back from a content area can go to its sidebar
//!   ([`EguiPad::group_with_back`]). Custom widgets that use arrows say so
//!   with [`EguiPad::set_focus_lock_filter`].
//! - **Gamepad input** through [gilrs](https://docs.rs/gilrs): D-pad and left
//!   stick to move (with auto-repeat), A to activate, B to go back, LB / RB
//!   for previous / next, right stick to scroll. Optional haptic feedback
//!   ([`Haptics`]): the gamepad vibrates when the focus moves or a widget is
//!   activated.
//! - **Focus that is never lost**: it can be there from the first frame
//!   ([`FocusPolicy::Always`]); it comes back to where it was after a dialog
//!   closes; switching screens ([`EguiPad::screen`]) it goes to where it was
//!   on that screen; it moves into modal dialogs and stays there.
//! - **Text fields that work like on a TV**: focusing a field does not edit
//!   it, so the arrows keep moving the focus. Activate (or typing) starts
//!   editing; Back stops it.
//! - **Popups**: arrows go into an open combo box, menu or colour picker.
//!   Back closes the innermost one (a submenu before its menu), giving the
//!   focus back to the widget that opened it. [`Action::CloseAll`] stops
//!   editing, closes them all and goes back in the app in one press, and
//!   [`Action::ContextMenu`] opens the focused widget's context menu.
//! - **Sliders** work like text fields: Activate starts adjusting them
//!   ([`SliderMode::Activate`]), or, with [`SliderMode::Direct`], the
//!   arrows along them move them at once.
//! - **Tooltips** of the focused widget show as if the mouse rested on it
//!   ([`InjectorConfig::tooltip_on_focus`]).
//! - **Scrolling that follows the focus** inside [`egui::ScrollArea`]s.
//! - **Feedback events** ([`EguiPad::feedback`]): what keyboard and gamepad
//!   input did (the focus moved, a widget was activated, Back), for the
//!   app to play sounds. egui itself has none.
//!
//! ## Quick start
//!
//! Install the [`EguiPad`] plugin once. It works with every egui integration
//! (eframe, egui-winit, egui-sdl2, macroquad…), because egui itself calls it.
//!
//! ```no_run
//! # #[cfg(feature = "egui")] {
//! # let ctx = egui::Context::default();
//! use egui_pad::{EguiPad, PadConfig};
//!
//! // Once, at startup. For a keyboard/gamepad-first UI, use
//! // `PadConfig::directional_first()` to have a widget focused from the start.
//! EguiPad::install(&ctx, PadConfig::default());
//!
//! // In the UI code, the only gamepad-specific question an app may ask:
//! if EguiPad::handle(&ctx, egui_pad::Action::Back) {
//!     // close the current screen
//! }
//! # }
//! ```
//!
//! ## Controls
//!
//! | Action | Gamepad (default) | Keyboard |
//! |---|---|---|
//! | [`Action::Navigate`] | D-pad, left stick | arrows |
//! | [`Action::Next`] / [`Action::Previous`] | RB / LB | Tab / Shift+Tab |
//! | [`Action::Activate`] | A (South) | Enter, Space |
//! | [`Action::Back`] | B (East) | Escape |
//! | [`Action::CloseAll`] | X (West) | Shift + Escape (on the web also Escape held) |
//! | [`Action::ContextMenu`] | Y (North) | Shift + F10 |
//! | [`Action::Scroll`] | right stick | Alt + Up / Down, Alt + Shift + Left / Right |
//! | [`Action::Menu`] | Start | Alt + M |
//! | [`Action::View`] | Select (View) | Alt + V |
//! | [`Action::PreviousTab`] / [`Action::NextTab`] | LT / RT | Alt + Left / Right |
//!
//! Back, Menu, View and the tab actions are left to the application, which
//! handles them with [`EguiPad::handle`]; handling one gives its feedback,
//! as egui-pad does for its own actions when they have an effect.
//! Keyboard shortcuts can be changed or added in [`KeyMap`].
//!
//! Gamepad buttons can be remapped at runtime: see [`ButtonMap`],
//! [`EguiPad::start_button_capture`] and [`EguiPad::set_config`].
//!
//! ## Text fields
//!
//! With keyboard or gamepad, a [`egui::TextEdit`] (or the number of an
//! [`egui::DragValue`] / [`egui::Slider`]) is first only *focused*: it is
//! highlighted, but shows no cursor or selection, does not ask the platform
//! for text input (so no on-screen keyboard appears), and the arrows move the
//! focus on. Activate, Enter or typing a character starts *editing*; Back,
//! Escape or Activate again stops it and keeps the focus on the field. A
//! click or tap edits at once, as in plain egui. Use
//! [`EguiPad::is_editing_text`] to show an on-screen keyboard of your own.
//!
//! ## Custom integrations
//!
//! [`EguiPad`] is a thin plugin over two independent parts, usable on their
//! own: [`GamepadInput`] turns gamepads into [`Action`]s, and
//! [`ActionInjector`] applies [`Action`]s to egui. The core types
//! ([`Action`], [`DirectionalRepeat`], [`stick_direction`]) depend on
//! neither egui nor gilrs.
//!
//! ## Cargo features
//!
//! - `egui` (default): the [`EguiPad`] plugin and [`ActionInjector`].
//! - `gilrs` (default): [`GamepadInput`]. Without it, [`EguiPad`] still
//!   improves keyboard navigation.
//! - `serde`: serialisation of every configuration type, e.g. to save
//!   remapped buttons. Missing fields take their default value.
//!
//! With no features, only the device-independent core is built.
//!
//! ## Limitations
//!
//! - Focus restoration recognises widgets by their [`egui::Id`]. Automatic
//!   ids depend on a widget's position in the UI, so two different screens
//!   can reuse them: show each screen with [`EguiPad::screen`], which gives
//!   it ids of its own.
//! - Whether the operating system shows its on-screen keyboard is up to the
//!   operating system; on desktop it usually does not.
//! - Android and iOS are out of scope. On the web, gamepads work (through
//!   the browser's Gamepad API) but vibration does not.

#![warn(missing_docs)]

mod action;
mod repeat;
mod stick;

pub use action::{Action, Direction};
pub use repeat::{DirectionalRepeat, RepeatConfig};
pub use stick::{StickConfig, stick_direction};

mod feedback;
#[cfg(feature = "gilrs")]
pub use feedback::Haptics;
pub use feedback::{Feedback, FeedbackConfig, FeedbackEvent, FeedbackSource};

#[cfg(feature = "gilrs")]
mod gamepad;
#[cfg(feature = "gilrs")]
pub use gamepad::{ButtonMap, GamepadConfig, GamepadInput, Rumble};
#[cfg(feature = "gilrs")]
pub use gilrs;

#[cfg(feature = "egui")]
mod egui_adapter;
#[cfg(feature = "egui")]
mod navigator;
#[cfg(feature = "egui")]
mod spatial;
#[cfg(feature = "egui")]
pub use egui_adapter::{
    ActionInjector, FocusPolicy, InjectorConfig, InputModality, KeyBinding, KeyMap, SliderMode,
};

#[cfg(feature = "egui")]
mod pad;
#[cfg(feature = "egui")]
pub use pad::{EguiPad, PadConfig};
