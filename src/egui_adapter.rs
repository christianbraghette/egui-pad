use std::collections::VecDeque;

use egui::{
    Context, Event, EventFilter, FocusDirection, Id, Key, Modifiers, PlatformOutput, RawInput,
    Stroke,
    accesskit::{self, ActionRequest, TreeId},
};

use std::collections::HashMap;

use crate::{
    Action, Direction,
    navigator::{self, Group, is_popup_layer},
};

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
    pub modifiers: Modifiers,
    pub key: Key,
}

impl KeyBinding {
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }

    fn matches(&self, key: Key, modifiers: Modifiers) -> bool {
        self.key == key && modifiers.matches_exact(self.modifiers)
    }
}

/// Keyboard shortcuts for actions that have no key in egui. By default:
///
/// - Alt + Left / Right: previous / next tab;
/// - Alt + Up / Down: scroll up / down;
/// - Alt + Shift + Left / Right: scroll sideways (Shift turns scrolling
///   sideways, as with the mouse wheel).
///
/// Alt rather than Ctrl: Ctrl + arrows are taken by macOS (Spaces, Mission
/// Control), and Ctrl + Alt + arrows by many Linux desktops (workspaces) and
/// by AltGr on Windows. Any [`Action`] can be bound, e.g. [`Action::Menu`].
///
/// Shortcuts do nothing while a text field is being edited, where Alt (or
/// Ctrl) + arrows move the text cursor by word. Holding a shortcut repeats
/// only scrolling.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct KeyMap {
    pub bindings: Vec<(KeyBinding, Action)>,
}

impl Default for KeyMap {
    fn default() -> Self {
        let alt = |key| KeyBinding::new(Modifiers::ALT, key);
        let alt_shift = |key| KeyBinding::new(Modifiers::ALT | Modifiers::SHIFT, key);
        Self {
            bindings: vec![
                (alt(Key::ArrowLeft), Action::PreviousTab),
                (alt(Key::ArrowRight), Action::NextTab),
                (alt(Key::ArrowUp), Action::Scroll(Direction::Up)),
                (alt(Key::ArrowDown), Action::Scroll(Direction::Down)),
                (alt_shift(Key::ArrowLeft), Action::Scroll(Direction::Left)),
                (alt_shift(Key::ArrowRight), Action::Scroll(Direction::Right)),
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

/// Configuration for [`ActionInjector`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct InjectorConfig {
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
}

impl Default for InjectorConfig {
    fn default() -> Self {
        Self {
            focus_policy: FocusPolicy::OnInput,
            focus_on_first_arrow: true,
            restore_focus: true,
            scroll_to_focus: true,
            keys: KeyMap::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Step {
    direction: Direction,
    /// Whether an arrow key went to egui for this step, which the focused
    /// widget may use (a slider changes its value). A step out of a text
    /// field sends none.
    arrow_sent: bool,
}

/// How many recently focused widgets are remembered for focus restoration.
const HISTORY_LEN: usize = 32;

/// Applies device-independent [`Action`]s to egui.
///
/// It relies only on egui's public behaviour: arrows move the focus
/// spatially, Tab sequentially, Enter clicks the focused widget.
///
/// Text fields work like on a TV: with keyboard or gamepad, focusing a field
/// does not start editing it. There is no text cursor and no request for an
/// on-screen keyboard, and the arrows keep moving the focus. Activate (A,
/// Enter) or typing starts editing; Back (B, Escape) or Activate again stops
/// it and leaves the focus on the field. A click or tap edits at once, as in
/// plain egui.
///
/// Three calls are needed per pass:
///
/// 1. [`ActionInjector::inject`] on the pass' [`RawInput`], before the pass.
/// 2. [`ActionInjector::begin_pass`] at the start of the pass, before any UI.
/// 3. [`ActionInjector::end_pass`] on the pass' output, before the platform
///    sees it.
///
/// The [`crate::EguiPad`] plugin makes all three calls for you.
#[derive(Clone, Debug, Default)]
pub struct ActionInjector {
    config: InjectorConfig,
    modality: InputModality,
    last_focused: Option<Id>,
    /// The actions for the application that arrived for the pass being run.
    pressed: Vec<Action>,
    /// The last move egui-pad made: from, to, and its direction. Pressing
    /// the opposite direction right after goes back where it came from,
    /// even where the rules would pick another widget (e.g. from the end of
    /// a long row down to a short one and back).
    last_move: Option<(Id, Id, Direction)>,
    /// The focus groups of the pass being run (see
    /// [`ActionInjector::add_group`]).
    groups: Vec<Group>,
    /// For each focus group, the widget in it that had the focus last.
    remembered: HashMap<Id, Id>,
    /// The focus filters widgets set in the pass being run, with
    /// [`ActionInjector::set_focus_lock_filter`].
    locks: Vec<(Id, EventFilter)>,
    /// Recently focused widgets, oldest first.
    history: VecDeque<Id>,
    /// The first directional input of the pass, if any.
    navigation: Option<Direction>,
    /// The text field being edited, if any. A focused text field that is
    /// not being edited only holds the focus, like any other widget.
    editing: Option<Id>,
    /// A move out of a text field that is not being edited: arrow keys
    /// would move its text cursor instead, so none is sent to egui.
    move_out_of_text: Option<Direction>,
    /// The directional step asked for in the pass being run, if a widget
    /// has the focus. egui-pad moves the focus itself (see [`crate::spatial`]):
    /// egui's own move is cancelled in `begin_pass`, and the target is found
    /// in `end_pass`, once it is known whether the focused widget used the
    /// arrow (see [`keeps_arrow`]). The focus moves there at the end of the
    /// pass, as egui's own move would.
    step: Option<Step>,
    /// The text cursor stroke from the style, saved while the cursor is
    /// hidden because a focused field is not being edited.
    hidden_cursor: Option<Stroke>,
    /// Under [`FocusPolicy::Always`], whether focus was already given
    /// automatically since it was lost; avoids retrying every pass on a
    /// screen with nothing focusable.
    auto_focus_attempted: bool,
}

impl ActionInjector {
    pub fn new(config: InjectorConfig) -> Self {
        let modality = match config.focus_policy {
            FocusPolicy::OnInput => InputModality::Pointer,
            FocusPolicy::Always => InputModality::Directional,
        };
        Self {
            config,
            modality,
            ..Default::default()
        }
    }

    pub fn config(&self) -> &InjectorConfig {
        &self.config
    }

    /// Replaces the configuration, keeping the focus history.
    pub fn set_config(&mut self, config: InjectorConfig) {
        self.config = config;
        self.auto_focus_attempted = false;
    }

    /// The device kind used most recently.
    pub fn modality(&self) -> InputModality {
        self.modality
    }

    /// Whether [`Action::Back`] arrived for the pass being run. A Back that
    /// stops editing a text field does not count.
    pub fn back_pressed(&self) -> bool {
        self.pressed(Action::Back)
    }

    /// Whether `action`, one the application handles (see
    /// [`Action::is_handled_by_app`]), arrived for the pass being run.
    /// Always `false` for the other actions, which egui-pad applies itself.
    pub fn pressed(&self, action: Action) -> bool {
        self.pressed.contains(&action)
    }

    /// Tells egui-pad that the focused widget `id` uses the arrows of
    /// `filter` (e.g. a custom knob that turns with Left / Right), so they
    /// do not move the focus away from it. Call it every pass while the
    /// widget has the focus, as egui's `Memory::set_focus_lock_filter`, which
    /// egui-pad cannot read. egui's sliders and text fields need nothing.
    pub fn set_focus_lock_filter(&mut self, id: Id, filter: EventFilter) {
        self.locks.push((id, filter));
    }

    /// Adds a focus group to the pass being run: `members`, the widgets
    /// added inside it. The arrows move through a group first; leaving it,
    /// the group moves as one block, and entering a group goes back to the
    /// widget in it that had the focus last.
    pub fn add_group(&mut self, id: Id, members: impl IntoIterator<Item = Id>) {
        self.groups.push(Group {
            id,
            members: members.into_iter().collect(),
        });
    }

    /// Whether a text field is being edited: the moment to show an
    /// on-screen keyboard, if the application has its own.
    pub fn is_editing_text(&self) -> bool {
        self.editing.is_some()
    }

    /// Whether `text_field` (the focused text field, if any) only holds the
    /// focus without being edited.
    fn is_parked(&self, text_field: Option<Id>) -> bool {
        text_field.is_some() && self.editing.is_none()
    }

    /// Step 1, before every pass: adds the effects of `actions` (and the fixes
    /// for keyboard input) to `raw`.
    ///
    /// Returns `true` if it changed anything, in which case one more pass is
    /// worth running so that egui can settle (e.g. scroll to the newly
    /// focused widget).
    pub fn inject(&mut self, ctx: &Context, raw: &mut RawInput, actions: &[Action]) -> bool {
        let events_before = raw.events.len();
        self.pressed.clear();
        self.locks.clear();
        self.groups.clear();
        self.navigation = None;
        self.move_out_of_text = None;
        self.update_modality(&raw.events, actions);

        // Focus moves at the end of a pass, so here we see the result of the
        // previous one.
        let focused = ctx.memory(|m| m.focused());
        if self.config.scroll_to_focus
            && self.modality == InputModality::Directional
            && focused != self.last_focused
            && let Some(id) = focused
        {
            raw.events
                .push(accesskit_request(id, accesskit::Action::ScrollIntoView));
        }
        self.last_focused = focused;

        if self.config.focus_on_first_arrow {
            self.navigation = first_arrow(&raw.events);
        }

        // A text field (also a DragValue, which edits as text when focused)
        // keeps the arrows for its cursor and value. Unless it is being
        // edited, they move the focus instead.
        let text_field = focused.filter(|id| is_text_input(ctx, *id));
        if self.editing.is_some() && self.editing != text_field {
            self.editing = None;
        }
        if self.modality == InputModality::Pointer && text_field.is_some() {
            // Clicked or tapped: edit at once, as plain egui does.
            self.editing = text_field;
        }
        let mut changed = false;
        let mut actions = actions.to_vec();
        if self.editing.is_none() {
            changed |= self.take_shortcuts(raw, &mut actions);
        }
        if self.is_parked(text_field) {
            changed |= self.filter_keys_while_parked(raw, text_field);
        } else if self.editing.is_some() {
            changed |= self.filter_keys_while_editing(raw);
        }

        for action in &actions {
            match *action {
                Action::Navigate(direction) => {
                    self.navigation.get_or_insert(direction);
                    match focused {
                        // Without focus, begin_pass gives it instead.
                        None => {}
                        Some(_) if self.is_parked(text_field) => {
                            self.move_out_of_text.get_or_insert(direction);
                        }
                        Some(_) => push_key(raw, arrow_key(direction), Modifiers::NONE),
                    }
                }
                Action::Next => push_key(raw, Key::Tab, Modifiers::NONE),
                Action::Previous => push_key(raw, Key::Tab, Modifiers::SHIFT),
                Action::Activate => match text_field {
                    // Start editing, or confirm and stop: the focus stays.
                    Some(_) if self.editing.is_none() => self.editing = text_field,
                    Some(_) => self.editing = None,
                    None => push_key(raw, Key::Enter, Modifiers::NONE),
                },
                Action::Back => {
                    // First Back closes the editing, like closing the
                    // keyboard on a TV (not Escape: in egui it drops the
                    // focus), then an open popup; only then is it the app's.
                    let stopped_editing = self.editing.take().is_some();
                    if !stopped_editing && egui::Popup::is_any_open(ctx) {
                        self.close_popups(ctx);
                        changed = true;
                    } else if !stopped_editing {
                        self.pressed.push(Action::Back);
                    }
                }
                Action::Menu | Action::View | Action::PreviousTab | Action::NextTab => {
                    self.pressed.push(*action);
                }
                Action::Scroll(direction) => {
                    if let Some(id) = focused {
                        raw.events
                            .push(accesskit_request(id, scroll_action(direction)));
                    }
                }
            }
        }

        self.step = match self.move_out_of_text {
            Some(direction) => Some(Step {
                direction,
                arrow_sent: false,
            }),
            None => focused.and(first_arrow(&raw.events)).map(|direction| Step {
                direction,
                arrow_sent: true,
            }),
        };

        self.hide_cursor(ctx, self.is_parked(text_field));

        changed || raw.events.len() > events_before
    }

    /// Closes the open popups (combo boxes, menus, colour pickers) and gives
    /// the focus back to the widget focused before them, the one that
    /// opened them.
    fn close_popups(&self, ctx: &Context) {
        egui::Popup::close_all(ctx);
        let opener = self.history.iter().rev().copied().find(|id| {
            ctx.read_response(*id).is_some_and(|response| {
                !is_popup_layer(response.layer_id) && is_reachable(ctx, *id)
            })
        });
        if let Some(id) = opener {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Hides the text cursor of a focused field that is not being edited,
    /// by clearing the cursor stroke in the style; restores it afterwards.
    /// (Not by telling egui the window lost focus: that also removes the
    /// field's focus highlight.)
    fn hide_cursor(&mut self, ctx: &Context, hide: bool) {
        match (hide, self.hidden_cursor) {
            (true, None) => {
                let stroke = ctx.global_style().visuals.text_cursor.stroke;
                self.hidden_cursor = Some(stroke);
                ctx.global_style_mut(|s| s.visuals.text_cursor.stroke = Stroke::NONE);
            }
            (false, Some(stroke)) => {
                self.hidden_cursor = None;
                ctx.global_style_mut(|s| s.visuals.text_cursor.stroke = stroke);
            }
            _ => {}
        }
    }

    /// Removes the presses of [`InjectorConfig::keys`] from `raw` and appends
    /// their actions to `actions`.
    fn take_shortcuts(&self, raw: &mut RawInput, actions: &mut Vec<Action>) -> bool {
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
    fn filter_keys_while_parked(&mut self, raw: &mut RawInput, text_field: Option<Id>) -> bool {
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
            Event::Text(_) => {
                start_editing = true;
                true
            }
            _ => true,
        });
        if let Some(direction) = moves.first() {
            self.move_out_of_text.get_or_insert(*direction);
        }
        if start_editing {
            self.editing = text_field;
        }
        raw.events.len() != before || start_editing
    }

    /// Keyboard while editing a text field: Escape stops editing and keeps
    /// the focus (in egui it would drop the focus).
    fn filter_keys_while_editing(&mut self, raw: &mut RawInput) -> bool {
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
        }
        raw.events.len() != before
    }

    /// Step 2, at the start of every pass, before any UI code: makes sure the
    /// right widget has the focus.
    ///
    /// - A focus left behind a modal dialog moves into the dialog.
    /// - A lost focus is given back when the user navigates, or at once under
    ///   [`FocusPolicy::Always`].
    ///
    /// Returns `true` if it gave the focus or a move is under way, in which
    /// case one more pass is worth running.
    pub fn begin_pass(&mut self, ctx: &Context) -> bool {
        let directional = self.modality == InputModality::Directional;
        let navigation = self.navigation.take();

        let mut focused = ctx.memory(|m| m.focused());
        if let Some(id) = focused
            && directional
            && !is_reachable(ctx, id)
        {
            // Behind a modal, or gone: let it go so the focus can move on.
            ctx.memory_mut(|m| m.surrender_focus(id));
            focused = None;
        }

        if let Some(id) = focused {
            self.remember(id);
            if self.editing != Some(id) {
                clear_selection(ctx, id);
            }
            self.auto_focus_attempted = false;
            if self.step.is_some() && self.editing != Some(id) {
                // egui-pad finds the target itself, in `end_pass`. (While
                // editing, the arrows belong to the text, and egui decides.)
                ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
            }
            return self.step.is_some();
        }
        self.step = None;

        let automatic = self.config.focus_policy == FocusPolicy::Always
            && directional
            && !self.auto_focus_attempted;
        if navigation.is_none() && !automatic {
            return false;
        }
        if navigation.is_none() {
            self.auto_focus_attempted = true;
        }

        let restore = if self.config.restore_focus {
            self.history
                .iter()
                .rev()
                .copied()
                .find(|id| is_reachable(ctx, *id))
        } else {
            None
        };
        ctx.memory_mut(|m| match restore {
            Some(id) => {
                m.request_focus(id);
                // The input that brought the focus back must not also move it.
                m.move_focus(FocusDirection::None);
            }
            // With nothing focused, egui gives Next to the first widget and
            // Previous to the last.
            None if navigation.is_some_and(Direction::is_backwards) => {
                m.move_focus(FocusDirection::Previous);
            }
            None => m.move_focus(FocusDirection::Next),
        });
        true
    }

    /// Step 3, on the output of every pass:
    ///
    /// - finds where a directional step moves the focus, unless the focused
    ///   widget used the arrow;
    /// - a focused text field that is not being edited must not ask the
    ///   platform for text input, which may bring up an on-screen keyboard.
    pub fn end_pass(&mut self, ctx: &Context, output: &mut PlatformOutput) {
        if let Some(step) = self.step.take()
            && let Some(focused) = ctx.memory(|m| m.focused())
            && self.editing != Some(focused)
            && (!step.arrow_sent || !self.keeps_arrow(ctx, focused, step.direction))
            && let Some(target) = self.way_back(ctx, focused, step.direction).or_else(|| {
                navigator::find_target(ctx, focused, step.direction, &self.groups, &self.remembered)
            })
        {
            ctx.memory_mut(|m| m.request_focus(target));
            self.last_move = Some((focused, target, step.direction));
        }
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            for group in self.groups.iter().filter(|g| g.members.contains(&focused)) {
                self.remembered.insert(group.id, focused);
            }
        }

        let text_field = ctx
            .memory(|m| m.focused())
            .filter(|id| is_text_input(ctx, *id));
        if self.modality == InputModality::Directional
            && text_field.is_some()
            && self.editing != text_field
        {
            output.ime = None;
        }
    }

    /// Where the focus came from, if the last move brought it to `focused`
    /// and `direction` goes back.
    fn way_back(&self, ctx: &Context, focused: Id, direction: Direction) -> Option<Id> {
        let (from, to, moved) = self.last_move?;
        (to == focused && moved == direction.opposite() && is_reachable(ctx, from)).then_some(from)
    }

    /// Whether the focused widget `id` used the arrow of `direction` in this
    /// pass, so the focus must stay:
    ///
    /// - A widget that said so with [`Self::set_focus_lock_filter`].
    /// - A slider keeps the arrows of its axis (it changes its value). It
    ///   tells egui with a focus filter, which cannot be read: it is
    ///   recognised as egui draws it, a widget that senses drags but not
    ///   clicks, longer along its axis.
    /// - Other widgets, like `DragValue`, consume the key.
    fn keeps_arrow(&self, ctx: &Context, id: Id, direction: Direction) -> bool {
        let horizontal = matches!(direction, Direction::Left | Direction::Right);
        if let Some((_, filter)) = self.locks.iter().rev().find(|(lock, _)| *lock == id) {
            return if horizontal {
                filter.horizontal_arrows
            } else {
                filter.vertical_arrows
            };
        }
        let slider_axis = ctx.viewport(|v| {
            v.this_pass.widgets.get(id).and_then(|w| {
                (w.sense.senses_drag() && !w.sense.senses_click())
                    .then(|| w.rect.width() >= w.rect.height())
            })
        });
        slider_axis == Some(horizontal) || !arrow_unused(ctx, direction)
    }

    fn remember(&mut self, id: Id) {
        if self.history.back() == Some(&id) {
            return;
        }
        self.history.retain(|old| *old != id);
        if self.history.len() == HISTORY_LEN {
            self.history.pop_front();
        }
        self.history.push_back(id);
    }

    fn update_modality(&mut self, events: &[Event], actions: &[Action]) {
        for event in events {
            match event {
                Event::PointerButton { .. } | Event::Touch { .. } | Event::MouseWheel { .. } => {
                    self.modality = InputModality::Pointer;
                }
                Event::Key {
                    key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight | Key::Tab,
                    pressed: true,
                    ..
                } => self.modality = InputModality::Directional,
                _ => {}
            }
        }
        if !actions.is_empty() {
            self.modality = InputModality::Directional;
        }
    }
}

/// Whether an unmodified press of the arrow for `direction` is still among
/// the pass' input: no widget consumed it.
fn arrow_unused(ctx: &Context, direction: Direction) -> bool {
    let arrow = arrow_key(direction);
    ctx.input(|i| {
        i.events.iter().any(|event| {
            matches!(
                event,
                Event::Key { key, pressed: true, modifiers, .. }
                    if *key == arrow && !modifiers.any()
            )
        })
    })
}

/// Whether `id` was on screen in the last pass and can take the focus now
/// (focusable, enabled, and not behind a modal).
///
/// Focusable matters because automatic ids depend on position: after a
/// screen change, a remembered id may belong to a label, which egui refuses
/// to focus.
fn is_reachable(ctx: &Context, id: Id) -> bool {
    ctx.read_response(id).is_some_and(|response| {
        response.sense.is_focusable()
            && response.enabled()
            && ctx.memory(|m| m.allows_interaction(response.layer_id))
    })
}

/// Whether `id` is a text field, including a `DragValue` that was edited as
/// text.
fn is_text_input(ctx: &Context, id: Id) -> bool {
    egui::text_edit::TextEditState::load(ctx, id).is_some()
}

/// Collapses the selection of text field `id`, if any, to a cursor at its
/// end. A field that is only focused shows no selection; e.g. a `DragValue`
/// selects all its text when it gains the focus.
fn clear_selection(ctx: &Context, id: Id) {
    let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) else {
        return;
    };
    if let Some(range) = state.cursor.char_range()
        && range.primary != range.secondary
    {
        let end = if range.primary.index >= range.secondary.index {
            range.primary
        } else {
            range.secondary
        };
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ctx, id);
    }
}

fn key_direction(key: Key) -> Option<Direction> {
    match key {
        Key::ArrowUp => Some(Direction::Up),
        Key::ArrowDown => Some(Direction::Down),
        Key::ArrowLeft => Some(Direction::Left),
        Key::ArrowRight => Some(Direction::Right),
        _ => None,
    }
}

fn arrow_key(direction: Direction) -> Key {
    match direction {
        Direction::Up => Key::ArrowUp,
        Direction::Down => Key::ArrowDown,
        Direction::Left => Key::ArrowLeft,
        Direction::Right => Key::ArrowRight,
    }
}

fn scroll_action(direction: Direction) -> accesskit::Action {
    match direction {
        Direction::Up => accesskit::Action::ScrollUp,
        Direction::Down => accesskit::Action::ScrollDown,
        Direction::Left => accesskit::Action::ScrollLeft,
        Direction::Right => accesskit::Action::ScrollRight,
    }
}

/// The first unmodified arrow press in `events`, as egui would read it.
fn first_arrow(events: &[Event]) -> Option<Direction> {
    events.iter().find_map(|event| match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } if !modifiers.any() => key_direction(*key),
        _ => None,
    })
}

/// A full key press: press and release in the same pass, so the key is never
/// left held down.
fn push_key(raw: &mut RawInput, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        raw.events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
    }
}

/// An AccessKit request aimed at a widget. egui handles these for every
/// widget, whether or not a screen reader is running.
fn accesskit_request(id: Id, action: accesskit::Action) -> Event {
    Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id.accesskit_id(),
        data: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modal, Pos2, Rect, ScrollArea, vec2};

    struct Harness {
        ctx: Context,
        injector: ActionInjector,
        time: f64,
        /// Whether the last pass asked the platform for text input (IME),
        /// which is what brings up an on-screen keyboard.
        wants_text_input: bool,
        /// What the last pass painted.
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    impl Harness {
        fn new() -> Self {
            Self::with_config(InjectorConfig::default())
        }

        fn with_config(config: InjectorConfig) -> Self {
            Self {
                ctx: Context::default(),
                injector: ActionInjector::new(config),
                time: 0.0,
                wants_text_input: false,
                shapes: Vec::new(),
            }
        }

        fn always() -> Self {
            Self::with_config(InjectorConfig {
                focus_policy: FocusPolicy::Always,
                ..Default::default()
            })
        }

        /// Runs one pass with keyboard `events` and gamepad `actions`.
        fn pass<R>(
            &mut self,
            events: Vec<Event>,
            actions: &[Action],
            mut ui_fn: impl FnMut(&mut egui::Ui) -> R,
        ) -> R {
            self.time += 1.0 / 60.0;
            let mut raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
                time: Some(self.time),
                focused: true,
                events,
                ..Default::default()
            };
            self.injector.inject(&self.ctx, &mut raw, actions);
            let mut result = None;
            let injector = &mut self.injector;
            let mut output = self.ctx.run_ui(raw, |ui| {
                injector.begin_pass(ui.ctx());
                result = Some(ui_fn(ui));
            });
            self.injector
                .end_pass(&self.ctx, &mut output.platform_output);
            self.wants_text_input = output.platform_output.ime.is_some();
            self.shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            result.unwrap()
        }

        /// Runs passes with no input until egui settles.
        fn idle<R>(&mut self, mut ui_fn: impl FnMut(&mut egui::Ui) -> R) -> R {
            for _ in 0..3 {
                self.pass(vec![], &[], &mut ui_fn);
            }
            self.pass(vec![], &[], ui_fn)
        }

        fn focused(&self) -> Option<Id> {
            self.ctx.memory(|m| m.focused())
        }

        /// Whether the last pass outlined `rect` the way egui shows focus on
        /// a text field: a frame stroked in the selection colour.
        fn outlined_as_focused(&self, rect: Rect) -> bool {
            fn find(shape: &egui::Shape, color: egui::Color32, rect: Rect) -> bool {
                match shape {
                    egui::Shape::Rect(r) => {
                        r.stroke.width > 0.0
                            && r.stroke.color == color
                            && r.rect.expand(2.0).contains_rect(rect.shrink(2.0))
                    }
                    egui::Shape::Vec(shapes) => shapes.iter().any(|s| find(s, color, rect)),
                    _ => false,
                }
            }
            let color = self.ctx.global_style().visuals.selection.stroke.color;
            self.shapes.iter().any(|c| find(&c.shape, color, rect))
        }
    }

    /// Two buttons stacked vertically. Returns their ids and whether each was clicked.
    fn two_buttons(ui: &mut egui::Ui) -> ([Id; 2], [bool; 2]) {
        let a = ui.button("A");
        let b = ui.button("B");
        ([a.id, b.id], [a.clicked(), b.clicked()])
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    const DOWN: Action = Action::Navigate(Direction::Down);
    const UP: Action = Action::Navigate(Direction::Up);

    #[test]
    fn first_navigation_focuses_first_widget() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[], two_buttons);
        assert_eq!(h.focused(), None);
        h.pass(vec![], &[DOWN], two_buttons);
        assert_eq!(h.focused(), Some(ids[0]));
    }

    #[test]
    fn first_navigation_up_focuses_last_widget() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[], two_buttons);
        h.pass(vec![], &[UP], two_buttons);
        assert_eq!(h.focused(), Some(ids[1]));
    }

    #[test]
    fn navigates_and_activates() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
        h.pass(vec![], &[DOWN], two_buttons);
        assert_eq!(h.focused(), Some(ids[1]));
        let (_, clicked) = h.pass(vec![], &[Action::Activate], two_buttons);
        assert_eq!(clicked, [false, true]);
        assert_eq!(h.injector.modality(), InputModality::Directional);
    }

    #[test]
    fn first_keyboard_arrow_focuses_without_moving() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[], two_buttons);
        h.pass(vec![key(Key::ArrowDown)], &[], two_buttons);
        assert_eq!(h.focused(), Some(ids[0]));
    }

    #[test]
    fn back_keeps_focus() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
        h.pass(vec![], &[Action::Back], two_buttons);
        assert!(h.injector.back_pressed());
        assert_eq!(h.focused(), Some(ids[0]));
        h.pass(vec![], &[], two_buttons);
        assert!(!h.injector.back_pressed());
    }

    #[test]
    fn app_actions_are_reported_for_one_pass() {
        let mut h = Harness::new();
        let app = [
            Action::Menu,
            Action::View,
            Action::PreviousTab,
            Action::NextTab,
        ];
        let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
        for action in app {
            h.pass(vec![], &[action], two_buttons);
            assert!(h.injector.pressed(action), "{action:?}");
            assert!(app.iter().all(|a| *a == action || !h.injector.pressed(*a)));
            assert_eq!(
                h.focused(),
                Some(ids[0]),
                "{action:?} leaves the focus alone"
            );
            h.pass(vec![], &[], two_buttons);
            assert!(!h.injector.pressed(action), "{action:?} lasts one pass");
        }
        assert!(
            !h.injector.pressed(DOWN),
            "applied by egui-pad, not reported"
        );
    }

    fn alt(key: Key, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::ALT,
        }
    }

    #[test]
    fn alt_arrows_switch_tabs_and_keep_the_focus() {
        let mut h = Harness::new();
        let (ids, _) = h.pass(vec![], &[DOWN], two_buttons);
        h.pass(vec![alt(Key::ArrowRight, false)], &[], two_buttons);
        assert!(h.injector.pressed(Action::NextTab));
        h.pass(vec![alt(Key::ArrowLeft, false)], &[], two_buttons);
        assert!(h.injector.pressed(Action::PreviousTab));
        h.pass(vec![alt(Key::ArrowRight, true)], &[], two_buttons);
        assert!(
            !h.injector.pressed(Action::NextTab),
            "holding does not repeat tabs"
        );
        h.idle(two_buttons);
        assert_eq!(h.focused(), Some(ids[0]));
    }

    #[test]
    fn alt_arrows_scroll() {
        let mut h = Harness::new();
        h.pass(vec![], &[DOWN], long_list);
        let before = h.idle(long_list);
        h.pass(vec![alt(Key::ArrowDown, false)], &[], long_list);
        h.pass(vec![alt(Key::ArrowDown, true)], &[], long_list);
        let after = h.idle(long_list);
        assert!(after > before, "offset {before} -> {after}");
    }

    #[test]
    fn alt_arrows_move_by_word_while_editing() {
        let mut h = Harness::new();
        let mut value = String::from("one two");
        focus_field(&mut h, &mut value);
        h.pass(vec![], &[Action::Activate], |ui| {
            button_and_field(ui, &mut value)
        });
        h.pass(vec![alt(Key::ArrowRight, false)], &[], |ui| {
            button_and_field(ui, &mut value)
        });
        assert!(
            !h.injector.pressed(Action::NextTab),
            "the field gets the keys"
        );
        assert!(h.injector.is_editing_text());
    }

    #[test]
    fn shift_turns_scrolling_sideways() {
        let keys = KeyMap::default();
        let alt_shift = Modifiers::ALT | Modifiers::SHIFT;
        let right = Action::Scroll(Direction::Right);
        assert_eq!(keys.action_for(Key::ArrowRight, alt_shift), Some(right));
        assert_eq!(
            keys.action_for(Key::ArrowRight, Modifiers::ALT),
            Some(Action::NextTab)
        );
        let ctrl_alt = Modifiers::ALT | Modifiers::CTRL;
        assert_eq!(
            keys.action_for(Key::ArrowRight, ctrl_alt),
            None,
            "exact modifiers"
        );
    }

    #[test]
    fn shortcuts_can_be_rebound() {
        let mut keys = KeyMap::default();
        keys.bindings
            .push((KeyBinding::new(Modifiers::NONE, Key::F1), Action::Menu));
        let mut h = Harness::with_config(InjectorConfig {
            keys,
            ..Default::default()
        });
        h.pass(vec![], &[DOWN], two_buttons);
        h.pass(vec![key(Key::F1)], &[], two_buttons);
        assert!(h.injector.pressed(Action::Menu));
        h.pass(vec![alt(Key::ArrowRight, false)], &[], two_buttons);
        assert!(h.injector.pressed(Action::NextTab), "defaults still there");
    }

    #[test]
    fn pointer_input_switches_modality() {
        let mut h = Harness::new();
        h.pass(vec![], &[DOWN], two_buttons);
        assert_eq!(h.injector.modality(), InputModality::Directional);
        let click = Event::PointerButton {
            pos: Pos2::new(5.0, 5.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        h.pass(vec![click], &[], two_buttons);
        assert_eq!(h.injector.modality(), InputModality::Pointer);
    }

    #[test]
    fn always_policy_focuses_first_widget_without_input() {
        let mut h = Harness::always();
        let (ids, _) = h.pass(vec![], &[], two_buttons);
        assert_eq!(h.focused(), Some(ids[0]));
        assert_eq!(h.injector.modality(), InputModality::Directional);
    }

    #[test]
    fn always_policy_does_not_steal_focus_from_pointer_users() {
        let mut h = Harness::always();
        h.pass(vec![], &[], two_buttons);
        let click_nothing = |pressed| Event::PointerButton {
            pos: Pos2::new(390.0, 290.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.pass(vec![click_nothing(true)], &[], two_buttons);
        h.pass(vec![click_nothing(false)], &[], two_buttons);
        h.idle(two_buttons);
        assert_eq!(h.injector.modality(), InputModality::Pointer);
        assert_eq!(h.focused(), None);
    }

    /// Two screens with two buttons each, under distinct id scopes.
    fn screen(ui: &mut egui::Ui, name: &str) -> [Id; 2] {
        ui.push_id(name, |ui| [ui.button("1").id, ui.button("2").id])
            .inner
    }

    #[test]
    fn focus_returns_to_previous_screen() {
        let mut h = Harness::always();
        let a = h.pass(vec![], &[], |ui| screen(ui, "a"));
        h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
        assert_eq!(h.focused(), Some(a[1]));

        // Open screen b: the focus lands on its first widget.
        let b = h.idle(|ui| screen(ui, "b"));
        assert_eq!(h.focused(), Some(b[0]));

        // Back to a: the focus returns where it was, not to the top.
        h.idle(|ui| screen(ui, "a"));
        assert_eq!(h.focused(), Some(a[1]));
    }

    #[test]
    fn focus_is_not_restored_to_a_label_that_reuses_an_id() {
        // Without `push_id`, the label of screen b gets the automatic id the
        // button of screen a had.
        let mut h = Harness::always();
        let a = h.idle(|ui| ui.button("a").id);
        assert_eq!(h.focused(), Some(a));

        let [label, button] = h.idle(|ui| [ui.label("b").id, ui.button("b").id]);
        assert_eq!(label, a, "the test needs the ids to collide");
        assert_eq!(h.focused(), Some(button));
    }

    #[test]
    fn restore_on_input_policy_waits_for_navigation() {
        let mut h = Harness::new();
        let a = h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
        h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
        h.idle(|ui| screen(ui, "b"));
        assert_eq!(h.focused(), None);

        h.idle(|ui| screen(ui, "a"));
        assert_eq!(h.focused(), None);
        h.pass(vec![], &[DOWN], |ui| screen(ui, "a"));
        assert_eq!(h.focused(), Some(a[1]), "restored, and not moved further");
    }

    /// A button that opens a modal with an OK button that closes it.
    struct ModalScreen {
        open: bool,
        opener: Option<Id>,
        ok: Option<Id>,
    }

    impl ModalScreen {
        fn ui(&mut self, ui: &mut egui::Ui) {
            let _ = ui.button("Before");
            let opener = ui.button("Open");
            self.opener = Some(opener.id);
            if opener.clicked() {
                self.open = true;
            }
            if self.open {
                Modal::new(Id::unique("dialog")).show(ui.ctx(), |ui| {
                    let ok = ui.button("OK");
                    self.ok = Some(ok.id);
                    if ok.clicked() {
                        self.open = false;
                    }
                });
            }
        }
    }

    #[test]
    fn focus_moves_into_modal_and_back() {
        let mut h = Harness::always();
        let mut s = ModalScreen {
            open: false,
            opener: None,
            ok: None,
        };
        h.pass(vec![], &[], |ui| s.ui(ui));
        h.pass(vec![], &[DOWN], |ui| s.ui(ui));
        assert_eq!(h.focused(), s.opener);

        h.pass(vec![], &[Action::Activate], |ui| s.ui(ui));
        assert!(s.open);
        h.idle(|ui| s.ui(ui));
        assert_eq!(h.focused(), s.ok, "focus is inside the dialog");

        h.pass(vec![], &[Action::Activate], |ui| s.ui(ui));
        assert!(!s.open);
        h.idle(|ui| s.ui(ui));
        assert_eq!(h.focused(), s.opener, "focus is back on the opener");
    }

    #[test]
    fn gamepad_leaves_a_text_field_sideways() {
        // A single-line field lets Up/Down through but keeps Left/Right for
        // its cursor.
        let mut h = Harness::new();
        let mut text = String::from("hello");
        let mut ui_fn = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                let field = ui.text_edit_singleline(&mut text).id;
                let button = ui.button("Next to it").id;
                [field, button]
            })
            .inner
        };
        let ids = h.pass(vec![], &[DOWN], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[0]));
        assert!(h.ctx.text_edit_focused());

        h.pass(vec![], &[Action::Navigate(Direction::Right)], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[1]));
    }

    #[test]
    fn gamepad_leaves_a_drag_value_without_changing_it() {
        let mut h = Harness::new();
        let mut value = 70.0_f32;
        let mut ui_fn = |ui: &mut egui::Ui| {
            let a = ui.button("Above").id;
            let drag = ui.add(egui::DragValue::new(&mut value)).id;
            let b = ui.button("Below").id;
            [a, drag, b]
        };
        let ids = h.pass(vec![], &[DOWN], &mut ui_fn);
        h.pass(vec![], &[DOWN], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[1]));
        assert!(
            h.ctx.text_edit_focused(),
            "DragValue edits as text on focus"
        );

        h.pass(vec![], &[DOWN], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[2]));
        h.pass(vec![], &[UP], &mut ui_fn);
        h.pass(vec![], &[UP], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[0]));
        assert_eq!(value, 70.0);
    }

    #[test]
    fn gamepad_still_adjusts_a_slider() {
        let mut h = Harness::new();
        let mut value = 50.0_f32;
        let mut ui_fn = |ui: &mut egui::Ui| {
            ui.add(egui::Slider::new(&mut value, 0.0..=100.0).show_value(false))
                .id
        };
        let slider = h.pass(vec![], &[DOWN], &mut ui_fn);
        assert_eq!(h.focused(), Some(slider));
        h.pass(vec![], &[Action::Navigate(Direction::Right)], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert!(value > 50.0, "value is {value}");
        assert_eq!(h.focused(), Some(slider));
    }

    /// A button above a text field. Returns their ids.
    fn button_and_field(ui: &mut egui::Ui, text: &mut String) -> [Id; 2] {
        let button = ui.button("Button").id;
        let field = ui.text_edit_singleline(text).id;
        [button, field]
    }

    fn text(s: &str) -> Event {
        Event::Text(s.to_owned())
    }

    /// Focuses the field of [`button_and_field`] with the gamepad.
    fn focus_field(h: &mut Harness, text: &mut String) -> [Id; 2] {
        let ids = h.pass(vec![], &[DOWN], |ui| button_and_field(ui, text));
        h.pass(vec![], &[DOWN], |ui| button_and_field(ui, text));
        h.idle(|ui| button_and_field(ui, text));
        assert_eq!(h.focused(), Some(ids[1]));
        ids
    }

    #[test]
    fn focused_field_is_not_edited_until_activated() {
        let mut h = Harness::new();
        let mut value = String::from("hello");
        let ids = focus_field(&mut h, &mut value);
        assert!(!h.injector.is_editing_text());
        assert!(!h.wants_text_input, "no cursor, no on-screen keyboard");

        h.pass(vec![], &[Action::Activate], |ui| {
            button_and_field(ui, &mut value)
        });
        h.idle(|ui| button_and_field(ui, &mut value));
        assert!(h.injector.is_editing_text());
        assert!(h.wants_text_input, "editing asks for text input");
        assert_eq!(h.focused(), Some(ids[1]));

        h.pass(vec![text("!")], &[], |ui| button_and_field(ui, &mut value));
        assert!(value.contains('!'), "typed into the field: {value:?}");

        // B closes the editing, keeps the focus, and is not a Back for the app.
        h.pass(vec![], &[Action::Back], |ui| {
            button_and_field(ui, &mut value)
        });
        assert!(!h.injector.back_pressed());
        h.idle(|ui| button_and_field(ui, &mut value));
        assert!(!h.injector.is_editing_text());
        assert!(!h.wants_text_input);
        assert_eq!(h.focused(), Some(ids[1]));

        // Now B is a Back for the app again, and Up leaves the field.
        h.pass(vec![], &[Action::Back], |ui| {
            button_and_field(ui, &mut value)
        });
        assert!(h.injector.back_pressed());
        h.pass(vec![], &[UP], |ui| button_and_field(ui, &mut value));
        h.idle(|ui| button_and_field(ui, &mut value));
        assert_eq!(h.focused(), Some(ids[0]));
    }

    #[test]
    fn focused_field_is_highlighted_before_and_while_editing() {
        let mut h = Harness::new();
        let mut value = String::from("hello");
        let rect = |ui: &mut egui::Ui, value: &mut String| {
            let _ = ui.button("Button");
            ui.text_edit_singleline(value).rect
        };
        let field = h.idle(|ui| rect(ui, &mut value));
        assert!(!h.outlined_as_focused(field), "no highlight without focus");

        focus_field(&mut h, &mut value);
        h.idle(|ui| rect(ui, &mut value));
        assert!(!h.injector.is_editing_text());
        assert!(
            h.outlined_as_focused(field),
            "highlighted while only focused"
        );

        let cursor = |h: &Harness| h.ctx.global_style().visuals.text_cursor.stroke;
        assert_eq!(
            cursor(&h),
            Stroke::NONE,
            "no text cursor while only focused"
        );

        h.pass(vec![], &[Action::Activate], |ui| rect(ui, &mut value));
        h.idle(|ui| rect(ui, &mut value));
        assert!(h.injector.is_editing_text());
        assert!(
            h.outlined_as_focused(field),
            "still highlighted while editing"
        );
        assert_eq!(
            cursor(&h),
            Context::default().global_style().visuals.text_cursor.stroke
        );
    }

    /// Whether field `id` currently shows a selection (not just a cursor).
    fn has_selection(h: &Harness, id: Id) -> bool {
        egui::text_edit::TextEditState::load(&h.ctx, id)
            .and_then(|s| s.cursor.char_range())
            .is_some_and(|r| r.primary != r.secondary)
    }

    #[test]
    fn next_and_previous_do_not_select_the_text_of_a_drag_value() {
        for action in [Action::Next, Action::Previous] {
            let mut h = Harness::new();
            let mut value = 70.0_f32;
            let mut ui_fn = |ui: &mut egui::Ui| ui.add(egui::DragValue::new(&mut value)).id;
            h.pass(vec![], &[], &mut ui_fn);
            let id = h.pass(vec![], &[action], &mut ui_fn);
            for _ in 0..4 {
                h.pass(vec![], &[], &mut ui_fn);
                assert!(!has_selection(&h, id), "{action:?}: text selected");
            }
            assert_eq!(h.focused(), Some(id));
        }
    }

    #[test]
    fn activate_confirms_editing_and_keeps_focus() {
        let mut h = Harness::always();
        let mut value = String::new();
        let ids = focus_field(&mut h, &mut value);
        h.pass(vec![], &[Action::Activate], |ui| {
            button_and_field(ui, &mut value)
        });
        assert!(h.injector.is_editing_text());
        h.pass(vec![], &[Action::Activate], |ui| {
            button_and_field(ui, &mut value)
        });
        h.idle(|ui| button_and_field(ui, &mut value));
        assert!(!h.injector.is_editing_text());
        assert_eq!(h.focused(), Some(ids[1]));
    }

    #[test]
    fn keyboard_navigates_through_a_field_and_edits_with_enter() {
        let mut h = Harness::new();
        let mut value = String::from("abc");
        let mut ui_fn = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                let field = ui.text_edit_singleline(&mut value).id;
                let button = ui.button("Next to it").id;
                [field, button]
            })
            .inner
        };
        let ids = h.pass(vec![key(Key::ArrowDown)], &[], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[0]));
        assert!(!h.wants_text_input);

        // Enter edits; now Right moves the text cursor, not the focus.
        h.pass(vec![key(Key::Enter)], &[], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert!(h.injector.is_editing_text());
        h.pass(vec![key(Key::ArrowRight)], &[], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[0]));

        // Escape stops editing and keeps the focus; then Right moves it.
        h.pass(vec![key(Key::Escape)], &[], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert!(!h.injector.is_editing_text());
        assert_eq!(h.focused(), Some(ids[0]));
        h.pass(vec![key(Key::ArrowRight)], &[], &mut ui_fn);
        h.idle(&mut ui_fn);
        assert_eq!(h.focused(), Some(ids[1]));
    }

    #[test]
    fn typing_on_a_focused_field_starts_editing() {
        let mut h = Harness::new();
        let mut value = String::new();
        focus_field(&mut h, &mut value);
        h.pass(vec![text("x")], &[], |ui| button_and_field(ui, &mut value));
        assert!(h.injector.is_editing_text());
        assert_eq!(value, "x");
    }

    #[test]
    fn clicking_a_field_edits_at_once() {
        let mut h = Harness::new();
        let mut value = String::new();
        let field = h.idle(|ui| ui.text_edit_singleline(&mut value).rect);
        let pos = field.center();
        let pointer = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        h.pass(vec![Event::PointerMoved(pos)], &[], |ui| {
            ui.text_edit_singleline(&mut value)
        });
        h.pass(vec![pointer(true)], &[], |ui| {
            ui.text_edit_singleline(&mut value)
        });
        h.pass(vec![pointer(false)], &[], |ui| {
            ui.text_edit_singleline(&mut value)
        });
        h.idle(|ui| ui.text_edit_singleline(&mut value));
        assert!(h.ctx.text_edit_focused());
        assert!(h.injector.is_editing_text());
        assert!(h.wants_text_input);
    }

    fn long_list(ui: &mut egui::Ui) -> f32 {
        ScrollArea::vertical()
            .max_height(100.0)
            .show(ui, |ui| {
                for i in 0..40 {
                    let _ = ui.button(format!("Item {i}"));
                }
            })
            .state
            .clamped_offset()
            .y
    }

    /// Moves the focus 16 items down a 40-item list in a 100 px tall
    /// scroll area and returns the final vertical scroll offset.
    fn scroll_offset_after_navigating(config: InjectorConfig) -> f32 {
        let mut h = Harness::with_config(config);
        for _ in 0..16 {
            h.pass(vec![], &[DOWN], long_list);
        }
        h.pass(vec![], &[], long_list)
    }

    #[test]
    fn scrolls_focused_widget_into_view() {
        let offset = scroll_offset_after_navigating(InjectorConfig::default());
        assert!(offset > 0.0, "scroll offset is {offset}");
    }

    #[test]
    fn without_scroll_to_focus_egui_does_not_scroll() {
        let offset = scroll_offset_after_navigating(InjectorConfig {
            scroll_to_focus: false,
            ..Default::default()
        });
        assert_eq!(offset, 0.0);
    }

    #[test]
    fn scroll_action_scrolls_area_of_focused_widget() {
        let mut h = Harness::new();
        h.pass(vec![], &[DOWN], long_list);
        let focused = h.focused();
        let before = h.idle(long_list);
        h.pass(vec![], &[Action::Scroll(Direction::Down)], long_list);
        let after = h.idle(long_list);
        assert!(after > before, "offset {before} -> {after}");
        assert_eq!(h.focused(), focused, "scrolling does not move the focus");

        h.pass(vec![], &[Action::Scroll(Direction::Up)], long_list);
        let back = h.idle(long_list);
        assert!(back < after, "offset {after} -> {back}");
    }
}
