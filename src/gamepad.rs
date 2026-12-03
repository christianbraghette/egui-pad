use std::time::Duration;

use gilrs::{
    Axis, Button, EventType, GamepadId, Gilrs,
    ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Repeat, Replay, Ticks},
};

use crate::{
    Action, Direction, DirectionalRepeat, RepeatConfig, StickConfig, stick::stick_direction,
};

/// Which gamepad buttons trigger which [`Action`]. The D-pad always navigates.
///
/// Button names follow gilrs' position-based layout: `South` is A on an Xbox
/// pad and Cross on a PlayStation pad. Note gilrs' names for the shoulder
/// buttons: `LeftTrigger` / `RightTrigger` are the bumpers (LB / RB, L1 /
/// R1), while `LeftTrigger2` / `RightTrigger2` are the analog triggers
/// (LT / RT, L2 / R2), pressed once pulled past 75%.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ButtonMap {
    /// [`Action::Activate`]: A (`South`).
    pub activate: Vec<Button>,
    /// [`Action::Back`]: B (`East`).
    pub back: Vec<Button>,
    /// [`Action::Next`]: RB (`RightTrigger`).
    pub next: Vec<Button>,
    /// [`Action::Previous`]: LB (`LeftTrigger`).
    pub previous: Vec<Button>,
    /// [`Action::Menu`]: Start.
    pub menu: Vec<Button>,
    /// [`Action::View`]: Select (View).
    pub view: Vec<Button>,
    /// [`Action::PreviousTab`]: LT (`LeftTrigger2`).
    pub previous_tab: Vec<Button>,
    /// [`Action::NextTab`]: RT (`RightTrigger2`).
    pub next_tab: Vec<Button>,
    /// [`Action::CloseAll`]: X (`West`).
    pub close_all: Vec<Button>,
    /// [`Action::ContextMenu`]: Y (`North`).
    pub context_menu: Vec<Button>,
}

impl Default for ButtonMap {
    fn default() -> Self {
        Self {
            activate: vec![Button::South],
            back: vec![Button::East],
            // gilrs' "triggers" are the bumpers: RB / LB.
            next: vec![Button::RightTrigger],
            previous: vec![Button::LeftTrigger],
            menu: vec![Button::Start],
            view: vec![Button::Select],
            // The analog triggers: LT / RT.
            previous_tab: vec![Button::LeftTrigger2],
            next_tab: vec![Button::RightTrigger2],
            // X and Y.
            close_all: vec![Button::West],
            context_menu: vec![Button::North],
        }
    }
}

impl ButtonMap {
    /// Every action a gamepad button can be bound to.
    pub const BINDABLE: [Action; 10] = [
        Action::Activate,
        Action::Back,
        Action::CloseAll,
        Action::ContextMenu,
        Action::Next,
        Action::Previous,
        Action::Menu,
        Action::View,
        Action::PreviousTab,
        Action::NextTab,
    ];

    /// The buttons bound to `action`; `None` for actions that are not
    /// bindable (directions and scrolling).
    pub fn buttons(&self, action: Action) -> Option<&Vec<Button>> {
        Some(match action {
            Action::Activate => &self.activate,
            Action::Back => &self.back,
            Action::Next => &self.next,
            Action::Previous => &self.previous,
            Action::Menu => &self.menu,
            Action::View => &self.view,
            Action::PreviousTab => &self.previous_tab,
            Action::NextTab => &self.next_tab,
            Action::CloseAll => &self.close_all,
            Action::ContextMenu => &self.context_menu,
            Action::Navigate(_) | Action::Scroll(_) => return None,
        })
    }

    fn buttons_mut(&mut self, action: Action) -> Option<&mut Vec<Button>> {
        Some(match action {
            Action::Activate => &mut self.activate,
            Action::Back => &mut self.back,
            Action::Next => &mut self.next,
            Action::Previous => &mut self.previous,
            Action::Menu => &mut self.menu,
            Action::View => &mut self.view,
            Action::PreviousTab => &mut self.previous_tab,
            Action::NextTab => &mut self.next_tab,
            Action::CloseAll => &mut self.close_all,
            Action::ContextMenu => &mut self.context_menu,
            Action::Navigate(_) | Action::Scroll(_) => return None,
        })
    }

    /// The action bound to `button`, if any.
    pub fn action_for(&self, button: Button) -> Option<Action> {
        Self::BINDABLE
            .into_iter()
            .find(|action| self.buttons(*action).is_some_and(|b| b.contains(&button)))
    }

    /// Binds `button` to `action` only, removing it from any other action.
    /// Directional and scroll actions are not bindable and are ignored.
    pub fn bind(&mut self, action: Action, button: Button) {
        if self.buttons(action).is_none() {
            return;
        }
        for other in Self::BINDABLE {
            if let Some(list) = self.buttons_mut(other) {
                list.retain(|b| *b != button);
            }
        }
        if let Some(list) = self.buttons_mut(action) {
            *list = vec![button];
        }
    }
}

/// A short vibration of the gamepad (force feedback).
///
/// Gamepads have a strong (low frequency) and a weak (high frequency) motor;
/// each strength goes from 0 to 1. Not every gamepad or platform supports
/// vibration: where it does not, nothing happens.
///
/// gilrs drives the motors in steps of [`Rumble::STEP`] (50 ms): the
/// duration is rounded up to a whole number of steps. The weak motor gives
/// the crispest feedback; the strong one and long durations feel like a
/// buzz.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Rumble {
    /// Strength of the strong (low-frequency) motor, 0..=1.
    pub strong: f32,
    /// Strength of the weak (high-frequency) motor, 0..=1.
    pub weak: f32,
    /// How long it lasts, rounded up to whole [`Rumble::STEP`]s.
    pub duration: Duration,
}

impl Default for Rumble {
    /// A confirmation: three steps on the weak motor at 70%.
    fn default() -> Self {
        Self {
            strong: 0.0,
            weak: 0.7,
            duration: Rumble::STEP * 3,
        }
    }
}

impl Rumble {
    /// The time resolution of gilrs' force feedback.
    pub const STEP: Duration = Duration::from_millis(50);

    /// The same vibration, lasting `steps` steps of [`Rumble::STEP`].
    pub fn with_steps(self, steps: u32) -> Self {
        Self {
            duration: Self::STEP * steps,
            ..self
        }
    }

    /// The duration in gilrs steps, at least one.
    fn steps(&self) -> Ticks {
        Ticks::from_ms(self.duration.as_millis().clamp(1, u32::MAX.into()) as u32)
    }

    /// How long gilrs keeps the effect: as many steps as it plays.
    fn repeat(&self) -> Repeat {
        Repeat::For(self.steps())
    }

    fn base_effects(&self) -> impl Iterator<Item = BaseEffect> {
        let play_for = self.steps();
        [
            BaseEffectType::Strong {
                magnitude: magnitude(self.strong),
            },
            BaseEffectType::Weak {
                magnitude: magnitude(self.weak),
            },
        ]
        .into_iter()
        .map(move |kind| BaseEffect {
            kind,
            // gilrs stops an effect one step after its `Repeat::For`, and
            // still plays it in that step. A silent pause of two steps after
            // the vibration covers that step, so the rumble lasts exactly
            // its own steps (one step: 50 ms, not 100).
            scheduling: Replay {
                play_for,
                with_delay: Rumble::STEP.mul_f32(2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        })
    }
}

/// A motor strength from 0 to 1 as a gilrs magnitude.
fn magnitude(strength: f32) -> u16 {
    (strength.clamp(0.0, 1.0) * f32::from(u16::MAX)).round() as u16
}

/// Configuration for [`GamepadInput`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GamepadConfig {
    /// Which buttons give which action.
    pub buttons: ButtonMap,
    /// Auto-repeat while a direction is held (D-pad, left stick).
    pub repeat: RepeatConfig,
    /// Thresholds for both sticks.
    pub stick: StickConfig,
    /// Whether the left stick navigates, in addition to the D-pad.
    pub left_stick_navigates: bool,
    /// Whether the right stick scrolls the area around the focused widget.
    pub right_stick_scrolls: bool,
    /// Pace of scroll steps while the right stick is held.
    pub scroll_repeat: RepeatConfig,
}

impl Default for GamepadConfig {
    fn default() -> Self {
        Self {
            buttons: ButtonMap::default(),
            repeat: RepeatConfig::default(),
            stick: StickConfig::default(),
            left_stick_navigates: true,
            right_stick_scrolls: true,
            scroll_repeat: RepeatConfig {
                initial_delay: 0.15,
                interval: 0.1,
            },
        }
    }
}

const DPAD: [(Button, Direction); 4] = [
    (Button::DPadUp, Direction::Up),
    (Button::DPadDown, Direction::Down),
    (Button::DPadLeft, Direction::Left),
    (Button::DPadRight, Direction::Right),
];

fn dpad_direction(button: Button) -> Option<Direction> {
    DPAD.iter().find(|(b, _)| *b == button).map(|(_, d)| *d)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Capture {
    Off,
    Waiting,
    Captured(Button),
}

/// Reads every connected gamepad through gilrs and turns it into [`Action`]s.
///
/// All connected gamepads drive the same UI. Call [`GamepadInput::poll`] once
/// per frame.
pub struct GamepadInput {
    gilrs: Option<Gilrs>,
    config: GamepadConfig,
    repeat: DirectionalRepeat,
    scroll_repeat: DirectionalRepeat,
    left_stick: Option<Direction>,
    right_stick: Option<Direction>,
    capture: Capture,
    /// The gamepad that sent the most recent input: the one to vibrate.
    last_used: Option<GamepadId>,
    /// The vibration playing, kept alive until it ends: gilrs stops an
    /// effect when it is dropped.
    rumble: Option<Effect>,
    /// Whether the navigation of the last poll was an auto-repeat step.
    navigation_repeated: bool,
}

impl GamepadInput {
    /// Starts gamepad support. If the platform backend cannot start, the
    /// input stays inert and [`GamepadInput::is_available`] returns `false`.
    pub fn new(config: GamepadConfig) -> Self {
        Self {
            gilrs: Gilrs::new().ok(),
            repeat: DirectionalRepeat::new(config.repeat),
            scroll_repeat: DirectionalRepeat::new(config.scroll_repeat),
            config,
            left_stick: None,
            right_stick: None,
            capture: Capture::Off,
            last_used: None,
            rumble: None,
            navigation_repeated: false,
        }
    }

    /// Whether the gamepad backend started.
    pub fn is_available(&self) -> bool {
        self.gilrs.is_some()
    }

    /// Whether at least one gamepad is connected.
    pub fn any_connected(&self) -> bool {
        self.gilrs
            .as_ref()
            .is_some_and(|g| g.gamepads().next().is_some())
    }

    /// Its configuration.
    pub fn config(&self) -> &GamepadConfig {
        &self.config
    }

    /// Replaces the configuration, keeping the gamepad connection.
    pub fn set_config(&mut self, config: GamepadConfig) {
        self.repeat = DirectionalRepeat::new(config.repeat);
        self.scroll_repeat = DirectionalRepeat::new(config.scroll_repeat);
        self.config = config;
    }

    /// Starts waiting for a button press to capture, e.g. for a "press the
    /// button to bind" screen. Until a button is captured, gamepad input
    /// produces no actions.
    pub fn start_capture(&mut self) {
        self.capture = Capture::Waiting;
    }

    /// Stops waiting for a button without capturing one.
    pub fn cancel_capture(&mut self) {
        self.capture = Capture::Off;
    }

    /// Whether [`GamepadInput::start_capture`] is still waiting for a press.
    pub fn is_capturing(&self) -> bool {
        self.capture == Capture::Waiting
    }

    /// The captured button, once. Ends the capture.
    pub fn take_captured(&mut self) -> Option<Button> {
        match self.capture {
            Capture::Captured(button) => {
                self.capture = Capture::Off;
                Some(button)
            }
            _ => None,
        }
    }

    /// Whether the [`Action::Navigate`] of the last [`GamepadInput::poll`]
    /// was an auto-repeat step of a held direction, rather than a new press.
    pub fn navigation_repeated(&self) -> bool {
        self.navigation_repeated
    }

    /// Vibrates the gamepad used most recently (or, before any input, every
    /// connected gamepad that can vibrate), replacing any vibration still
    /// playing. Returns `false` if no gamepad could vibrate.
    pub fn rumble(&mut self, rumble: Rumble) -> bool {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return false;
        };
        let targets: Vec<GamepadId> = gilrs
            .gamepads()
            .filter(|(id, gamepad)| {
                gamepad.is_ff_supported() && self.last_used.is_none_or(|last| last == *id)
            })
            .map(|(id, _)| id)
            .collect();
        if targets.is_empty() {
            return false;
        }
        let mut builder = EffectBuilder::new();
        for effect in rumble.base_effects() {
            builder.add_effect(effect);
        }
        let effect = builder
            .gamepads(&targets)
            .repeat(rumble.repeat())
            .finish(gilrs);
        match effect {
            Ok(effect) if effect.play().is_ok() => {
                self.rumble = Some(effect);
                true
            }
            _ => false,
        }
    }

    /// Reads pending gamepad input at time `now` (seconds, any monotonic
    /// clock) and appends the resulting actions to `out`.
    pub fn poll(&mut self, now: f64, out: &mut Vec<Action>) {
        self.navigation_repeated = false;
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };

        // Button presses come from events, so a press shorter than a frame is
        // never lost. The D-pad press is remembered for the same reason.
        let mut tapped = None;
        let capturing = self.capture == Capture::Waiting;
        while let Some(event) = gilrs.next_event() {
            if matches!(
                event.event,
                EventType::ButtonPressed(..) | EventType::AxisChanged(..)
            ) {
                self.last_used = Some(event.id);
            }
            let EventType::ButtonPressed(button, _) = event.event else {
                continue;
            };
            if self.capture == Capture::Waiting {
                self.capture = Capture::Captured(button);
            } else if capturing {
                // Captured earlier in this poll: swallow the rest.
            } else if let Some(direction) = dpad_direction(button) {
                tapped = Some(direction);
            } else if let Some(action) = self.config.buttons.action_for(button) {
                out.push(action);
            }
        }

        // Held directions come from the current state, for auto-repeat.
        let mut dpad = None;
        let mut left = (0.0_f32, 0.0_f32);
        let mut right = (0.0_f32, 0.0_f32);
        for (_, gamepad) in gilrs.gamepads() {
            if dpad.is_none() {
                dpad = DPAD
                    .iter()
                    .find(|(b, _)| gamepad.is_pressed(*b))
                    .map(|(_, d)| *d);
            }
            strongest(
                &mut left,
                gamepad.value(Axis::LeftStickX),
                gamepad.value(Axis::LeftStickY),
            );
            strongest(
                &mut right,
                gamepad.value(Axis::RightStickX),
                gamepad.value(Axis::RightStickY),
            );
        }

        if capturing {
            // Forget held directions, so nothing fires when capture ends.
            self.repeat.update(None, now);
            self.scroll_repeat.update(None, now);
            return;
        }

        let stick = &self.config.stick;
        self.left_stick = if self.config.left_stick_navigates {
            stick_direction(left.0, left.1, self.left_stick, stick)
        } else {
            None
        };
        self.right_stick = if self.config.right_stick_scrolls {
            stick_direction(right.0, right.1, self.right_stick, stick)
        } else {
            None
        };

        let held = dpad.or(self.left_stick);
        let was_held = self.repeat.held();
        let step = self.repeat.update(held, now);
        if let Some(direction) = step.or(tapped) {
            self.navigation_repeated = step.is_some() && was_held == step && tapped.is_none();
            out.push(Action::Navigate(direction));
        }
        if let Some(direction) = self.scroll_repeat.update(self.right_stick, now) {
            out.push(Action::Scroll(direction));
        }
    }
}

/// Keeps in `best` whichever stick position is pushed further.
fn strongest(best: &mut (f32, f32), x: f32, y: f32) {
    if x.abs().max(y.abs()) > best.0.abs().max(best.1.abs()) {
        *best = (x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_map() {
        let map = ButtonMap::default();
        assert_eq!(map.action_for(Button::South), Some(Action::Activate));
        assert_eq!(map.action_for(Button::East), Some(Action::Back));
        assert_eq!(map.action_for(Button::RightTrigger), Some(Action::Next));
        assert_eq!(map.action_for(Button::LeftTrigger), Some(Action::Previous));
        assert_eq!(map.action_for(Button::North), Some(Action::ContextMenu));
        assert_eq!(map.action_for(Button::West), Some(Action::CloseAll));
        assert_eq!(map.action_for(Button::Start), Some(Action::Menu));
        assert_eq!(map.action_for(Button::Select), Some(Action::View));
        assert_eq!(
            map.action_for(Button::LeftTrigger2),
            Some(Action::PreviousTab)
        );
        assert_eq!(map.action_for(Button::RightTrigger2), Some(Action::NextTab));
    }

    #[test]
    fn every_bindable_action_has_a_default_button() {
        let map = ButtonMap::default();
        for action in ButtonMap::BINDABLE {
            let buttons = map.buttons(action).unwrap();
            assert!(!buttons.is_empty(), "{action:?}");
            assert!(buttons.iter().all(|b| map.action_for(*b) == Some(action)));
        }
    }

    #[test]
    fn app_actions_can_be_rebound() {
        let mut map = ButtonMap::default();
        map.bind(Action::Menu, Button::North);
        assert_eq!(map.menu, vec![Button::North]);
        assert_eq!(map.action_for(Button::Start), None);
        map.bind(Action::NextTab, Button::North);
        assert!(map.menu.is_empty(), "a button triggers one action only");
        assert_eq!(map.action_for(Button::North), Some(Action::NextTab));
    }

    #[test]
    fn bind_moves_button_between_actions() {
        let mut map = ButtonMap::default();
        map.bind(Action::Activate, Button::East);
        assert_eq!(map.activate, vec![Button::East]);
        assert!(map.back.is_empty());
        assert_eq!(map.action_for(Button::East), Some(Action::Activate));
        assert_eq!(map.action_for(Button::South), None);
    }

    #[test]
    fn bind_ignores_directional_actions() {
        let mut map = ButtonMap::default();
        map.bind(Action::Navigate(Direction::Up), Button::North);
        assert_eq!(map, ButtonMap::default());
    }

    #[test]
    fn dpad_buttons_are_directions() {
        assert_eq!(dpad_direction(Button::DPadLeft), Some(Direction::Left));
        assert_eq!(dpad_direction(Button::South), None);
    }

    #[test]
    fn rumble_strength_is_clamped() {
        assert_eq!(magnitude(0.0), 0);
        assert_eq!(magnitude(1.0), u16::MAX);
        assert_eq!(magnitude(2.0), u16::MAX);
        assert_eq!(magnitude(-1.0), 0);
        assert_eq!(magnitude(0.5), 32768);
    }

    #[test]
    fn rumble_plays_both_motors_for_its_duration() {
        let rumble = Rumble {
            strong: 1.0,
            weak: 0.0,
            duration: Duration::from_millis(200),
        };
        let effects: Vec<_> = rumble.base_effects().collect();
        assert_eq!(effects.len(), 2);
        assert_eq!(
            effects[0].kind,
            BaseEffectType::Strong {
                magnitude: u16::MAX
            }
        );
        assert_eq!(effects[1].kind, BaseEffectType::Weak { magnitude: 0 });
        assert!(
            effects
                .iter()
                .all(|e| e.scheduling.play_for == Ticks::from_ms(200))
        );
    }

    /// Which steps of `rumble` gilrs plays, simulating its scheduler:
    /// at each step it computes the strength, and stops the effect once the
    /// step count is past `Repeat::For`, still playing that step.
    fn audible_steps(rumble: Rumble) -> usize {
        let Repeat::For(max) = rumble.repeat() else {
            panic!("the rumble must end");
        };
        let effect = rumble.base_effects().last().unwrap();
        let (play_for, cycle) = (effect.scheduling.play_for, effect.scheduling.dur());
        let step = Ticks::from_ms(Rumble::STEP.as_millis() as u32);
        let mut audible = 0;
        let mut t = Ticks::from_ms(0);
        loop {
            let stopping = t > max;
            if t % cycle < play_for {
                audible += 1;
            }
            if stopping {
                return audible;
            }
            t += step;
        }
    }

    #[test]
    fn rumble_lasts_exactly_its_steps() {
        let with = |ms| Rumble {
            duration: Duration::from_millis(ms),
            ..Default::default()
        };
        assert_eq!(
            audible_steps(Rumble::default().with_steps(1)),
            1,
            "one 50 ms step"
        );
        assert_eq!(audible_steps(Rumble::default()), 3);
        assert_eq!(audible_steps(with(0)), 1);
        assert_eq!(audible_steps(with(60)), 2, "rounded up");
        assert_eq!(audible_steps(with(300)), 6);
    }

    #[test]
    fn strongest_keeps_furthest_push() {
        let mut best = (0.0, 0.0);
        strongest(&mut best, 0.2, 0.1);
        strongest(&mut best, -0.1, -0.9);
        strongest(&mut best, 0.5, 0.0);
        assert_eq!(best, (-0.1, -0.9));
    }
}
