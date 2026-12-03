//! A screen with as many kinds of egui widgets as possible, each section
//! testing a different case for keyboard and gamepad navigation.

use eframe::egui::{self, Color32};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fruit {
    Apple,
    Banana,
    Cherry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    First,
    Second,
    Third,
}

pub struct Widgets {
    clicks: usize,
    bold: bool,
    italic: bool,
    page: Page,
    fruit: Fruit,
    agree: bool,
    level: i32,
    vertical: f32,
    plain: f32,
    speed: f64,
    angle: f32,
    name: String,
    password: String,
    notes: String,
    color: Color32,
    menu_choice: String,
    grid_pressed: Option<(usize, usize)>,
    strip_pressed: Option<usize>,
    enabled_section: bool,
    window_open: bool,
    window_value: f32,
}

impl Default for Widgets {
    fn default() -> Self {
        Self {
            clicks: 0,
            bold: false,
            italic: true,
            page: Page::First,
            fruit: Fruit::Apple,
            agree: false,
            level: 3,
            vertical: 40.0,
            plain: 0.5,
            speed: 12.5,
            angle: 90.0,
            name: String::new(),
            password: String::new(),
            notes: "Several lines:\nUp and Down move\nbetween lines while editing.".to_owned(),
            color: Color32::from_rgb(80, 160, 230),
            menu_choice: "nothing yet".to_owned(),
            grid_pressed: None,
            strip_pressed: None,
            enabled_section: false,
            window_open: false,
            window_value: 0.3,
        }
    }
}

impl Widgets {
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Widgets");
        ui.label(
            "Every section tests a different case. The list scrolls to follow the focus; \
             the right stick or Alt + Up / Down scroll it.",
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            self.buttons(ui);
            self.choices(ui);
            self.numbers(ui);
            self.text(ui);
            self.popups(ui);
            self.grid(ui);
            self.horizontal_strip(ui);
            self.collapsing(ui);
            self.disabled(ui);
            self.window_toggle(ui);
        });
    }

    fn section(ui: &mut egui::Ui, title: &str, hint: &str) {
        ui.add_space(12.0);
        ui.separator();
        ui.strong(title);
        ui.weak(hint);
    }

    fn buttons(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Buttons",
            "Kinds of buttons in one row: Left / Right move along it. The disabled one is skipped. Rest on one to see its tooltip.",
        );
        ui.horizontal(|ui| {
            if ui
                .button("Button")
                .on_hover_text("Counts the clicks")
                .clicked()
            {
                self.clicks += 1;
            }
            if ui.small_button("Small").clicked() {
                self.clicks += 1;
            }
            ui.add_enabled(false, egui::Button::new("Disabled"));
            if ui.link("Link").clicked() {
                self.clicks += 1;
            }
            ui.toggle_value(&mut self.bold, "Bold")
                .on_hover_text("Shown as the focused widget's tooltip, as on hover");
            ui.toggle_value(&mut self.italic, "Italic")
                .on_hover_text("Italic text");
            ui.label(format!("Clicks: {}", self.clicks));
        });
        ui.horizontal(|ui| {
            ui.label("In-page tabs:");
            ui.selectable_value(&mut self.page, Page::First, "First");
            ui.selectable_value(&mut self.page, Page::Second, "Second");
            ui.selectable_value(&mut self.page, Page::Third, "Third");
            ui.label(format!("→ {:?}", self.page));
        });
    }

    fn choices(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Choices",
            "The combo box opens a popup: the focus should go into it, and B should close it.",
        );
        ui.checkbox(&mut self.agree, "Checkbox");
        ui.horizontal(|ui| {
            for fruit in [Fruit::Apple, Fruit::Banana, Fruit::Cherry] {
                ui.radio_value(&mut self.fruit, fruit, format!("{fruit:?}"));
            }
        });
        egui::ComboBox::from_label("Combo box")
            .selected_text(format!("{:?}", self.fruit))
            .show_ui(ui, |ui| {
                for fruit in [Fruit::Apple, Fruit::Banana, Fruit::Cherry] {
                    ui.selectable_value(&mut self.fruit, fruit, format!("{fruit:?}"));
                }
            });
    }

    fn numbers(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Numbers",
            "A slider keeps Left / Right to change its value; Up / Down leave it. \
             The vertical slider keeps Up / Down instead. Number boxes edit after A.",
        );
        ui.add(egui::Slider::new(&mut self.level, 0..=10).text("Integer slider"));
        ui.add(
            egui::Slider::new(&mut self.plain, 0.0..=1.0)
                .show_value(false)
                .text("Slider without number"),
        );
        ui.add(
            egui::Slider::new(&mut self.angle, 0.0..=360.0)
                .step_by(15.0)
                .suffix("°")
                .text("Stepped slider"),
        );
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.vertical, 0.0..=100.0).vertical());
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label("Number box");
                    ui.add(
                        egui::DragValue::new(&mut self.speed)
                            .speed(0.5)
                            .suffix(" km/h"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Another");
                    ui.add(egui::DragValue::new(&mut self.level).range(0..=10));
                });
                ui.add(
                    egui::ProgressBar::new(self.vertical / 100.0)
                        .show_percentage()
                        .desired_width(200.0),
                );
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Not focusable: skipped");
                });
            });
        });
    }

    fn text(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Text",
            "Focused fields are only highlighted: A, Enter or typing edits, B or Escape stops.",
        );
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Type your name"));
        });
        ui.horizontal(|ui| {
            ui.label("Password");
            ui.add(egui::TextEdit::singleline(&mut self.password).password(true));
        });
        ui.label("Notes");
        ui.add(egui::TextEdit::multiline(&mut self.notes).desired_rows(3));
    }

    fn popups(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Popups",
            "A menu with a submenu, a colour picker and a context menu (Y, or Shift + F10).              B closes the innermost popup, X all of them.",
        );
        ui.horizontal(|ui| {
            ui.menu_button("Menu", |ui| {
                for item in ["Open", "Save", "Close"] {
                    if ui.button(item).clicked() {
                        self.menu_choice = item.to_owned();
                        ui.close();
                    }
                }
                ui.menu_button("More", |ui| {
                    for item in ["Export", "Print"] {
                        if ui.button(item).clicked() {
                            self.menu_choice = item.to_owned();
                            ui.close();
                        }
                    }
                });
            });
            ui.color_edit_button_srgba(&mut self.color);
            ui.button("Right-click me").context_menu(|ui| {
                for item in ["Copy", "Paste"] {
                    if ui.button(item).clicked() {
                        self.menu_choice = item.to_owned();
                        ui.close();
                    }
                }
            });
            ui.label(format!("Chosen: {}", self.menu_choice));
        });
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Grid",
            "Spatial navigation: Up / Down / Left / Right go to the neighbour cell.",
        );
        egui::Grid::new("button_grid").show(ui, |ui| {
            for row in 0..3 {
                for column in 0..4 {
                    let label = format!("{}{}", (b'A' + row as u8) as char, column + 1);
                    if ui.button(label).clicked() {
                        self.grid_pressed = Some((row, column));
                    }
                }
                ui.end_row();
            }
        });
        if let Some((row, column)) = self.grid_pressed {
            ui.label(format!(
                "Pressed {}{}",
                (b'A' + row as u8) as char,
                column + 1
            ));
        }
    }

    fn horizontal_strip(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Horizontal scrolling",
            "The strip follows the focus sideways. Alt + Shift + Left / Right or the right \
             stick scroll it without moving the focus.",
        );
        egui::ScrollArea::horizontal()
            .id_salt("strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for i in 1..=30 {
                        if ui.button(format!("Card {i}")).clicked() {
                            self.strip_pressed = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = self.strip_pressed {
            ui.label(format!("Pressed card {i}"));
        }
    }

    fn collapsing(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Collapsing",
            "A pressed header opens; its contents join the navigation.",
        );
        egui::CollapsingHeader::new("Advanced options").show(ui, |ui| {
            ui.checkbox(&mut self.bold, "Bold (same as the toggle above)");
            if ui.button("Inner button").clicked() {
                self.clicks += 1;
            }
            egui::CollapsingHeader::new("Nested").show(ui, |ui| {
                if ui.button("Deep button").clicked() {
                    self.clicks += 1;
                }
            });
        });
    }

    fn disabled(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Disabled section",
            "While disabled, the focus skips these widgets.",
        );
        ui.checkbox(&mut self.enabled_section, "Enable the section below");
        ui.add_enabled_ui(self.enabled_section, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Sometimes disabled").clicked() {
                    self.clicks += 1;
                }
                ui.add(egui::Slider::new(&mut self.plain, 0.0..=1.0));
            });
        });
    }

    fn window_toggle(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Window",
            "A floating window is another layer: the focus moves between it and the page.",
        );
        ui.checkbox(&mut self.window_open, "Show the floating window");
        ui.add_space(24.0);
    }

    /// The floating window, shown over every screen while open.
    pub fn window(&mut self, ctx: &egui::Context) {
        let mut open = self.window_open;
        egui::Window::new("Floating window")
            .open(&mut open)
            .default_pos([420.0, 120.0])
            .show(ctx, |ui| {
                ui.label("Reach it with the arrows or LB / RB.");
                ui.add(egui::Slider::new(&mut self.window_value, 0.0..=1.0).text("Value"));
                if ui.button("Close").clicked() {
                    self.window_open = false;
                }
            });
        self.window_open &= open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Harness;
    use egui_pad::Direction::{self, Down, Left, Right, Up};

    #[test]
    fn right_skips_the_disabled_button() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Small");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Link"));
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Small"));
    }

    #[test]
    fn the_end_of_a_row_keeps_the_focus() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Italic");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Italic"));
    }

    #[test]
    fn up_and_down_go_line_by_line() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Cherry");
        assert_eq!(
            screen.after(&[Down]).as_deref(),
            Some("Apple"),
            "the combo box"
        );
        screen.focus("Cherry");
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Checkbox"));
        assert_eq!(
            screen.after(&[Down]).as_deref(),
            Some("Cherry"),
            "back where it came from"
        );
    }

    #[test]
    fn direct_sliders_keep_the_focus_while_changing_value() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::with_config(crate::harness::direct(), |ui| widgets.ui(ui));
        screen.focus("Integer slider");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Integer slider"));
        assert_eq!(
            screen.after(&[Left, Left]).as_deref(),
            Some("Integer slider")
        );
        screen.focus("Stepped slider");
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Slider 40"));
        // Up raises the value of a vertical slider.
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Slider 41"));
        assert_eq!(screen.after(&[Down, Down]).as_deref(), Some("Slider 39"));
        drop(screen);
        assert_eq!(widgets.level, 2);
    }

    #[test]
    fn the_vertical_slider_leaves_sideways() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Stepped slider");
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Slider 40"));
        // Up and Down change its value: Right is the way out, to the
        // number boxes beside it.
        let beside = screen.after(&[Right]);
        assert!(
            matches!(beside.as_deref(), Some("SpinButton 12.5" | "SpinButton 3")),
            "went to {beside:?}"
        );
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Slider 40"));
    }

    #[test]
    fn grid_moves_cell_by_cell() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("B2");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("B3"));
        assert_eq!(screen.after(&[Down]).as_deref(), Some("C3"));
        assert_eq!(screen.after(&[Left]).as_deref(), Some("C2"));
        assert_eq!(screen.after(&[Up, Up]).as_deref(), Some("A2"));
    }

    #[test]
    fn the_combo_box_popup_takes_the_focus_and_back_closes_it() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Apple");
        screen.press(Down);
        screen.push(egui_pad::Action::Activate);
        assert!(
            egui::Popup::is_any_open(screen.ctx()),
            "the popup did not open"
        );
        // Down goes into the popup, to its options.
        let option = screen.after(&[Down]);
        assert!(
            matches!(option.as_deref(), Some("Apple" | "Banana" | "Cherry")),
            "went to {option:?}"
        );
        assert!(screen.focused_in_popup());
        screen.push(egui_pad::Action::Back);
        assert!(
            !egui::Popup::is_any_open(screen.ctx()),
            "Back did not close it"
        );
        assert!(!screen.focused_in_popup());
        assert!(!screen.back_pressed(), "Back went to the app too");
    }

    #[test]
    fn back_closes_the_submenu_first_and_x_goes_straight_back() {
        use egui_pad::Action;
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        let open_submenu = |screen: &mut Harness<_>| {
            screen.focus("Menu");
            screen.push(Action::Activate);
            assert_eq!(screen.after(&[Down]).as_deref(), Some("Open"));
            assert_eq!(screen.after(&[Down, Down, Down]).as_deref(), Some("More"));
            screen.push(Action::Activate);
            assert_eq!(
                screen.focused().as_deref(),
                Some("Export"),
                "into the submenu"
            );
        };
        open_submenu(&mut screen);
        screen.push(Action::Back);
        assert!(!screen.back_pressed(), "not the app's yet");
        assert_eq!(
            screen.focused().as_deref(),
            Some("More"),
            "back on its button"
        );
        assert!(
            egui::Popup::is_any_open(screen.ctx()),
            "the menu stays open"
        );
        screen.run(3);
        assert_eq!(
            screen.after(&[Up]).as_deref(),
            Some("Close"),
            "the submenu is closed"
        );
        screen.push(Action::Back);
        assert!(!egui::Popup::is_any_open(screen.ctx()));
        assert_eq!(screen.focused().as_deref(), Some("Menu"));
        assert!(!screen.back_pressed(), "still not the app's");

        open_submenu(&mut screen);
        screen.push(Action::CloseAll);
        assert!(
            !egui::Popup::is_any_open(screen.ctx()),
            "X closes everything"
        );
        assert!(screen.back_pressed(), "and straight back to the app");
    }

    #[test]
    fn y_opens_the_context_menu() {
        use egui_pad::Action;
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Right-click me");
        screen.push(Action::ContextMenu);
        // Scrolled into view, then clicked.
        screen.run(2);
        assert!(egui::Popup::is_any_open(screen.ctx()), "no context menu");
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Copy"));
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Paste"));
        screen.push(Action::Activate);
        screen.run(2);
        assert!(!egui::Popup::is_any_open(screen.ctx()));
        drop(screen);
        assert_eq!(widgets.menu_choice, "Paste");
    }

    #[test]
    fn sliders_wait_for_activate() {
        use egui_pad::Action;
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Integer slider");
        // Right moves on, to the number beside it: the value stays.
        assert_eq!(screen.after(&[Right]).as_deref(), Some("SpinButton 3"));
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Integer slider"));
        screen.push(Action::Activate);
        assert_eq!(
            screen.after(&[Right, Right]).as_deref(),
            Some("Integer slider")
        );
        screen.push(Action::Back);
        assert!(!screen.back_pressed(), "Back stops adjusting");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("SpinButton 5"));
        // The vertical slider is no trap: Up and Down leave it.
        screen.focus("Slider 40");
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Stepped slider"));
        drop(screen);
        assert_eq!(widgets.level, 5);
    }

    #[test]
    fn back_closes_a_menu() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.focus("Menu");
        screen.push(egui_pad::Action::Activate);
        assert!(
            egui::Popup::is_any_open(screen.ctx()),
            "the menu did not open"
        );
        screen.press(Down);
        assert!(screen.focused_in_popup());
        screen.push(egui_pad::Action::Back);
        assert!(!egui::Popup::is_any_open(screen.ctx()));
        assert_eq!(screen.focused().as_deref(), Some("Menu"));
    }

    /// Walks the screen with `presses` presses, `next(stuck)` picking each,
    /// `stuck` telling whether the last left the focus where it was.
    /// Returns how many widgets the focus visited.
    fn walk(presses: usize, mut next: impl FnMut(bool) -> Direction) -> usize {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        screen.press(Down);
        let mut visited = std::collections::HashSet::new();
        let mut before = None;
        for _ in 0..presses {
            let focused = screen.focused_id();
            visited.extend(focused);
            screen.press(next(focused == before));
            before = focused;
        }
        visited.len()
    }

    #[test]
    fn next_goes_through_the_whole_screen() {
        let mut widgets = Widgets::default();
        let mut screen = Harness::new(|ui| widgets.ui(ui));
        let mut visited = std::collections::HashSet::new();
        for _ in 0..60 {
            screen.push(egui_pad::Action::Next);
            visited.extend(screen.focused_id());
        }
        // Every press reaches a new widget: nothing traps the focus.
        assert_eq!(visited.len(), 60, "the focus got stuck");
    }

    #[test]
    fn arrows_go_through_the_whole_screen() {
        // Like a user reading the screen: along a row to its end, down a
        // row, back along it, and so on. Right gets off the vertical
        // slider, which keeps Up and Down.
        let mut sweep = Right;
        let mut last = Right;
        let reached = walk(150, |stuck| {
            last = match (last, stuck) {
                (Down, false) => {
                    sweep = if sweep == Right { Left } else { Right };
                    sweep
                }
                (Down, true) => Right,
                (_, true) => Down,
                (other, false) => other,
            };
            last
        });
        assert!(reached >= 60, "only {reached} widgets reached");
    }
}
