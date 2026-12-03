/// A direction on the screen plane. Screen coordinates grow right (x) and down (y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// `true` for [`Direction::Up`] and [`Direction::Left`]: the directions that
    /// go "backwards" in reading order.
    pub fn is_backwards(self) -> bool {
        matches!(self, Direction::Up | Direction::Left)
    }
}

/// A device-independent UI action.
///
/// Input sources (gamepad, custom bindings…) produce actions; framework adapters
/// turn them into whatever the UI library understands. Widgets never need to
/// know which device the user is holding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Action {
    /// Move the focus to the nearest widget in this direction.
    Navigate(Direction),
    /// Move the focus to the next widget in sequential order (like Tab).
    Next,
    /// Move the focus to the previous widget in sequential order (like Shift+Tab).
    Previous,
    /// Press the focused widget (like Enter or a click).
    Activate,
    /// Go back: close a popup, leave a screen. Handled by the application.
    Back,
    /// Scroll the area that contains the focused widget, one step, without
    /// moving the focus. The direction is the one the view moves in:
    /// `Down` reveals content further down.
    Scroll(Direction),
}
