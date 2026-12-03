#[cfg(feature = "gilrs")]
use std::{sync::Mutex, time::Duration};

use egui::{Context, FullOutput, RawInput, Ui, plugin::Plugin};

use crate::{
    Action, ActionInjector, FocusPolicy, InjectorConfig, InputModality,
    feedback::{Feedback, FeedbackConfig, FeedbackEvent, FeedbackSource, FeedbackTracker, Intent},
};
#[cfg(feature = "gilrs")]
use crate::{GamepadConfig, GamepadInput, Rumble, gilrs::Button};

/// Configuration for [`EguiPad`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct PadConfig {
    /// How actions are applied to egui: focus, keys, sliders, tooltips.
    pub injector: InjectorConfig,
    /// Which events [`EguiPad::feedback`] reports.
    pub feedback: FeedbackConfig,
    /// Gamepad buttons, sticks and auto-repeat.
    #[cfg(feature = "gilrs")]
    pub gamepad: GamepadConfig,
    /// How often to poll while a gamepad is connected. Gamepad input does not
    /// wake the egui event loop by itself, so egui-pad requests repaints.
    #[cfg(feature = "gilrs")]
    pub active_poll_interval: Duration,
    /// How often to check for a newly connected gamepad while none is.
    /// `None` disables the check: a gamepad is then noticed at the next repaint.
    #[cfg(feature = "gilrs")]
    pub idle_poll_interval: Option<Duration>,
}

// Not derivable when the gilrs fields (with non-default values) are compiled in.
#[cfg_attr(not(feature = "gilrs"), allow(clippy::derivable_impls))]
impl Default for PadConfig {
    fn default() -> Self {
        Self {
            injector: InjectorConfig::default(),
            feedback: FeedbackConfig::default(),
            #[cfg(feature = "gilrs")]
            gamepad: GamepadConfig::default(),
            #[cfg(feature = "gilrs")]
            active_poll_interval: Duration::from_millis(16),
            #[cfg(feature = "gilrs")]
            idle_poll_interval: Some(Duration::from_secs(1)),
        }
    }
}

impl PadConfig {
    /// For keyboard- and gamepad-first UIs: a widget is focused from the
    /// first frame, and the focus comes back whenever it is lost.
    /// See [`FocusPolicy::Always`].
    pub fn directional_first() -> Self {
        let mut config = Self::default();
        config.injector.focus_policy = FocusPolicy::Always;
        config
    }
}

/// An egui [`Plugin`] that makes any egui UI usable with keyboard and
/// gamepad as well as mouse and touch. Works with every egui integration.
///
/// ```no_run
/// # let ctx = egui::Context::default();
/// egui_pad::EguiPad::install(&ctx, egui_pad::PadConfig::default());
///
/// // Later, inside the UI code:
/// if egui_pad::EguiPad::handle(&ctx, egui_pad::Action::Back) {
///     // close the current screen
/// }
/// ```
///
/// Without the `gilrs` feature it works with the keyboard only.
pub struct EguiPad {
    config: PadConfig,
    injector: ActionInjector,
    /// gilrs is `Send` but not `Sync`, while egui plugins must be both.
    /// Every access goes through `&mut self`, so `get_mut` never locks.
    #[cfg(feature = "gilrs")]
    gamepad: Mutex<GamepadInput>,
    /// Actions pushed by the application, applied at the next pass.
    pending: Vec<Action>,
    actions: Vec<Action>,
    needs_followup_pass: bool,
    tracker: FeedbackTracker,
    /// The feedback events of the current pass, as reported to the app.
    feedback: Vec<FeedbackEvent>,
    /// The feedback of the app actions of the current pass, waiting for the
    /// app to handle them.
    unclaimed: Vec<FeedbackEvent>,
    /// The app actions of the current pass the app has handled.
    handled: Vec<Action>,
    /// The feedback of the handled actions, reported at the next pass.
    claimed: Vec<FeedbackEvent>,
}

impl EguiPad {
    /// The plugin, to add with `ctx.add_plugin`. [`EguiPad::install`] does
    /// both.
    pub fn new(config: PadConfig) -> Self {
        Self {
            injector: ActionInjector::new(config.injector.clone()),
            #[cfg(feature = "gilrs")]
            gamepad: Mutex::new(GamepadInput::new(config.gamepad.clone())),
            config,
            pending: Vec::new(),
            actions: Vec::new(),
            needs_followup_pass: false,
            tracker: FeedbackTracker::default(),
            feedback: Vec::new(),
            unclaimed: Vec::new(),
            handled: Vec::new(),
            claimed: Vec::new(),
        }
    }

    /// Registers egui-pad on `ctx`. Call once, e.g. in the eframe app creator.
    pub fn install(ctx: &Context, config: PadConfig) {
        ctx.add_plugin(Self::new(config));
    }

    fn with<R: Default>(ctx: &Context, f: impl FnOnce(&mut Self) -> R) -> R {
        ctx.with_plugin(f).unwrap_or_default()
    }

    /// Handles `action`, one of those egui-pad leaves to the application:
    /// [`Action::Back`] (when it does not stop editing a text field or close
    /// a popup), [`Action::Menu`] (Start), [`Action::View`] (Select),
    /// [`Action::PreviousTab`] and [`Action::NextTab`] (LT / RT).
    ///
    /// Returns `true` if it was triggered in the current pass and nothing
    /// handled it yet, and then gives its feedback (event and vibration),
    /// like egui-pad does for its own actions when they have an effect. Call
    /// it only where the action does something: an action nobody handles
    /// (LT on a screen without tabs) gives no feedback. The feedback is
    /// reported at the next pass. `false` for other actions, and if
    /// egui-pad is not installed.
    ///
    /// ```no_run
    /// # let ctx = egui::Context::default();
    /// # let mut tab = 0_usize;
    /// use egui_pad::{Action, EguiPad};
    /// if EguiPad::handle(&ctx, Action::NextTab) {
    ///     tab = (tab + 1) % 3;
    /// }
    /// ```
    pub fn handle(ctx: &Context, action: Action) -> bool {
        let handled = Self::with(ctx, |pad| pad.claim(action));
        if handled {
            // The feedback goes out at the next pass.
            ctx.request_repaint();
        }
        handled
    }

    /// The kind of device used most recently. Useful to show button hints
    /// only to keyboard and gamepad users.
    pub fn modality(ctx: &Context) -> InputModality {
        Self::with(ctx, |pad| pad.injector.modality())
    }

    /// Makes the widgets added by `add_contents` a focus group: an area of
    /// the screen, such as a sidebar or a toolbar, that the arrows move
    /// through as a unit.
    ///
    /// - The arrows move inside the group first.
    /// - With nothing further inside, they leave it as one block: from the
    ///   bottom of a sidebar, Down goes below the sidebar, not to the
    ///   content beside it; from content lower than every sidebar item,
    ///   Left still reaches the sidebar.
    /// - Entering a group gives the focus back to the widget in it that had
    ///   it last (e.g. the selected folder), else to the closest.
    ///
    /// The layout does not change: `add_contents` runs in `ui` itself.
    /// Groups can be nested. A group holds the widgets of `ui`'s layer: a
    /// window or popup shown inside `add_contents` is not part of it. `id_salt` must be unique among the groups of
    /// `ui`.
    ///
    /// ```no_run
    /// # let ui: &mut egui::Ui = todo!();
    /// ui.horizontal_top(|ui| {
    ///     egui_pad::EguiPad::group(ui, "folders", |ui| {
    ///         ui.vertical(|ui| {
    ///             let _ = ui.button("Inbox");
    ///             let _ = ui.button("Sent");
    ///         });
    ///     });
    ///     egui_pad::EguiPad::group(ui, "messages", |ui| {
    ///         ui.vertical(|ui| {
    ///             let _ = ui.button("Hello");
    ///         });
    ///     });
    /// });
    /// ```
    pub fn group<R>(
        ui: &mut Ui,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let id = ui.scope_id().with(id_salt);
        let (inner, members) = added_widgets(ui, add_contents);
        Self::with(ui.ctx(), |pad| pad.injector.add_group(id, members));
        inner
    }

    /// Like [`EguiPad::group`], for a content area that answers to another
    /// group, such as the messages beside a sidebar of folders: Back from
    /// inside it, once there is nothing to close (editing, popups), moves
    /// the focus to group `back_to`, on its widget that had the focus last
    /// (the selected folder), instead of reaching the app. Back from there
    /// reaches the app as usual. [`Action::CloseAll`] still goes straight
    /// to the app.
    ///
    /// `back_to` is the `id_salt` of a group added in the same `ui`.
    ///
    /// ```no_run
    /// # let ui: &mut egui::Ui = todo!();
    /// ui.horizontal_top(|ui| {
    ///     egui_pad::EguiPad::group(ui, "folders", |ui| {
    ///         let _ = ui.button("Inbox");
    ///     });
    ///     egui_pad::EguiPad::group_with_back(ui, "messages", "folders", |ui| {
    ///         let _ = ui.button("Hello");
    ///     });
    /// });
    /// ```
    pub fn group_with_back<R>(
        ui: &mut Ui,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        back_to: impl std::hash::Hash + std::fmt::Debug,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let id = ui.scope_id().with(id_salt);
        let back_to = ui.scope_id().with(back_to);
        let (inner, members) = added_widgets(ui, add_contents);
        Self::with(ui.ctx(), |pad| {
            pad.injector.add_group_with_back(id, back_to, members);
        });
        inner
    }

    /// Shows one screen of the app (a page, a tab) in `ui`, for the focus
    /// to find its way when the screen changes:
    ///
    /// - Its widgets get ids of their own, as with `ui.push_id(id_salt, …)`,
    ///   so that no widget is taken for one of another screen.
    /// - When the app switches to another screen, the focus goes to the
    ///   widget that had it there last (back on a screen seen before), else
    ///   to its first widget, instead of staying behind or landing outside
    ///   the screen.
    ///
    /// Show one screen at a time in the same place, each with its own
    /// `id_salt`:
    ///
    /// ```no_run
    /// # let ui: &mut egui::Ui = todo!();
    /// # #[derive(Debug, Hash, PartialEq)] enum Page { Settings, Library }
    /// # let page = Page::Settings;
    /// egui_pad::EguiPad::screen(ui, &page, |ui| match page {
    ///     Page::Settings => { ui.button("Volume"); }
    ///     Page::Library => { ui.button("Play"); }
    /// });
    /// ```
    pub fn screen<R>(
        ui: &mut Ui,
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let id = ui.scope_id().with(&id_salt);
        ui.push_id(id_salt, |ui| {
            let (inner, members) = added_widgets(ui, add_contents);
            Self::with(ui.ctx(), |pad| pad.injector.add_screen(id, members));
            inner
        })
        .inner
    }

    /// For custom widgets that use arrow keys (a knob turned with Left /
    /// Right, a list moved with Up / Down): call it every pass while the
    /// widget `id` has the focus, in place of egui's
    /// `Memory::set_focus_lock_filter`. It sets egui's filter and tells
    /// egui-pad, which then leaves the focus on the widget for those arrows.
    /// egui's own sliders and text fields need nothing.
    ///
    /// ```no_run
    /// # let ctx = egui::Context::default();
    /// # let response: egui::Response = todo!();
    /// # let mut value = 0;
    /// if response.has_focus() {
    ///     let horizontal = egui::EventFilter {
    ///         horizontal_arrows: true,
    ///         ..Default::default()
    ///     };
    ///     egui_pad::EguiPad::set_focus_lock_filter(&ctx, response.id, horizontal);
    ///     if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
    ///         value += 1;
    ///     }
    /// }
    /// ```
    pub fn set_focus_lock_filter(ctx: &Context, id: egui::Id, filter: egui::EventFilter) {
        ctx.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        Self::with(ctx, |pad| pad.injector.set_focus_lock_filter(id, filter));
    }

    /// Whether a text field is being edited (after A, Enter, a click or
    /// typing): the moment to show the application's own on-screen keyboard,
    /// if it has one. A focused field that is not being edited only holds the
    /// focus.
    pub fn is_editing_text(ctx: &Context) -> bool {
        Self::with(ctx, |pad| pad.injector.is_editing_text())
    }

    /// What keyboard and gamepad input did in the current pass (the focus
    /// moved, a widget was activated, Back…), for the application to play
    /// sounds or give other feedback. Filtered by [`PadConfig::feedback`].
    /// Empty if egui-pad is not installed.
    ///
    /// A move is reported one pass after the input, once applied, and only
    /// if the focus actually moved. The actions the app handles are reported
    /// one pass after [`EguiPad::handle`], and only if it was called.
    pub fn feedback(ctx: &Context) -> Vec<FeedbackEvent> {
        Self::with(ctx, |pad| pad.feedback.clone())
    }

    /// Queues an action for the next pass, e.g. from a custom key binding.
    pub fn push_action(ctx: &Context, action: Action) {
        Self::with(ctx, |pad| pad.pending.push(action));
        ctx.request_repaint();
    }

    /// The current configuration. `None` if egui-pad is not installed.
    pub fn config(ctx: &Context) -> Option<PadConfig> {
        ctx.with_plugin(|pad: &mut Self| pad.config.clone())
    }

    /// Replaces the configuration at runtime, e.g. after the user remapped a
    /// button. The gamepad connection and focus history are kept.
    pub fn set_config(ctx: &Context, config: PadConfig) {
        Self::with(ctx, |pad| {
            pad.injector.set_config(config.injector.clone());
            #[cfg(feature = "gilrs")]
            pad.gamepad().set_config(config.gamepad.clone());
            pad.config = config;
        });
    }

    #[cfg(feature = "gilrs")]
    fn gamepad(&mut self) -> &mut GamepadInput {
        self.gamepad.get_mut().unwrap_or_else(|e| e.into_inner())
    }

    /// Reports `events` to the app as configured, and vibrates for those
    /// from the gamepad.
    fn claim(&mut self, action: Action) -> bool {
        if !self.injector.pressed(action) || self.handled.contains(&action) {
            return false;
        }
        self.handled.push(action);
        if let Some(feedback) = Feedback::of_app_action(action)
            && let Some(i) = self.unclaimed.iter().position(|e| e.feedback == feedback)
        {
            let event = self.unclaimed.remove(i);
            self.claimed.push(event);
        }
        true
    }

    fn deliver(&mut self, events: &[FeedbackEvent]) {
        let config = &self.config.feedback;
        self.feedback
            .extend(events.iter().filter(|e| config.allows(e)));
        #[cfg(feature = "gilrs")]
        if let Some(rumble) = self.config.feedback.haptics.rumble_for(events) {
            self.gamepad().rumble(rumble);
        }
    }
}

#[cfg(feature = "gilrs")]
impl EguiPad {
    /// Whether at least one gamepad is connected.
    pub fn gamepad_connected(ctx: &Context) -> bool {
        Self::with(ctx, |pad| pad.gamepad().any_connected())
    }

    /// Vibrates the gamepad used most recently, e.g. to confirm an action
    /// or signal an error. Returns `false` if no connected gamepad can
    /// vibrate (or egui-pad is not installed). For feedback on every move
    /// and action, turn on [`crate::FeedbackConfig::haptics`] instead.
    pub fn rumble(ctx: &Context, rumble: Rumble) -> bool {
        Self::with(ctx, |pad| pad.gamepad().rumble(rumble))
    }

    /// Starts waiting for a gamepad button, for a "press a button to bind"
    /// screen. Gamepad input does nothing else until one is pressed; read it
    /// with [`EguiPad::take_captured_button`].
    pub fn start_button_capture(ctx: &Context) {
        Self::with(ctx, |pad| pad.gamepad().start_capture());
    }

    /// Stops waiting for a button without capturing one.
    pub fn cancel_button_capture(ctx: &Context) {
        Self::with(ctx, |pad| pad.gamepad().cancel_capture());
    }

    /// Whether a button capture is still waiting for a press.
    pub fn is_capturing_button(ctx: &Context) -> bool {
        Self::with(ctx, |pad| pad.gamepad().is_capturing())
    }

    /// The captured button, once. Ends the capture.
    pub fn take_captured_button(ctx: &Context) -> Option<Button> {
        Self::with(ctx, |pad| pad.gamepad().take_captured())
    }
}

impl Plugin for EguiPad {
    fn debug_name(&self) -> &'static str {
        "egui-pad"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        self.actions.clear();
        self.actions.append(&mut self.pending);
        self.feedback.clear();
        let claimed = std::mem::take(&mut self.claimed);
        self.deliver(&claimed);
        self.unclaimed.clear();
        self.handled.clear();

        // Feedback is read from the input as it arrives, before `inject`
        // changes it.
        let focused = ctx.memory(|m| m.focused());
        let keyboard = FeedbackSource::Keyboard;
        let mut events = Vec::new();
        let keys = Intent::of_keys(
            &input.events,
            self.injector.is_editing_text(),
            &self.config.injector.keys,
            self.config.injector.escape_hold.is_some(),
        );
        self.tracker.on_input(keys, keyboard, focused, &mut events);
        let intent_of = Intent::of_actions;
        let pushed = intent_of(&self.actions, false);
        self.tracker
            .on_input(pushed, keyboard, focused, &mut events);
        #[cfg(feature = "gilrs")]
        {
            let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
            let from_gamepad = self.actions.len();
            // Not `self.gamepad()`: `self.actions` is borrowed alongside.
            let gamepad = self.gamepad.get_mut().unwrap_or_else(|e| e.into_inner());
            gamepad.poll(now, &mut self.actions);
            let intent = intent_of(&self.actions[from_gamepad..], gamepad.navigation_repeated());
            let source = FeedbackSource::Gamepad;
            self.tracker.on_input(intent, source, focused, &mut events);
        }
        self.needs_followup_pass = self.injector.inject(ctx, input, &self.actions);
        let escape = Intent::of_actions(self.injector.escape_actions(), false);
        self.tracker
            .on_input(escape, keyboard, focused, &mut events);

        // The app's actions give feedback once it handles them. A Back that
        // already did something here (stopped editing, closed popups) gives
        // it now, even when close-all also takes it on to the app.
        let back_to_app = self.injector.back_pressed() && !self.injector.back_had_effect();
        let (unclaimed, now): (Vec<_>, Vec<_>) = events.into_iter().partition(|e| {
            e.feedback.is_for_app() && (e.feedback != Feedback::Back || back_to_app)
        });
        self.unclaimed = unclaimed;
        self.deliver(&now);
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // After egui-pad applies the move found at the end of the last
        // pass. Focus given without input is not a move: the tracker only
        // checks moves that input asked for.
        let focus_given = self.injector.begin_pass(&ctx);
        let mut events = Vec::new();
        self.tracker
            .on_begin_pass(ctx.memory(|m| m.focused()), &mut events);
        self.deliver(&events);

        // Repaint requests must be made inside a pass: egui resets them when
        // a pass begins. A move waiting to be checked needs the next pass.
        if self.needs_followup_pass || focus_given || self.tracker.is_waiting() {
            ctx.request_repaint();
        }
        #[cfg(feature = "gilrs")]
        {
            let (active, idle) = (
                self.config.active_poll_interval,
                self.config.idle_poll_interval,
            );
            let gamepad = self.gamepad();
            if gamepad.any_connected() {
                ctx.request_repaint_after(active);
            } else if let Some(interval) = idle
                && gamepad.is_available()
            {
                ctx.request_repaint_after(interval);
            }
        }
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.injector.end_pass(ctx, &mut output.platform_output);
    }
}

/// Runs `add_contents` in `ui`, with the ids of the widgets it added to
/// `ui`'s layer.
fn added_widgets<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> (R, Vec<egui::Id>) {
    let layer = ui.layer_id();
    let ctx = ui.ctx().clone();
    let start = ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).count());
    let inner = add_contents(ui);
    let members = ctx.viewport(|v| {
        v.this_pass
            .widgets
            .get_layer(layer)
            .skip(start)
            .map(|w| w.id)
            .collect()
    });
    (inner, members)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Id, Pos2, Rect, vec2};

    fn run(ctx: &Context, ui_fn: impl FnMut(&mut Ui)) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            focused: true,
            ..Default::default()
        };
        ctx.run_ui(raw, ui_fn).drop_without_applying_deltas();
    }

    #[test]
    fn directional_first_plugin_focuses_from_the_first_frame() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut first = Id::NULL;
        run(&ctx, |ui| {
            first = ui.button("First").id;
            let _ = ui.button("Second");
        });
        assert_eq!(ctx.memory(|m| m.focused()), Some(first));
        assert_eq!(EguiPad::modality(&ctx), InputModality::Directional);
    }

    #[test]
    fn pushed_back_action_is_seen_by_the_ui() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::default());
        EguiPad::push_action(&ctx, Action::Back);
        let mut seen = false;
        run(&ctx, |ui| seen = EguiPad::handle(ui.ctx(), Action::Back));
        assert!(seen);
        run(&ctx, |ui| seen = EguiPad::handle(ui.ctx(), Action::Back));
        assert!(!seen, "back lasts one pass");
    }

    #[test]
    fn set_config_applies_at_runtime() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::default());
        let mut config = EguiPad::config(&ctx).unwrap();
        config.injector.scroll_to_focus = false;
        EguiPad::set_config(&ctx, config.clone());
        assert_eq!(EguiPad::config(&ctx), Some(config));
    }

    #[test]
    fn helpers_are_harmless_without_the_plugin() {
        let ctx = Context::default();
        assert!(!EguiPad::handle(&ctx, Action::Back));
        assert_eq!(EguiPad::config(&ctx), None);
    }

    /// A screen with two buttons; returns their ids.
    fn two_buttons(ctx: &Context, events: Vec<egui::Event>) -> [Id; 2] {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            focused: true,
            events,
            ..Default::default()
        };
        let mut ids = [Id::NULL; 2];
        ctx.run_ui(raw, |ui| ids = [ui.button("A").id, ui.button("B").id])
            .drop_without_applying_deltas();
        ids
    }

    fn down() -> egui::Event {
        egui::Event::Key {
            key: egui::Key::ArrowDown,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn keyboard_moves_are_reported_once_applied() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let ids = two_buttons(&ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(ids[0]));
        assert!(
            EguiPad::feedback(&ctx).is_empty(),
            "automatic focus is not a move"
        );

        two_buttons(&ctx, vec![down()]);
        assert!(
            EguiPad::feedback(&ctx).is_empty(),
            "applied at the end of the pass"
        );
        assert!(
            ctx.has_requested_repaint(),
            "a pass to check the move follows"
        );
        two_buttons(&ctx, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(ids[1]));
        let moved = FeedbackEvent {
            feedback: Feedback::Moved,
            source: FeedbackSource::Keyboard,
        };
        assert_eq!(EguiPad::feedback(&ctx), [moved]);

        // At the bottom edge the focus cannot move: nothing to report.
        two_buttons(&ctx, vec![down()]);
        two_buttons(&ctx, vec![]);
        assert!(EguiPad::feedback(&ctx).is_empty());
    }

    #[test]
    fn feedback_follows_the_config() {
        let ctx = Context::default();
        let mut config = PadConfig::directional_first();
        config.feedback.keyboard = false;
        EguiPad::install(&ctx, config);
        two_buttons(&ctx, vec![]);
        two_buttons(&ctx, vec![down()]);
        two_buttons(&ctx, vec![]);
        assert!(EguiPad::feedback(&ctx).is_empty());

        EguiPad::push_action(&ctx, Action::Back);
        run(&ctx, |ui| assert!(EguiPad::handle(ui.ctx(), Action::Back)));
        run(&ctx, |_| {});
        assert!(
            EguiPad::feedback(&ctx).is_empty(),
            "pushed actions count as keyboard"
        );
    }

    fn feedback_of(feedback: Feedback) -> [FeedbackEvent; 1] {
        [FeedbackEvent {
            feedback,
            source: FeedbackSource::Keyboard,
        }]
    }

    #[test]
    fn app_actions_give_feedback_once_handled() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::default());

        // Handled: reported at the next pass, like a move.
        EguiPad::push_action(&ctx, Action::NextTab);
        let mut handled = (false, false);
        run(&ctx, |ui| {
            handled = (
                EguiPad::handle(ui.ctx(), Action::NextTab),
                EguiPad::handle(ui.ctx(), Action::NextTab),
            );
        });
        assert_eq!(handled, (true, false), "handled once");
        assert!(EguiPad::feedback(&ctx).is_empty());
        assert!(ctx.has_requested_repaint());
        run(&ctx, |_| {});
        assert_eq!(EguiPad::feedback(&ctx), feedback_of(Feedback::NextTab));

        // Not handled: no feedback.
        EguiPad::push_action(&ctx, Action::Menu);
        run(&ctx, |_| {});
        run(&ctx, |_| {});
        assert!(EguiPad::feedback(&ctx).is_empty());
        assert!(
            !EguiPad::handle(&ctx, Action::Activate),
            "not an app action"
        );
    }

    #[test]
    fn back_that_stops_editing_gives_feedback_at_once() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut text = String::new();
        let mut field = |ctx: &Context| {
            run(ctx, |ui| {
                ui.text_edit_singleline(&mut text);
            });
        };
        field(&ctx);
        EguiPad::push_action(&ctx, Action::Activate);
        field(&ctx);
        assert!(EguiPad::is_editing_text(&ctx));
        EguiPad::push_action(&ctx, Action::Back);
        field(&ctx);
        assert!(!EguiPad::is_editing_text(&ctx));
        assert_eq!(EguiPad::feedback(&ctx), feedback_of(Feedback::Back));
    }

    #[test]
    fn close_all_goes_straight_back_with_one_feedback() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut text = String::new();
        let mut field = |ctx: &Context, handle: bool| {
            let mut handled = false;
            run(ctx, |ui| {
                ui.text_edit_singleline(&mut text);
                handled = handle && EguiPad::handle(ui.ctx(), Action::Back);
            });
            handled
        };
        field(&ctx, false);
        EguiPad::push_action(&ctx, Action::Activate);
        field(&ctx, false);
        assert!(EguiPad::is_editing_text(&ctx));
        EguiPad::feedback(&ctx);

        // Editing: stops it, and the app goes back too, in one press.
        EguiPad::push_action(&ctx, Action::CloseAll);
        assert!(field(&ctx, true), "the app sees Back");
        assert!(!EguiPad::is_editing_text(&ctx));
        assert_eq!(EguiPad::feedback(&ctx), feedback_of(Feedback::Back));
        field(&ctx, false);
        assert!(EguiPad::feedback(&ctx).is_empty(), "once");

        // Nothing open: Back for the app, with feedback once it handles it.
        EguiPad::push_action(&ctx, Action::CloseAll);
        assert!(field(&ctx, true));
        assert!(EguiPad::feedback(&ctx).is_empty());
        field(&ctx, false);
        assert_eq!(EguiPad::feedback(&ctx), feedback_of(Feedback::Back));
    }

    /// A tab button above screen `page`, 0 or 1, with two buttons each.
    /// Returns the ids: tab, then the screen's buttons.
    fn two_screens(ui: &mut Ui, page: usize) -> [Id; 3] {
        let tab = ui.button("Next tab").id;
        let [first, second] = EguiPad::screen(ui, page, |ui| {
            [
                ui.button(format!("{page} first")).id,
                ui.button(format!("{page} second")).id,
            ]
        });
        [tab, first, second]
    }

    #[test]
    fn screens_remember_their_focus() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut page = 0;
        let pass = |action: Option<Action>, page: usize| {
            if let Some(action) = action {
                EguiPad::push_action(&ctx, action);
            }
            let mut ids = [Id::NULL; 3];
            for _ in 0..3 {
                run(&ctx, |ui| ids = two_screens(ui, page));
            }
            (ids, ctx.memory(|m| m.focused()))
        };
        use crate::Direction::Down;
        let ([tab, ..], focused) = pass(None, page);
        assert_eq!(focused, Some(tab));
        pass(Some(Action::Navigate(Down)), page);
        let ([_, _, zero_second], focused) = pass(Some(Action::Navigate(Down)), page);
        assert_eq!(focused, Some(zero_second));

        // A new screen: its first widget, not the tab above it.
        page = 1;
        let ([_, one_first, one_second], focused) = pass(None, page);
        assert_eq!(focused, Some(one_first));
        let (_, focused) = pass(Some(Action::Navigate(Down)), page);
        assert_eq!(focused, Some(one_second));

        // Back to a screen seen before: where the focus was.
        page = 0;
        let (_, focused) = pass(None, page);
        assert_eq!(focused, Some(zero_second));
        page = 1;
        let (_, focused) = pass(None, page);
        assert_eq!(focused, Some(one_second));
    }

    /// A panel group holding two row groups, and a button below the panel.
    fn nested_groups(ui: &mut Ui) -> [Id; 5] {
        let mut ids = [Id::NULL; 5];
        EguiPad::group(ui, "panel", |ui| {
            EguiPad::group(ui, "top", |ui| {
                ui.horizontal(|ui| {
                    ids[0] = ui.button("Top left").id;
                    ids[1] = ui.button("Top right").id;
                });
            });
            EguiPad::group(ui, "bottom", |ui| {
                ui.horizontal(|ui| {
                    ids[2] = ui.button("Bottom left").id;
                    ids[3] = ui.button("Bottom right").id;
                });
            });
        });
        ids[4] = ui.button("Outside").id;
        ids
    }

    #[test]
    fn nested_groups_are_left_level_by_level() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut ids = [Id::NULL; 5];
        run(&ctx, |ui| ids = nested_groups(ui));
        let pass = |action: Option<Action>| {
            if let Some(action) = action {
                EguiPad::push_action(&ctx, action);
            }
            for _ in 0..3 {
                run(&ctx, |ui| {
                    nested_groups(ui);
                });
            }
            ctx.memory(|m| m.focused())
        };
        let press = |d| Some(Action::Navigate(d));
        use crate::Direction::{Down, Left, Right, Up};
        assert_eq!(pass(None), Some(ids[0]));
        assert_eq!(pass(press(Right)), Some(ids[1]));
        // Out of the top row into the bottom one, below.
        assert_eq!(pass(press(Down)), Some(ids[3]));
        assert_eq!(pass(press(Left)), Some(ids[2]));
        // Out of the bottom row and of the panel.
        assert_eq!(pass(press(Down)), Some(ids[4]));
        // Back into the panel: its bottom group, where the focus was.
        assert_eq!(pass(press(Up)), Some(ids[2]));
        assert_eq!(pass(press(Up)), Some(ids[1]), "the top group remembers too");
    }

    /// A resizable side panel, a floating window, and the central area.
    fn panel_and_window(ui: &mut Ui) -> [Id; 3] {
        let mut ids = [Id::NULL; 3];
        egui::Panel::left("side")
            .resizable(true)
            .show(ui, |ui| ids[0] = ui.button("In panel").id);
        egui::Window::new("Window")
            .default_pos([300.0, 20.0])
            .show(ui.ctx(), |ui| ids[1] = ui.button("In window").id);
        egui::CentralPanel::default().show(ui, |ui| ids[2] = ui.button("Central").id);
        ids
    }

    #[test]
    fn title_bars_and_panel_edges_are_skipped() {
        let ctx = Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut ids = [Id::NULL; 3];
        run(&ctx, |ui| ids = panel_and_window(ui));
        ctx.memory_mut(|m| m.request_focus(ids[0]));
        let pass = |action: Action| {
            EguiPad::push_action(&ctx, action);
            for _ in 0..3 {
                run(&ctx, |ui| {
                    panel_and_window(ui);
                });
            }
            ctx.memory(|m| m.focused())
        };
        use crate::Direction::Right;
        // Not onto the panel's edge.
        assert_eq!(pass(Action::Navigate(Right)), Some(ids[2]));
        // Through the window with Next: never its title bar.
        let mut seen = Vec::new();
        for _ in 0..6 {
            seen.push(pass(Action::Next));
        }
        // Buttons only (the window's collapse button is one too).
        for id in &seen {
            let widget = id.and_then(|id| ctx.viewport(|v| v.prev_pass.widgets.get(id).copied()));
            assert!(
                widget.is_some_and(
                    |w| !crate::navigator::is_chrome(&ctx, &w) && !w.sense.senses_drag()
                ),
                "{seen:?}"
            );
        }
        assert!(seen.contains(&Some(ids[1])), "{seen:?} {ids:?}");
    }

    #[cfg(feature = "serde")]
    #[test]
    fn config_round_trips_and_fills_missing_fields() {
        let config = PadConfig::directional_first();
        let json = serde_json::to_string(&config).unwrap();
        let back: PadConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, config);

        let partial: PadConfig =
            serde_json::from_str(r#"{ "injector": { "focus_policy": "Always" } }"#).unwrap();
        assert_eq!(partial, PadConfig::directional_first());
    }
}
