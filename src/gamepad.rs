use gilrs::{Axis, Button, EventType, Gilrs};

use crate::{
    Action, Direction, DirectionalRepeat, RepeatConfig, StickConfig, stick::stick_direction,
};

/// Which gamepad buttons trigger which [`Action`]. The D-pad always navigates.
///
/// Button names follow gilrs' position-based layout: `South` is A on an Xbox
/// pad and Cross on a PlayStation pad.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct ButtonMap {
    pub activate: Vec<Button>,
    pub back: Vec<Button>,
    pub next: Vec<Button>,
    pub previous: Vec<Button>,
}

impl Default for ButtonMap {
    fn default() -> Self {
        Self {
            activate: vec![Button::South],
            back: vec![Button::East],
            next: vec![Button::RightTrigger],
            previous: vec![Button::LeftTrigger],
        }
    }
}

impl ButtonMap {
    /// The action bound to `button`, if any.
    pub fn action_for(&self, button: Button) -> Option<Action> {
        [
            (&self.activate, Action::Activate),
            (&self.back, Action::Back),
            (&self.next, Action::Next),
            (&self.previous, Action::Previous),
        ]
        .into_iter()
        .find(|(buttons, _)| buttons.contains(&button))
        .map(|(_, action)| action)
    }

    /// Binds `button` to `action` only, removing it from any other action.
    /// Directional and scroll actions are not bindable and are ignored.
    pub fn bind(&mut self, action: Action, button: Button) {
        if matches!(action, Action::Navigate(_) | Action::Scroll(_)) {
            return;
        }
        for list in [
            &mut self.activate,
            &mut self.back,
            &mut self.next,
            &mut self.previous,
        ] {
            list.retain(|b| *b != button);
        }
        let target = match action {
            Action::Activate => &mut self.activate,
            Action::Back => &mut self.back,
            Action::Next => &mut self.next,
            _ => &mut self.previous,
        };
        *target = vec![button];
    }
}

/// Configuration for [`GamepadInput`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GamepadConfig {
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

    /// Reads pending gamepad input at time `now` (seconds, any monotonic
    /// clock) and appends the resulting actions to `out`.
    pub fn poll(&mut self, now: f64, out: &mut Vec<Action>) {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };

        // Button presses come from events, so a press shorter than a frame is
        // never lost. The D-pad press is remembered for the same reason.
        let mut tapped = None;
        let capturing = self.capture == Capture::Waiting;
        while let Some(event) = gilrs.next_event() {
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
        if let Some(direction) = self.repeat.update(held, now).or(tapped) {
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
        assert_eq!(map.action_for(Button::North), None);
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
    fn strongest_keeps_furthest_push() {
        let mut best = (0.0, 0.0);
        strongest(&mut best, 0.2, 0.1);
        strongest(&mut best, -0.1, -0.9);
        strongest(&mut best, 0.5, 0.0);
        assert_eq!(best, (-0.1, -0.9));
    }
}
