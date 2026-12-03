//! Spatial navigation: which widget the focus moves to for a direction.
//!
//! Rules from TV interfaces, in place of egui's own search, which scores
//! closeness over alignment in a cone from the centre and often jumps
//! between rows:
//!
//! - A candidate must lie in the direction: both its edges further along it
//!   than the focused widget's.
//! - Up and down go to the next row: the widgets level with the closest one
//!   in the direction. A widget in line two rows away never beats the next
//!   row, however far to the side the next row's widgets are.
//! - Left and right go to the next column the same way, among the widgets
//!   on the row (overlapping the focused one vertically). With nothing
//!   further on the row, the focus stays.
//! - In the next row or column, the widget most in line with the focused
//!   one wins (the first in reading order on a tie: the top card of a
//!   column, beside a tall one); with none in line, the closest across.

use std::cmp::Ordering;

use egui::Rect;

use crate::Direction;

/// Picks, among `candidates`, the one to move to from `from` in
/// `direction`, if any.
pub(crate) fn best_candidate<T>(
    from: Rect,
    direction: Direction,
    candidates: impl IntoIterator<Item = (T, Rect)>,
) -> Option<T> {
    let candidates: Vec<(T, Rect)> = candidates
        .into_iter()
        .filter(|(_, rect)| is_in_direction(from, *rect, direction))
        // Left and right stay on the row.
        .filter(|(_, rect)| !is_horizontal(direction) || overlap(from, *rect, direction) > 0.0)
        .collect();

    // The next line in the direction: the next row for up and down, the
    // next column for left and right. It holds the closest candidate, and
    // every candidate level with it.
    let nearest = candidates.iter().map(|(_, rect)| *rect).min_by(|a, b| {
        let key = |r: Rect| {
            (
                major_distance(from, r, direction),
                minor_distance(from, r, direction),
            )
        };
        key(*a).partial_cmp(&key(*b)).unwrap_or(Ordering::Equal)
    })?;
    let along = |r: Rect| {
        if is_horizontal(direction) {
            r.x_range()
        } else {
            r.y_range()
        }
    };
    candidates
        .into_iter()
        .filter(|(_, rect)| along(*rect).intersects(along(nearest)))
        .min_by(|(_, a), (_, b)| {
            line_rank(from, *a, direction)
                .partial_cmp(&line_rank(from, *b, direction))
                .unwrap_or(Ordering::Equal)
        })
        .map(|(item, _)| item)
}

/// How a candidate of the next line ranks, lowest first: the one in line
/// with `from` (overlapping it most across the direction; on a tie, the
/// closest, then the first in reading order), else the closest across.
fn line_rank(from: Rect, to: Rect, direction: Direction) -> (bool, f32, f32, f32) {
    let overlap = overlap(from, to, direction);
    if overlap > 0.0 {
        let start = if is_horizontal(direction) {
            to.top()
        } else {
            to.left()
        };
        (false, -overlap, major_distance(from, to, direction), start)
    } else {
        (true, minor_distance(from, to, direction), 0.0, 0.0)
    }
}

/// How much `to` overlaps `from` across `direction`: 0 if not in line.
fn overlap(from: Rect, to: Rect, direction: Direction) -> f32 {
    let (a, b) = if is_horizontal(direction) {
        (from.y_range(), to.y_range())
    } else {
        (from.x_range(), to.x_range())
    };
    (a.max.min(b.max) - a.min.max(b.min)).max(0.0)
}

fn is_horizontal(direction: Direction) -> bool {
    matches!(direction, Direction::Left | Direction::Right)
}

/// Whether `to` lies further along `direction` than `from`: both its
/// edges are further along. (A tall widget beside `from` that reaches below
/// it is not below it.)
fn is_in_direction(from: Rect, to: Rect, direction: Direction) -> bool {
    match direction {
        Direction::Right => to.left() > from.left() && to.right() > from.right(),
        Direction::Left => to.right() < from.right() && to.left() < from.left(),
        Direction::Down => to.top() > from.top() && to.bottom() > from.bottom(),
        Direction::Up => to.bottom() < from.bottom() && to.top() < from.top(),
    }
}

/// The gap from `from`'s leading edge to `to`'s near edge, along
/// `direction`; 0 if they overlap.
fn major_distance(from: Rect, to: Rect, direction: Direction) -> f32 {
    let gap = match direction {
        Direction::Right => to.left() - from.right(),
        Direction::Left => from.left() - to.right(),
        Direction::Down => to.top() - from.bottom(),
        Direction::Up => from.top() - to.bottom(),
    };
    gap.max(0.0)
}

/// The offset between the centres, across `direction`.
fn minor_distance(from: Rect, to: Rect, direction: Direction) -> f32 {
    if is_horizontal(direction) {
        (from.center().y - to.center().y).abs()
    } else {
        (from.center().x - to.center().x).abs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    /// A widget at (`x`, `y`), `w` wide and 20 high.
    fn widget(x: f32, y: f32, w: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, 20.0))
    }

    fn pick(
        from: Rect,
        direction: Direction,
        candidates: &[(&'static str, Rect)],
    ) -> Option<&'static str> {
        best_candidate(from, direction, candidates.iter().copied())
    }

    #[test]
    fn right_skips_a_missing_widget_instead_of_changing_row() {
        // A row with a gap where a disabled button would be, and a row below
        // that starts closer.
        let small = widget(80.0, 0.0, 40.0);
        let row = [
            ("link", widget(220.0, 0.0, 40.0)),
            ("below", widget(130.0, 24.0, 60.0)),
        ];
        assert_eq!(pick(small, Direction::Right, &row), Some("link"));
    }

    #[test]
    fn right_at_the_end_of_a_row_stays() {
        let last = widget(200.0, 0.0, 40.0);
        let others = [
            ("next row", widget(250.0, 30.0, 40.0)),
            ("first", widget(0.0, 0.0, 40.0)),
        ];
        assert_eq!(pick(last, Direction::Right, &others), None);
    }

    #[test]
    fn down_from_the_end_of_a_row_goes_to_the_next_row() {
        // Cherry, last of a row of radios; below it a combo box on the left,
        // and further down a wide slider in line with Cherry.
        let cherry = widget(200.0, 0.0, 60.0);
        let below = [
            ("combo", widget(0.0, 24.0, 100.0)),
            ("slider", widget(0.0, 100.0, 300.0)),
        ];
        assert_eq!(pick(cherry, Direction::Down, &below), Some("combo"));
    }

    #[test]
    fn down_prefers_the_widget_in_line_on_the_next_row() {
        let medium = widget(80.0, 0.0, 70.0);
        let row = [
            ("left", widget(0.0, 32.0, 70.0)),
            ("in line", widget(75.0, 32.0, 90.0)),
            ("right", widget(170.0, 32.0, 60.0)),
        ];
        assert_eq!(pick(medium, Direction::Down, &row), Some("in line"));
    }

    #[test]
    fn up_goes_to_the_next_row_even_if_far_to_the_side() {
        // High, last of a row of radios; above it a checkbox on the left,
        // and above that a slider with a number box in line with High.
        let high = widget(140.0, 100.0, 50.0);
        let above = [
            ("checkbox", widget(8.0, 76.0, 80.0)),
            ("number box", widget(116.0, 52.0, 40.0)),
        ];
        assert_eq!(pick(high, Direction::Up, &above), Some("checkbox"));
    }

    #[test]
    fn down_ignores_a_tall_widget_beside() {
        // A number box beside a vertical slider that reaches below it.
        let number_box = widget(110.0, 24.0, 40.0);
        let others = [
            (
                "vertical slider",
                Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 100.0)),
            ),
            ("below", widget(0.0, 110.0, 100.0)),
        ];
        assert_eq!(pick(number_box, Direction::Down, &others), Some("below"));
    }

    #[test]
    fn beside_a_tall_card_the_top_one_of_the_column_wins() {
        // Masonry: a tall card, and beside it two cards it overlaps as much.
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 70.0));
        let column = [
            (
                "bottom",
                Rect::from_min_size(pos2(110.0, 40.0), vec2(100.0, 30.0)),
            ),
            (
                "top",
                Rect::from_min_size(pos2(110.0, 0.0), vec2(100.0, 30.0)),
            ),
        ];
        assert_eq!(pick(tall, Direction::Right, &column), Some("top"));
    }

    #[test]
    fn grid_moves_to_neighbours() {
        let cell = |row: f32, col: f32| widget(col * 50.0, row * 24.0, 40.0);
        let grid: Vec<(&'static str, Rect)> = vec![
            ("a1", cell(0.0, 0.0)),
            ("a2", cell(0.0, 1.0)),
            ("b1", cell(1.0, 0.0)),
            ("b2", cell(1.0, 1.0)),
        ];
        let from = cell(0.0, 0.0);
        let others: Vec<_> = grid[1..].to_vec();
        assert_eq!(pick(from, Direction::Right, &others), Some("a2"));
        assert_eq!(pick(from, Direction::Down, &others), Some("b1"));
        assert_eq!(pick(from, Direction::Up, &others), None);
        assert_eq!(pick(from, Direction::Left, &others), None);
    }

    #[test]
    fn up_from_a_tall_widget_reaches_the_row_above() {
        let vertical_slider = Rect::from_min_size(pos2(0.0, 100.0), vec2(20.0, 100.0));
        let above = [
            ("above", widget(0.0, 70.0, 100.0)),
            ("beside", widget(30.0, 120.0, 80.0)),
        ];
        assert_eq!(pick(vertical_slider, Direction::Up, &above), Some("above"));
        assert_eq!(
            pick(vertical_slider, Direction::Right, &above),
            Some("beside")
        );
    }
}
