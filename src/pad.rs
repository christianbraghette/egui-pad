#[cfg(feature = "gilrs")]
use std::{sync::Mutex, time::Duration};

use egui::{Context, FullOutput, RawInput, Ui, plugin::Plugin};

use crate::{Action, ActionInjector, FocusPolicy, InjectorConfig, InputModality};
#[cfg(feature = "gilrs")]
use crate::{GamepadConfig, GamepadInput, Haptics, Rumble, gilrs::Button};
#[cfg(feature = "gilrs")]
use egui::Id;

/// Configuration for [`EguiPad`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct PadConfig {
    pub injector: InjectorConfig,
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
/// if egui_pad::EguiPad::back_pressed(&ctx) {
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
    #[cfg(feature = "gilrs")]
    haptics: HapticTracker,
}

impl EguiPad {
    pub fn new(config: PadConfig) -> Self {
        Self {
            injector: ActionInjector::new(config.injector),
            #[cfg(feature = "gilrs")]
            gamepad: Mutex::new(GamepadInput::new(config.gamepad.clone())),
            config,
            pending: Vec::new(),
            actions: Vec::new(),
            needs_followup_pass: false,
            #[cfg(feature = "gilrs")]
            haptics: HapticTracker::default(),
        }
    }

    /// Registers egui-pad on `ctx`. Call once, e.g. in the eframe app creator.
    pub fn install(ctx: &Context, config: PadConfig) {
        ctx.add_plugin(Self::new(config));
    }

    fn with<R: Default>(ctx: &Context, f: impl FnOnce(&mut Self) -> R) -> R {
        ctx.with_plugin(f).unwrap_or_default()
    }

    /// Whether [`Action::Back`] was triggered in the current pass.
    /// `false` if egui-pad is not installed.
    pub fn back_pressed(ctx: &Context) -> bool {
        Self::with(ctx, |pad| pad.injector.back_pressed())
    }

    /// The kind of device used most recently. Useful to show button hints
    /// only to keyboard and gamepad users.
    pub fn modality(ctx: &Context) -> InputModality {
        Self::with(ctx, |pad| pad.injector.modality())
    }

    /// Whether a text field is being edited (after A, Enter, a click or
    /// typing): the moment to show the application's own on-screen keyboard,
    /// if it has one. A focused field that is not being edited only holds the
    /// focus.
    pub fn is_editing_text(ctx: &Context) -> bool {
        Self::with(ctx, |pad| pad.injector.is_editing_text())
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
            pad.injector.set_config(config.injector);
            #[cfg(feature = "gilrs")]
            pad.gamepad().set_config(config.gamepad.clone());
            pad.config = config;
        });
    }

    #[cfg(feature = "gilrs")]
    fn gamepad(&mut self) -> &mut GamepadInput {
        self.gamepad.get_mut().unwrap_or_else(|e| e.into_inner())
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
    /// and action, turn on [`GamepadConfig::haptics`] instead.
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
        #[cfg(feature = "gilrs")]
        {
            let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
            let from_gamepad = self.actions.len();
            let gamepad = self.gamepad.get_mut().unwrap_or_else(|e| e.into_inner());
            gamepad.poll(now, &mut self.actions);
            let repeated = gamepad.navigation_repeated();
            let feedback = self.haptics.on_gamepad_actions(
                &self.actions[from_gamepad..],
                repeated,
                ctx.memory(|m| m.focused()),
                &self.config.gamepad.haptics,
            );
            if let Some(rumble) = feedback {
                self.gamepad().rumble(rumble);
            }
        }
        self.needs_followup_pass = self.injector.inject(ctx, input, &self.actions);
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "gilrs")]
        {
            let feedback = self
                .haptics
                .on_begin_pass(ctx.memory(|m| m.focused()), &self.config.gamepad.haptics);
            if let Some(rumble) = feedback {
                self.gamepad().rumble(rumble);
            }
        }
        let focus_given = self.injector.begin_pass(&ctx);

        // Repaint requests must be made inside a pass: egui resets them when
        // a pass begins.
        if self.needs_followup_pass || focus_given {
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

/// Decides the haptic feedback for gamepad input from its effect.
///
/// Activate and Back vibrate at once. A move is checked once egui has
/// applied it: egui moves the focus at the end of the pass that received
/// the input, so the result is known at the start of the next one.
#[cfg(feature = "gilrs")]
#[derive(Debug, Default)]
struct HapticTracker {
    pending: Option<PendingMove>,
}

#[cfg(feature = "gilrs")]
#[derive(Debug)]
struct PendingMove {
    /// The focus before the move.
    before: Option<Id>,
    repeated: bool,
    /// Whether the pass that applies the move has begun.
    applying: bool,
}

#[cfg(feature = "gilrs")]
impl HapticTracker {
    /// For the actions the gamepad produced in a pass, before they are
    /// applied, with `focused` the widget that had the focus.
    fn on_gamepad_actions(
        &mut self,
        actions: &[Action],
        repeated: bool,
        focused: Option<Id>,
        haptics: &Haptics,
    ) -> Option<Rumble> {
        if !haptics.enabled {
            self.pending = None;
            return None;
        }
        let moves = actions
            .iter()
            .any(|a| matches!(a, Action::Navigate(_) | Action::Next | Action::Previous));
        if moves {
            self.pending = Some(PendingMove {
                before: focused,
                repeated,
                applying: false,
            });
        }
        if actions.contains(&Action::Activate) && focused.is_some() {
            haptics.activated
        } else if actions.contains(&Action::Back) {
            haptics.back
        } else {
            None
        }
    }

    /// At the start of every pass, with `focused` the widget that has the
    /// focus.
    fn on_begin_pass(&mut self, focused: Option<Id>, haptics: &Haptics) -> Option<Rumble> {
        let pending = self.pending.as_mut()?;
        if !pending.applying {
            pending.applying = true;
            return None;
        }
        let pending = self.pending.take()?;
        if !haptics.enabled || focused.is_none() || focused == pending.before {
            return None;
        }
        if pending.repeated {
            haptics.repeated
        } else {
            haptics.moved
        }
    }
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
        run(&ctx, |ui| seen = EguiPad::back_pressed(ui.ctx()));
        assert!(seen);
        run(&ctx, |ui| seen = EguiPad::back_pressed(ui.ctx()));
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
        assert!(!EguiPad::back_pressed(&ctx));
        assert_eq!(EguiPad::config(&ctx), None);
    }

    #[cfg(feature = "gilrs")]
    mod haptics {
        use super::super::*;
        use crate::Direction;

        const DOWN: Action = Action::Navigate(Direction::Down);

        fn on() -> Haptics {
            Haptics {
                enabled: true,
                ..Default::default()
            }
        }

        fn id(n: u64) -> Option<Id> {
            Some(Id::unique(n))
        }

        /// A gamepad move from focus `before` that egui turns into `after`.
        /// Returns the feedback of each pass: input, applying pass, next.
        fn feedback_of_move(
            repeated: bool,
            before: Option<Id>,
            after: Option<Id>,
        ) -> [Option<Rumble>; 3] {
            let haptics = on();
            let mut tracker = HapticTracker::default();
            let input = tracker.on_gamepad_actions(&[DOWN], repeated, before, &haptics);
            let applying = tracker.on_begin_pass(before, &haptics);
            let next = tracker.on_begin_pass(after, &haptics);
            assert!(input.is_none() && applying.is_none(), "too early");
            [input, applying, next]
        }

        #[test]
        fn a_move_vibrates_once_the_focus_moved() {
            let [.., next] = feedback_of_move(false, id(1), id(2));
            assert_eq!(next, on().moved);
        }

        #[test]
        fn a_held_direction_vibrates_shorter() {
            let [.., next] = feedback_of_move(true, id(1), id(2));
            assert_eq!(next, on().repeated);
        }

        #[test]
        fn a_move_against_the_edge_does_not_vibrate() {
            let [.., next] = feedback_of_move(false, id(1), id(1));
            assert_eq!(next, None);
        }

        #[test]
        fn the_first_focus_counts_as_a_move() {
            let [.., next] = feedback_of_move(false, None, id(1));
            assert_eq!(next, on().moved);
        }

        #[test]
        fn activate_vibrates_only_on_a_focused_widget() {
            let mut tracker = HapticTracker::default();
            let act = [Action::Activate];
            assert_eq!(tracker.on_gamepad_actions(&act, false, None, &on()), None);
            assert_eq!(
                tracker.on_gamepad_actions(&act, false, id(1), &on()),
                on().activated
            );
        }

        #[test]
        fn back_vibrates() {
            let mut tracker = HapticTracker::default();
            let back = [Action::Back];
            assert_eq!(tracker.on_gamepad_actions(&back, false, None, &on()), on().back);
        }

        #[test]
        fn nothing_vibrates_when_disabled() {
            let off = Haptics::default();
            let mut tracker = HapticTracker::default();
            for actions in [[DOWN], [Action::Activate], [Action::Back]] {
                assert_eq!(tracker.on_gamepad_actions(&actions, false, id(1), &off), None);
            }
            assert_eq!(tracker.on_begin_pass(id(2), &off), None);
            assert_eq!(tracker.on_begin_pass(id(3), &off), None);
        }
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
