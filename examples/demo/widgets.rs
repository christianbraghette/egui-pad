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
            "Kinds of buttons in one row: Left / Right move along it. The disabled one is skipped.",
        );
        ui.horizontal(|ui| {
            if ui.button("Button").clicked() {
                self.clicks += 1;
            }
            if ui.small_button("Small").clicked() {
                self.clicks += 1;
            }
            ui.add_enabled(false, egui::Button::new("Disabled"));
            if ui.link("Link").clicked() {
                self.clicks += 1;
            }
            ui.toggle_value(&mut self.bold, "Bold");
            ui.toggle_value(&mut self.italic, "Italic");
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
                    ui.add(egui::DragValue::new(&mut self.speed).speed(0.5).suffix(" km/h"));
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
            "A menu with a submenu, and a colour picker. The context menu needs a right click.",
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
                if ui.button("Copy").clicked() {
                    self.menu_choice = "Copy".to_owned();
                    ui.close();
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
            ui.label(format!("Pressed {}{}", (b'A' + row as u8) as char, column + 1));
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
    use egui_pad::{Action, Direction, EguiPad, PadConfig};

    /// Walks the Widgets screen with `presses` actions, one every few
    /// passes: `action(stuck)` picks each, `stuck` telling whether the last
    /// one left the focus where it was. Returns the widgets the focus
    /// visited, in order, without repeats.
    fn walk(presses: usize, action: impl Fn(bool) -> Action) -> Vec<egui::Id> {
        let ctx = egui::Context::default();
        EguiPad::install(&ctx, PadConfig::directional_first());
        let mut widgets = Widgets::default();
        let mut visited = Vec::new();
        let mut before = None;
        for pass in 0..presses * 3 {
            if pass % 3 == 0 {
                let focused = ctx.memory(|m| m.focused());
                EguiPad::push_action(&ctx, action(pass > 0 && focused == before));
                before = focused;
            }
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                time: Some(pass as f64 / 60.0),
                focused: true,
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| widgets.ui(ui));
            })
            .drop_without_applying_deltas();
            if let Some(id) = ctx.memory(|m| m.focused())
                && visited.last() != Some(&id)
            {
                visited.push(id);
            }
        }
        visited
    }

    fn distinct(visited: &[egui::Id]) -> usize {
        visited.iter().collect::<std::collections::HashSet<_>>().len()
    }

    #[test]
    fn next_goes_through_the_whole_screen() {
        // Every press reaches a new widget: nothing traps the focus.
        let reached = distinct(&walk(60, |_| Action::Next));
        assert_eq!(reached, 60, "the focus got stuck");
    }

    #[test]
    fn down_goes_through_the_whole_screen() {
        // Like a user: Down, and Right where Down is kept by a widget (the
        // vertical slider) or there is nothing below.
        let reached = distinct(&walk(80, |stuck| {
            Action::Navigate(if stuck { Direction::Right } else { Direction::Down })
        }));
        assert!(reached >= 40, "only {reached} widgets reached");
    }
}
