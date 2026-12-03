/// A direction on the screen plane. Screen coordinates grow right (x) and down (y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Direction {
    /// Towards the top of the screen.
    Up,
    /// Towards the bottom of the screen.
    Down,
    /// Towards the left edge.
    Left,
    /// Towards the right edge.
    Right,
}

impl Direction {
    /// `true` for [`Direction::Up`] and [`Direction::Left`]: the directions that
    /// go "backwards" in reading order.
    pub fn is_backwards(self) -> bool {
        matches!(self, Direction::Up | Direction::Left)
    }

    /// The direction back: Up for Down, Left for Right…
    pub fn opposite(self) -> Self {
        match self {
            Direction::Up => Direction::Down,
            Direction::Down => Direction::Up,
            Direction::Left => Direction::Right,
            Direction::Right => Direction::Left,
        }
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
    /// Go back: stop editing a text field, close the innermost popup (a
    /// submenu before its menu); otherwise handled by the application
    /// (leave a screen…).
    Back,
    /// Back all the way at once: stop editing, close every open popup (a
    /// menu with its submenus, a combo box), and go back in the application
    /// as [`Action::Back`] does once nothing else is open (the application
    /// sees it as Back).
    CloseAll,
    /// Open the context menu of the focused widget, as a right click would.
    ContextMenu,
    /// Open the main menu, or pause. Handled by the application.
    Menu,
    /// A secondary view: options, details, a different layout. Handled by
    /// the application.
    View,
    /// Switch to the previous tab or page. Handled by the application.
    PreviousTab,
    /// Switch to the next tab or page. Handled by the application.
    NextTab,
    /// Scroll the area that contains the focused widget, one step, without
    /// moving the focus. The direction is the one the view moves in:
    /// `Down` reveals content further down.
    Scroll(Direction),
}

impl Action {
    /// Whether the application decides what the action does, rather than the
    /// UI library: [`Action::Back`], [`Action::Menu`], [`Action::View`],
    /// [`Action::PreviousTab`] and [`Action::NextTab`].
    pub fn is_handled_by_app(self) -> bool {
        matches!(
            self,
            Action::Back | Action::Menu | Action::View | Action::PreviousTab | Action::NextTab
        )
    }
}
