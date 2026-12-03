//! Keyboard input: shortcuts, Escape held, and the keys of a text field
//! that is focused or being edited.

use std::time::Duration;

use egui::{Event, Key, RawInput};

use super::{ActionInjector, Start, widgets::key_direction};
use crate::Action;

impl ActionInjector {
    /// Escape under [`InjectorConfig::escape_hold`]: Back when released
    /// quickly, X once held for `hold`. The actions go to `escape_actions`.
    pub(super) fn track_escape(&mut self, raw: &mut RawInput, now: f64, hold: Duration) -> bool {
        if !raw.focused {
            // The release would never come.
            self.escape_down = None;
        }
        let before = raw.events.len();
        let mut down = self.escape_down;
        let mut released_quickly = false;
        raw.events.retain(|event| match event {
            Event::Key {
                key: Key::Escape,
                pressed,
                repeat,
                modifiers,
                ..
            } if !modifiers.any() => {
                if *pressed && !*repeat {
                    down = Some((now, false));
                } else if !*pressed && let Some((_, held)) = down.take() {
                    released_quickly |= !held;
                }
                false
            }
            _ => true,
        });
        if released_quickly {
            self.escape_actions.push(Action::Back);
        }
        if let Some((start, held)) = &mut down
            && !*held
            && now - *start >= hold.as_secs_f64()
        {
            *held = true;
            self.escape_actions.push(Action::CloseAll);
        }
        self.escape_down = down;
        raw.events.len() != before
    }

    /// The actions Escape gave in the pass being run, under
    /// [`InjectorConfig::escape_hold`]: they come from the key's timing, not
    /// from a single key event.
    pub(crate) fn escape_actions(&self) -> &[Action] {
        &self.escape_actions
    }

    /// Removes the presses of [`InjectorConfig::keys`] from `raw` and appends
    /// their actions to `actions`. While `editing` a text field, only those
    /// on Escape: the other keys belong to the text.
    pub(super) fn take_shortcuts(
        &self,
        raw: &mut RawInput,
        actions: &mut Vec<Action>,
        editing: bool,
    ) -> bool {
        let before = raw.events.len();
        let keys = &self.config.keys;
        raw.events.retain(|event| {
            let Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if editing && *key != Key::Escape {
                return true;
            }
            let Some(action) = keys.action_for(*key, *modifiers) else {
                return true;
            };
            // Holding a shortcut repeats scrolling only, not e.g. tabs.
            if *pressed && (!*repeat || matches!(action, Action::Scroll(_))) {
                actions.push(action);
            }
            false
        });
        raw.events.len() != before
    }

    /// Keyboard on a focused text field that is not being edited: arrows move
    /// the focus, Enter or typing starts editing.
    pub(super) fn filter_keys_while_parked(&mut self, raw: &mut RawInput, start: Start) -> bool {
        let text_field = match start {
            Start::Editing(field) => field,
            Start::Adjusting(_) => None,
        };
        let before = raw.events.len();
        let mut start_editing = false;
        let mut moves = Vec::new();
        raw.events.retain(|event| match event {
            Event::Key {
                key,
                modifiers,
                pressed,
                ..
            } if !modifiers.any() => {
                if let Some(direction) = key_direction(*key) {
                    if *pressed {
                        moves.push(direction);
                    }
                    false
                } else if *key == Key::Enter {
                    start_editing |= *pressed;
                    false
                } else {
                    true
                }
            }
            // Typing edits a text field.
            Event::Text(_) if text_field.is_some() => {
                start_editing = true;
                true
            }
            _ => true,
        });
        if let Some(direction) = moves.first() {
            self.move_out_of_text.get_or_insert(*direction);
        }
        if start_editing {
            match start {
                Start::Editing(field) => self.editing = field,
                Start::Adjusting(slider) => self.adjusting = slider,
            }
        }
        raw.events.len() != before || start_editing
    }

    /// Keyboard while editing a text field: Escape stops editing and keeps
    /// the focus (in egui it would drop the focus).
    pub(super) fn filter_keys_while_editing(&mut self, raw: &mut RawInput) -> bool {
        let before = raw.events.len();
        let mut stop_editing = false;
        raw.events.retain(|event| match event {
            Event::Key {
                key: Key::Escape,
                modifiers,
                pressed,
                ..
            } if !modifiers.any() => {
                stop_editing |= *pressed;
                false
            }
            _ => true,
        });
        if stop_editing {
            self.editing = None;
            self.adjusting = None;
        }
        raw.events.len() != before
    }
}
