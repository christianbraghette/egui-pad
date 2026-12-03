//! # egui-pad
//!
//! Makes any [egui](https://docs.rs/egui) UI usable with mouse, touch,
//! keyboard **and gamepad**, without device-specific code in the UI.
//!
//! Write the UI once, as usual. egui-pad turns keyboard and gamepad input
//! into device-independent [`Action`]s (navigate, activate, back…) and hands
//! them to egui, which already knows how to move the focus spatially and
//! click the focused widget. egui-pad fills in what egui lacks for a
//! couch-friendly UI:
//!
//! - **Gamepad input** through [gilrs](https://docs.rs/gilrs): D-pad and left
//!   stick to move (with auto-repeat), A to activate, B to go back, LB / RB
//!   for previous / next, right stick to scroll.
//! - **Focus that is never lost**: it can be there from the first frame
//!   ([`FocusPolicy::Always`]); it comes back to where it was after a dialog
//!   closes or a screen changes; it moves into modal dialogs and stays there.
//! - **Text fields that work like on a TV**: focusing a field does not edit
//!   it, so the arrows keep moving the focus. Activate (or typing) starts
//!   editing; Back stops it. While not edited, a field looks like a button;
//!   only while edited does it get the text-field background.
//! - **Scrolling that follows the focus** inside [`egui::ScrollArea`]s.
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
//! if EguiPad::back_pressed(&ctx) {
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
//! | [`Action::Back`] | B (East) | Escape (only to stop editing a field) |
//! | [`Action::Scroll`] | right stick | — |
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
//! - `egui` (default): the [`EguiPad`] plugin and [`ActionInjector`]. It
//!   enables egui's own `experimental` feature, see below.
//! - `gilrs` (default): [`GamepadInput`]. Without it, [`EguiPad`] still
//!   improves keyboard navigation.
//! - `serde`: serialisation of every configuration type, e.g. to save
//!   remapped buttons. Missing fields take their default value.
//!
//! With no features, only the device-independent core is built.
//!
//! ### Why egui's `experimental` feature
//!
//! The text-field look (button background until edited) is applied to every
//! `TextEdit` through egui's per-widget theme API (`Context::add_widget_theme`),
//! the only way to restyle all fields without changing app code. egui only
//! makes that API public with its `experimental` feature, which means it may
//! change in a future egui release; egui-pad targets one egui version (0.38)
//! and follows such changes. Enabling the feature only makes more of egui's
//! API public: it changes nothing in how egui behaves. If your app registers
//! its own `TextEdit` theme, set [`PadConfig::style_text_fields`] to `false`.
//!
//! ## Limitations
//!
//! - Focus restoration recognises widgets by their [`egui::Id`]. Automatic
//!   ids depend on a widget's position in the UI, so two different screens
//!   can reuse them: give each screen its own scope with
//!   [`egui::Ui::push_id`] for exact restoration.
//! - Whether the operating system shows its on-screen keyboard is up to the
//!   operating system; on desktop it usually does not.
//! - Android and iOS are out of scope.

mod action;
mod repeat;
mod stick;

pub use action::{Action, Direction};
pub use repeat::{DirectionalRepeat, RepeatConfig};
pub use stick::{StickConfig, stick_direction};

#[cfg(feature = "gilrs")]
mod gamepad;
#[cfg(feature = "gilrs")]
pub use gamepad::{ButtonMap, GamepadConfig, GamepadInput};
#[cfg(feature = "gilrs")]
pub use gilrs;

#[cfg(feature = "egui")]
mod egui_adapter;
#[cfg(feature = "egui")]
pub use egui_adapter::{ActionInjector, FocusPolicy, InjectorConfig, InputModality};

#[cfg(feature = "egui")]
mod text_field_style;

#[cfg(feature = "egui")]
mod pad;
#[cfg(feature = "egui")]
pub use pad::{EguiPad, PadConfig};
