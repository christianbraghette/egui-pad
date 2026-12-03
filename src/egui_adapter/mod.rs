//! Applies device-independent actions to egui: [`ActionInjector`] and its
//! configuration.

use std::collections::{HashMap, VecDeque};

use egui::{
    Context, Event, EventFilter, FocusDirection, Id, Key, Modifiers, PlatformOutput, RawInput,
    Stroke, accesskit,
};

use crate::{
    Action, Direction,
    navigator::{self, Group, is_popup_layer},
};

mod config;
mod keys;
#[cfg(test)]
mod tests;
mod widgets;

pub use config::{FocusPolicy, InjectorConfig, InputModality, KeyBinding, KeyMap, SliderMode};
use widgets::*;

/// What Enter starts on a focused widget that holds the focus without
/// taking keys.
#[derive(Clone, Copy, Debug)]
enum Start {
    /// Editing this text field.
    Editing(Option<Id>),
    /// Adjusting this slider.
    Adjusting(Option<Id>),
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
    /// The direction of the last Next / Previous, to skip past a window
    /// title bar or panel edge it lands on.
    sequential: Option<FocusDirection>,
    /// Under [`SliderMode::Activate`], the slider being adjusted, if any.
    adjusting: Option<Id>,
    /// The focus filters of the last pass, to tell at the start of a pass
    /// which widget uses the arrows.
    last_locks: Vec<(Id, EventFilter)>,
    /// A right click started on the focused widget, to release at the next
    /// pass, for [`Action::ContextMenu`].
    pending_release: Option<egui::Pos2>,
    /// After the right click: the pointer to take away at the next pass. Not
    /// with the release: a context menu opens where the pointer is.
    pending_pointer_gone: bool,
    /// A widget to right click once it is scrolled into view.
    pending_context_menu: Option<Id>,
    /// Under [`InjectorConfig::escape_hold`]: when Escape went down, and
    /// whether holding it already did X.
    escape_down: Option<(f64, bool)>,
    /// The actions Escape gave in the pass being run, under
    /// [`InjectorConfig::escape_hold`].
    escape_actions: Vec<Action>,
    /// The pointer egui-pad put on the focused widget, for its tooltip.
    hover: Option<(Id, egui::Pos2)>,
    /// The focused widget the pointer was last placed for. After the real
    /// mouse moves, the pointer is placed again only once the focus moves.
    hover_for: Option<Id>,
    /// Whether a Back or close-all of this pass already did something here:
    /// stopped editing, closed popups.
    back_had_effect: bool,
    /// The focus groups of the pass being run (see
    /// [`ActionInjector::add_group`]).
    groups: Vec<Group>,
    /// For each focus group, the widget in it that had the focus last.
    remembered: HashMap<Id, Id>,
    /// The focus groups of the last pass.
    last_groups: Vec<Group>,
    /// The screens of the pass being run (see
    /// [`ActionInjector::add_screen`]).
    screens: Vec<Group>,
    /// The screens of the last pass.
    last_screens: Vec<Group>,
    /// For each screen, the widget in it that had the focus last.
    screen_focus: HashMap<Id, Id>,
    /// The screen of the widget that had the focus last, if it was in one.
    focus_screen: Option<Id>,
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
    /// An injector with nothing focused yet.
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

    /// Its configuration.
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
            back_to: None,
        });
    }

    /// Like [`ActionInjector::add_group`], for a group that answers to
    /// group `back_to`: Back from inside it, with nothing else to close,
    /// moves the focus to `back_to` (to its widget that had the focus last)
    /// instead of reaching the app.
    pub fn add_group_with_back(
        &mut self,
        id: Id,
        back_to: Id,
        members: impl IntoIterator<Item = Id>,
    ) {
        self.groups.push(Group {
            id,
            members: members.into_iter().collect(),
            back_to: Some(back_to),
        });
    }

    /// Adds a screen to the pass being run: `members`, the widgets added
    /// inside it. When the screen shown changes and the focus is lost with
    /// it, the focus goes to the widget of the new screen that had it last,
    /// else to its first widget.
    pub fn add_screen(&mut self, id: Id, members: impl IntoIterator<Item = Id>) {
        self.screens.push(Group {
            id,
            members: members.into_iter().collect(),
            back_to: None,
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
        self.last_locks = std::mem::take(&mut self.locks);
        // Back, in this pass's input, needs the groups of the last pass.
        self.last_groups = std::mem::take(&mut self.groups);
        self.back_had_effect = false;
        self.navigation = None;
        self.move_out_of_text = None;
        self.update_modality(&raw.events, actions);
        let real_pointer = raw.events.iter().any(|event| {
            matches!(
                event,
                Event::PointerMoved(_)
                    | Event::PointerGone
                    | Event::PointerButton { .. }
                    | Event::Touch { .. }
                    | Event::MouseWheel { .. }
            )
        });
        if std::mem::take(&mut self.pending_pointer_gone) {
            raw.events.push(Event::PointerGone);
            self.hover = None;
        }
        if let Some(pos) = self.pending_release.take() {
            raw.events.push(secondary_button(pos, false));
            self.pending_pointer_gone = true;
        }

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
        // Under SliderMode::Activate, a slider holds the focus like a text
        // field until Activate.
        let slider = focused.filter(|id| {
            self.config.slider_mode == SliderMode::Activate
                && text_field != Some(*id)
                && self.uses_arrows(ctx, *id)
        });
        if self.adjusting.is_some() && self.adjusting != slider {
            self.adjusting = None;
        }
        let parked_slider = slider.is_some() && self.adjusting.is_none();
        let parked = self.is_parked(text_field) || parked_slider;
        let mut changed = false;
        let mut actions = actions.to_vec();
        self.escape_actions.clear();
        if let Some(hold) = self.config.escape_hold {
            let now = raw.time.unwrap_or_else(|| ctx.input(|i| i.time));
            changed |= self.track_escape(raw, now, hold);
            actions.extend_from_slice(&self.escape_actions);
        }
        changed |= self.take_shortcuts(raw, &mut actions, self.editing.is_some());
        if parked {
            let start = if parked_slider {
                Start::Adjusting(slider)
            } else {
                Start::Editing(text_field)
            };
            changed |= self.filter_keys_while_parked(raw, start);
        } else if self.editing.is_some() || self.adjusting.is_some() {
            changed |= self.filter_keys_while_editing(raw);
        }

        for action in &actions {
            match *action {
                Action::Navigate(direction) => {
                    self.navigation.get_or_insert(direction);
                    match focused {
                        // Without focus, begin_pass gives it instead.
                        None => {}
                        Some(_) if parked => {
                            self.move_out_of_text.get_or_insert(direction);
                        }
                        Some(_) => push_key(raw, arrow_key(direction), Modifiers::NONE),
                    }
                }
                Action::Next => {
                    push_key(raw, Key::Tab, Modifiers::NONE);
                    self.sequential = Some(FocusDirection::Next);
                }
                Action::Previous => {
                    push_key(raw, Key::Tab, Modifiers::SHIFT);
                    self.sequential = Some(FocusDirection::Previous);
                }
                Action::Activate => match (text_field, slider) {
                    // Start editing, or confirm and stop: the focus stays.
                    (Some(_), _) if self.editing.is_none() => self.editing = text_field,
                    (Some(_), _) => self.editing = None,
                    // The same for adjusting a slider.
                    (None, Some(_)) if self.adjusting.is_none() => self.adjusting = slider,
                    (None, Some(_)) => self.adjusting = None,
                    (None, None) => push_key(raw, Key::Enter, Modifiers::NONE),
                },
                Action::Back => {
                    // First Back closes the editing, like closing the
                    // keyboard on a TV (not Escape: in egui it drops the
                    // focus), then the innermost popup; only then is it the
                    // app's.
                    let stopped = self.editing.take().is_some() | self.adjusting.take().is_some();
                    if stopped {
                        // Done: it was the editing's.
                    } else if egui::Popup::is_any_open(ctx) {
                        self.close_innermost_popup(ctx);
                        changed = true;
                    } else if let Some(target) = focused.and_then(|id| self.group_back(ctx, id)) {
                        // From a content area to the group it answers to.
                        ctx.memory_mut(|m| m.request_focus(target));
                        self.last_move = None;
                        self.back_had_effect = true;
                        changed = true;
                    } else {
                        self.pressed.push(Action::Back);
                    }
                }
                Action::CloseAll => {
                    // Everything at once: the editing, every popup, and the
                    // screen, as Back pressed until it reaches the app.
                    let stopped = self.editing.take().is_some() | self.adjusting.take().is_some();
                    self.back_had_effect |= stopped;
                    if egui::Popup::is_any_open(ctx) {
                        self.close_popups(ctx);
                        changed = true;
                    }
                    self.pressed.push(Action::Back);
                }
                Action::ContextMenu => self.pending_context_menu = focused,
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

        if let Some(id) = self.pending_context_menu.take()
            && focused == Some(id)
        {
            // A right click on the focused widget: pressed now, released at
            // the next pass. Off screen, it is scrolled into view first.
            match visible_center(ctx, id) {
                Some(pos) => {
                    raw.events.push(Event::PointerMoved(pos));
                    raw.events.push(secondary_button(pos, true));
                    self.pending_release = Some(pos);
                }
                None => {
                    raw.events
                        .push(accesskit_request(id, accesskit::Action::ScrollIntoView));
                    self.pending_context_menu = Some(id);
                }
            }
        }

        self.place_hover(ctx, raw, focused, real_pointer);

        self.hide_cursor(ctx, self.is_parked(text_field));
        changed |= self.pending_release.is_some()
            || self.pending_pointer_gone
            || self.pending_context_menu.is_some();

        changed || raw.events.len() > events_before
    }

    /// Closes the open popups (combo boxes, menus, colour pickers) and gives
    /// the focus back to the widget focused before them, the one that
    /// opened them.
    fn close_popups(&mut self, ctx: &Context) {
        self.back_had_effect = true;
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

    /// Closes the innermost popup: a submenu, with the focus back on its
    /// button in the parent menu; otherwise every popup, as
    /// [`Self::close_popups`].
    fn close_innermost_popup(&mut self, ctx: &Context) {
        use egui::containers::menu::{MenuState, SubMenu};
        let layer = ctx
            .memory(|m| m.focused())
            .and_then(|id| ctx.read_response(id))
            .map(|response| response.layer_id)
            .filter(|layer| is_popup_layer(*layer));
        let submenu_button = layer.and_then(|layer| {
            self.history
                .iter()
                .rev()
                .copied()
                .find(|id| SubMenu::id_from_widget_id(*id) == layer.id)
        });
        if let Some(button) = submenu_button
            && let Some(response) = ctx.read_response(button)
        {
            // The submenu is open while its parent menu says so.
            MenuState::from_id(ctx, response.layer_id.id, |state| state.open_item = None);
            ctx.memory_mut(|m| m.request_focus(button));
            self.back_had_effect = true;
        } else {
            self.close_popups(ctx);
        }
    }

    /// Whether a Back or [`Action::CloseAll`] of this pass already did
    /// something without the app: stopped editing, closed popups.
    pub(crate) fn back_had_effect(&self) -> bool {
        self.back_had_effect
    }

    /// Whether `id` is a widget that uses arrows: a slider, or one that set
    /// a focus filter in the last pass.
    fn uses_arrows(&self, ctx: &Context, id: Id) -> bool {
        self.last_locks
            .iter()
            .any(|(lock, f)| *lock == id && (f.horizontal_arrows || f.vertical_arrows))
            || slider_axis(ctx, id).is_some()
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
        if let (Some(hold), Some((start, false))) = (self.config.escape_hold, self.escape_down) {
            // Escape is held: a pass when it has been held long enough.
            let left = start + hold.as_secs_f64() - ctx.input(|i| i.time);
            ctx.request_repaint_after_secs(left.max(0.0) as f32);
        }
        let directional = self.modality == InputModality::Directional;
        let navigation = self.navigation.take();

        let mut focused = ctx.memory(|m| m.focused());
        if let Some(id) = focused
            && directional
            && is_chrome_id(ctx, id)
        {
            // Tab order (egui's) landed on a title bar or panel edge: on to
            // the next widget.
            let direction = self.sequential.unwrap_or(FocusDirection::Next);
            ctx.memory_mut(|m| m.move_focus(direction));
            return true;
        }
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
            self.focus_screen = self
                .last_screens
                .iter()
                .find(|screen| screen.members.contains(&id))
                .map(|screen| screen.id);
            if let Some(screen) = self.focus_screen {
                self.screen_focus.insert(screen, id);
            }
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
            self.screen_restore(ctx).or_else(|| {
                self.history
                    .iter()
                    .rev()
                    .copied()
                    .find(|id| is_reachable(ctx, *id))
            })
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

    /// Where Back moves the focus from widget `id`: the innermost group
    /// holding it that answers to another group, gives the widget of that
    /// group that had the focus last, else its first.
    fn group_back(&self, ctx: &Context, id: Id) -> Option<Id> {
        let back_to = self
            .last_groups
            .iter()
            .filter(|g| g.back_to.is_some() && g.members.contains(&id))
            .min_by_key(|g| g.members.len())?
            .back_to?;
        let target = self.last_groups.iter().find(|g| g.id == back_to)?;
        self.remembered
            .get(&back_to)
            .copied()
            .filter(|id| target.members.contains(id) && is_reachable(ctx, *id))
            .or_else(|| navigator::first_widget(ctx, &target.members))
    }

    /// Where the focus goes when the screen it was in is no longer shown:
    /// the widget of a screen shown now that had the focus last, else its
    /// first widget.
    fn screen_restore(&self, ctx: &Context) -> Option<Id> {
        let gone = self
            .focus_screen
            .is_some_and(|old| self.last_screens.iter().all(|screen| screen.id != old));
        if !gone {
            return None;
        }
        self.last_screens.iter().find_map(|screen| {
            self.screen_focus
                .get(&screen.id)
                .copied()
                .filter(|id| screen.members.contains(id) && is_reachable(ctx, *id))
                .or_else(|| navigator::first_widget(ctx, &screen.members))
        })
    }

    /// Step 3, on the output of every pass:
    ///
    /// - finds where a directional step moves the focus, unless the focused
    ///   widget used the arrow;
    /// - a focused text field that is not being edited must not ask the
    ///   platform for text input, which may bring up an on-screen keyboard.
    pub fn end_pass(&mut self, ctx: &Context, output: &mut PlatformOutput) {
        if self.hover.is_some() {
            // The pointer on the focused widget is egui-pad's: the real
            // cursor, wherever it is, keeps its shape.
            output.cursor_icon = egui::CursorIcon::Default;
        }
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
        self.last_screens = std::mem::take(&mut self.screens);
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
        slider_axis(ctx, id) == Some(horizontal) || !arrow_unused(ctx, direction)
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

    /// Puts the pointer on the `focused` widget, so that egui shows its
    /// tooltip as if the mouse rested there; takes it away when the focus
    /// leaves for a popup or nothing, or the mouse is used.
    fn place_hover(
        &mut self,
        ctx: &Context,
        raw: &mut RawInput,
        focused: Option<Id>,
        real_pointer: bool,
    ) {
        if real_pointer {
            // The mouse is back: it hovers, until the focus moves again.
            self.hover = None;
            self.hover_for = focused;
            return;
        }
        if self.pending_release.is_some()
            || self.pending_pointer_gone
            || self.pending_context_menu.is_some()
        {
            // A context menu is opening at the pointer.
            return;
        }
        let new_focus = focused != self.hover_for;
        self.hover_for = focused;
        let target = focused
            .filter(|_| {
                self.config.tooltip_on_focus
                    && self.modality == InputModality::Directional
                    && (new_focus || self.hover.is_some())
            })
            // Not in popups: hovering a submenu's button opens it.
            .filter(|id| {
                ctx.read_response(*id)
                    .is_some_and(|r| !is_popup_layer(r.layer_id))
            })
            .and_then(|id| visible_center(ctx, id).map(|pos| (id, pos)));
        match target {
            Some((id, pos)) if self.hover != Some((id, pos)) => {
                raw.events.push(Event::PointerMoved(pos));
                self.hover = Some((id, pos));
            }
            None if self.hover.take().is_some() => raw.events.push(Event::PointerGone),
            _ => {}
        }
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
