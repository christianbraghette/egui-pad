//! Questions about the widgets of a pass, and the events egui-pad sends.

use egui::{
    Context, Event, Id, Key, Modifiers, RawInput,
    accesskit::{self, ActionRequest, TreeId},
};

use crate::{Direction, navigator};

/// If `id` is a slider, whether it is horizontal. egui's sliders tell egui
/// which arrows they keep with a focus filter, which cannot be read: they
/// are recognised as egui draws them, widgets that sense drags but not
/// clicks, longer along their axis.
pub(super) fn slider_axis(ctx: &Context, id: Id) -> Option<bool> {
    let widget = ctx.viewport(|v| {
        v.this_pass
            .widgets
            .get(id)
            .or_else(|| v.prev_pass.widgets.get(id))
            .copied()
    })?;
    (widget.sense.senses_drag() && !widget.sense.senses_click())
        .then(|| widget.rect.width() >= widget.rect.height())
}

/// Whether widget `id` is a window title bar or a panel edge (see
/// [`navigator::is_chrome`]).
pub(super) fn is_chrome_id(ctx: &Context, id: Id) -> bool {
    let widget = ctx.viewport(|v| {
        v.this_pass
            .widgets
            .get(id)
            .or_else(|| v.prev_pass.widgets.get(id))
            .copied()
    });
    widget.is_some_and(|w| navigator::is_chrome(ctx, &w))
}

/// The centre of the part of widget `id` that was on screen in the last
/// pass, if it was wholly visible (not cut by a scroll area).
pub(super) fn visible_center(ctx: &Context, id: Id) -> Option<egui::Pos2> {
    let response = ctx.read_response(id)?;
    let visible = response.interact_rect;
    let whole = response.rect;
    if visible.width() < whole.width() - 0.5 || visible.height() < whole.height() - 0.5 {
        return None;
    }
    let center = visible.center();
    Some(
        ctx.layer_transform_to_global(response.layer_id)
            .map_or(center, |transform| transform * center),
    )
}

pub(super) fn secondary_button(pos: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Whether an unmodified press of the arrow for `direction` is still among
/// the pass' input: no widget consumed it.
pub(super) fn arrow_unused(ctx: &Context, direction: Direction) -> bool {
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
pub(super) fn is_reachable(ctx: &Context, id: Id) -> bool {
    ctx.read_response(id).is_some_and(|response| {
        response.sense.is_focusable()
            && response.enabled()
            && ctx.memory(|m| m.allows_interaction(response.layer_id))
    }) && !is_chrome_id(ctx, id)
}

/// Whether `id` is a text field, including a `DragValue` that was edited as
/// text.
pub(super) fn is_text_input(ctx: &Context, id: Id) -> bool {
    egui::text_edit::TextEditState::load(ctx, id).is_some()
}

/// Collapses the selection of text field `id`, if any, to a cursor at its
/// end. A field that is only focused shows no selection; e.g. a `DragValue`
/// selects all its text when it gains the focus.
pub(super) fn clear_selection(ctx: &Context, id: Id) {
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

pub(super) fn key_direction(key: Key) -> Option<Direction> {
    match key {
        Key::ArrowUp => Some(Direction::Up),
        Key::ArrowDown => Some(Direction::Down),
        Key::ArrowLeft => Some(Direction::Left),
        Key::ArrowRight => Some(Direction::Right),
        _ => None,
    }
}

pub(super) fn arrow_key(direction: Direction) -> Key {
    match direction {
        Direction::Up => Key::ArrowUp,
        Direction::Down => Key::ArrowDown,
        Direction::Left => Key::ArrowLeft,
        Direction::Right => Key::ArrowRight,
    }
}

pub(super) fn scroll_action(direction: Direction) -> accesskit::Action {
    match direction {
        Direction::Up => accesskit::Action::ScrollUp,
        Direction::Down => accesskit::Action::ScrollDown,
        Direction::Left => accesskit::Action::ScrollLeft,
        Direction::Right => accesskit::Action::ScrollRight,
    }
}

/// The first unmodified arrow press in `events`, as egui would read it.
pub(super) fn first_arrow(events: &[Event]) -> Option<Direction> {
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
pub(super) fn push_key(raw: &mut RawInput, key: Key, modifiers: Modifiers) {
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
pub(super) fn accesskit_request(id: Id, action: accesskit::Action) -> Event {
    Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: id.accesskit_id(),
        data: None,
    })
}
