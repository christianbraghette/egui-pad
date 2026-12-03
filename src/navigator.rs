//! Where an arrow moves the focus on an egui screen: the widgets of the
//! pass, popups, and focus groups, with [`crate::spatial`] choosing among
//! them.

use std::collections::{HashMap, HashSet};

use egui::{Context, Id, LayerId, Order, Rect, WidgetRect};

use crate::{Direction, spatial};

/// A focus group of the pass: an area of the screen (a sidebar, a toolbar)
/// that the arrows move through first, and that moves as one block when
/// they leave it.
#[derive(Clone, Debug)]
pub(crate) struct Group {
    pub id: Id,
    /// The widgets added inside it in this pass.
    pub members: HashSet<Id>,
    /// The group that Back from this one goes to (the sidebar of a
    /// content area), if any.
    pub back_to: Option<Id>,
}

/// Whether `layer` holds popups: combo boxes, menus, colour pickers.
pub(crate) fn is_popup_layer(layer: LayerId) -> bool {
    layer.order == Order::Foreground
}

/// Whether `widget` is part of a container rather than a control: a
/// window's title bar, or the edge of a resizable panel. egui lets them take
/// the focus (for screen readers), but to arrow keys and gamepads they are
/// dead ends.
///
/// The title bar is known by its id; the panel edge by its shape, a thin
/// strip that senses clicks and drags.
pub(crate) fn is_chrome(ctx: &Context, widget: &WidgetRect) -> bool {
    if widget.id == widget.layer_id.id.with("__title_click") {
        return true;
    }
    let thickness = 2.0 * ctx.global_style().interaction.resize_grab_radius_side + 1.0;
    let size = widget.rect.size();
    widget.sense.senses_click()
        && widget.sense.senses_drag()
        && size.min_elem() <= thickness
        && size.max_elem() > 4.0 * thickness
}

/// A widget that can take the focus, in global coordinates.
#[derive(Clone, Copy)]
struct Candidate {
    id: Id,
    layer: LayerId,
    rect: Rect,
}

/// What the arrows choose between at one level: a widget, or a whole group.
#[derive(Clone, Copy)]
enum Unit<'a> {
    Widget(Id),
    Group(&'a Group),
}

/// The widget the focus moves to from `from` in `direction`, among the
/// widgets of the pass that can take the focus, if any.
///
/// - The focus stays in its layer when it can. An open popup (combo box,
///   menu) takes the focus in, and keeps it until it closes.
/// - Within `groups`, the arrows move through the innermost group of `from`
///   first. With nothing there, they leave it: the group's area is where the
///   search starts, and every other group is one target. Entering a group
///   gives the focus to the widget `remembered` for it, else to its widget
///   in the direction, else to its first.
pub(crate) fn find_target(
    ctx: &Context,
    from: Id,
    direction: Direction,
    groups: &[Group],
    remembered: &HashMap<Id, Id>,
) -> Option<Id> {
    let widgets: Vec<WidgetRect> = ctx.viewport(|viewport| {
        viewport
            .this_pass
            .widgets
            .layers()
            .flat_map(|(_, widgets)| widgets.iter().copied())
            .collect()
    });
    let global = |w: &WidgetRect| {
        ctx.layer_transform_to_global(w.layer_id)
            .map_or(w.rect, |transform| transform * w.rect)
    };
    let origin = widgets.iter().rev().find(|w| w.id == from)?;
    let from_rect = global(origin);
    let mut candidates: Vec<Candidate> = widgets
        .iter()
        .filter(|w| {
            w.id != from
                && w.sense.is_focusable()
                && w.enabled
                && w.visible
                && !is_chrome(ctx, w)
                && ctx.memory(|m| m.allows_interaction(w.layer_id))
        })
        .map(|w| Candidate {
            id: w.id,
            layer: w.layer_id,
            rect: global(w),
        })
        .collect();

    let in_popup = is_popup_layer(origin.layer_id);
    let entering_popup = !in_popup && candidates.iter().any(|c| is_popup_layer(c.layer));
    if in_popup || entering_popup {
        candidates.retain(|c| is_popup_layer(c.layer));
        let units: Vec<_> = candidates
            .iter()
            .map(|c| (Unit::Widget(c.id), c.layer, c.rect))
            .collect();
        return match pick(from_rect, origin.layer_id, direction, &units) {
            Some(Unit::Widget(id)) => Some(id),
            // Into a popup that is not in the direction pressed: its first
            // widget.
            _ if entering_popup => first_in_reading_order(candidates.iter()),
            _ => None,
        };
    }

    // The area of a group: all its widgets, focusable or not.
    let area = |group: &Group| {
        widgets
            .iter()
            .filter(|w| group.members.contains(&w.id))
            .map(global)
            .reduce(Rect::union)
    };
    // The groups of `from`, innermost first.
    let mut chain: Vec<&Group> = groups
        .iter()
        .filter(|g| g.members.contains(&from))
        .collect();
    chain.sort_by_key(|g| g.members.len());

    let mut start = from_rect;
    for level in 0..=chain.len() {
        // Where to look: inside the next group of the chain (everywhere at
        // the top), except in the group just left.
        let scope = chain.get(level).copied();
        let left = level.checked_sub(1).map(|l| chain[l]);
        if let Some(left) = left {
            start = area(left).unwrap_or(start);
        }
        let in_scope = |id: &Id| {
            scope.is_none_or(|s| s.members.contains(id))
                && left.is_none_or(|l| !l.members.contains(id))
        };
        // The groups inside the scope that do not hold `from` are targets as
        // a whole: each widget stands for the outermost one holding it.
        let targets: Vec<&Group> = groups
            .iter()
            .filter(|g| {
                !g.members.contains(&from) && scope.is_none_or(|s| g.members.is_subset(&s.members))
            })
            .collect();
        let mut units = Vec::new();
        let mut seen = HashSet::new();
        for candidate in candidates.iter().filter(|c| in_scope(&c.id)) {
            let outermost = targets
                .iter()
                .filter(|g| g.members.contains(&candidate.id))
                .max_by_key(|g| g.members.len());
            match outermost {
                Some(group) => {
                    if seen.insert(group.id)
                        && let Some(rect) = area(group)
                    {
                        units.push((Unit::Group(group), candidate.layer, rect));
                    }
                }
                None => units.push((Unit::Widget(candidate.id), candidate.layer, candidate.rect)),
            }
        }
        match pick(start, origin.layer_id, direction, &units) {
            Some(Unit::Widget(id)) => return Some(id),
            Some(Unit::Group(group)) => {
                return enter(group, from_rect, start, direction, &candidates, remembered);
            }
            None => {}
        }
    }
    None
}

/// The best of `units` from `from` in `direction`, in `layer` if possible.
fn pick<'a>(
    from: Rect,
    layer: LayerId,
    direction: Direction,
    units: &[(Unit<'a>, LayerId, Rect)],
) -> Option<Unit<'a>> {
    let among = |same_layer: bool| {
        spatial::best_candidate(
            from,
            direction,
            units
                .iter()
                .filter(|(_, l, _)| !same_layer || *l == layer)
                .map(|(unit, _, rect)| (*unit, *rect)),
        )
    };
    among(true).or_else(|| among(false))
}

/// The widget that takes the focus when the arrows enter `group` from the
/// widget at `from`, leaving the area `start` (the group it was in, or
/// `from` itself).
fn enter(
    group: &Group,
    from: Rect,
    start: Rect,
    direction: Direction,
    candidates: &[Candidate],
    remembered: &HashMap<Id, Id>,
) -> Option<Id> {
    let members: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| group.members.contains(&c.id))
        .collect();
    if let Some(id) = remembered.get(&group.id)
        && members.iter().any(|c| c.id == *id)
    {
        return Some(*id);
    }
    let in_direction_from =
        |rect| spatial::best_candidate(rect, direction, members.iter().map(|c| (c.id, c.rect)));
    in_direction_from(from)
        .or_else(|| in_direction_from(start))
        .or_else(|| first_in_reading_order(members.into_iter()))
}

/// The first of `members`, in reading order, that can take the focus, among
/// the widgets of the last pass (for the start of a pass).
pub(crate) fn first_widget(ctx: &Context, members: &HashSet<Id>) -> Option<Id> {
    let candidates: Vec<Candidate> = ctx
        .viewport(|viewport| {
            viewport
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, widgets)| widgets.iter().copied())
                .filter(|w| members.contains(&w.id))
                .collect::<Vec<_>>()
        })
        .into_iter()
        .filter(|w| {
            w.sense.is_focusable()
                && w.enabled
                && w.visible
                && !is_chrome(ctx, w)
                && ctx.memory(|m| m.allows_interaction(w.layer_id))
        })
        .map(|w| Candidate {
            id: w.id,
            layer: w.layer_id,
            rect: ctx
                .layer_transform_to_global(w.layer_id)
                .map_or(w.rect, |transform| transform * w.rect),
        })
        .collect();
    first_in_reading_order(candidates.iter())
}

fn first_in_reading_order<'a>(candidates: impl Iterator<Item = &'a Candidate>) -> Option<Id> {
    candidates
        .min_by(|a, b| {
            let (a, b) = (a.rect.min, b.rect.min);
            (a.y, a.x)
                .partial_cmp(&(b.y, b.x))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|c| c.id)
}
