//! The Custom screen: widgets drawn by hand and layouts beyond rows and
//! columns, to see how the arrows move the focus through them.

use eframe::egui::{self, Align, Color32, Layout, Sense, vec2};
use egui_pad::EguiPad;

pub struct Custom {
    volume: i32,
    rating: i32,
    tile: Option<usize>,
    folder: usize,
    message: Option<usize>,
    card: Option<&'static str>,
}

impl Default for Custom {
    fn default() -> Self {
        Self {
            volume: 5,
            rating: 3,
            tile: None,
            folder: 0,
            message: None,
            card: None,
        }
    }
}

const FOLDERS: [&str; 4] = ["Inbox", "Starred", "Sent", "Archive"];

impl Custom {
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Custom");
        ui.label("Widgets drawn by hand and free layouts.");
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.custom_widgets(ui);
            self.wrapped(ui);
            self.sidebar(ui);
            self.masonry(ui);
            self.alignments(ui);
        });
    }

    fn section(ui: &mut egui::Ui, title: &str, hint: &str) {
        ui.add_space(12.0);
        ui.separator();
        ui.strong(title);
        ui.weak(hint);
    }

    fn custom_widgets(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Custom widgets",
            "Drawn with the painter. They use Left / Right, and tell egui-pad so \
             with EguiPad::set_focus_lock_filter; Up / Down leave them.",
        );
        ui.horizontal(|ui| {
            knob(ui, "Volume", &mut self.volume, 0..=10);
            ui.add_space(16.0);
            stars(ui, "Rating", &mut self.rating);
        });
    }

    fn wrapped(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Wrapped tiles",
            "Tiles of different widths that wrap onto several rows.",
        );
        ui.horizontal_wrapped(|ui| {
            for i in 0..14 {
                let width = 40.0 + (i * 37 % 5) as f32 * 18.0;
                if tile(ui, &format!("Tile {}", i + 1), width, self.tile == Some(i)).clicked() {
                    self.tile = Some(i);
                }
            }
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Sidebar and content",
            "Folders and messages are focus groups (EguiPad::group): the arrows move through each, and between them as blocks. B in the messages goes back to the folder.",
        );
        // Two focus groups: the arrows move through each, and between them
        // as blocks. The messages answer to the folders: Back goes there.
        ui.horizontal_top(|ui| {
            EguiPad::group(ui, "folders", |ui| {
                ui.vertical(|ui| {
                    ui.set_width(100.0);
                    for (i, name) in FOLDERS.into_iter().enumerate() {
                        ui.selectable_value(&mut self.folder, i, name);
                    }
                });
            });
            ui.separator();
            EguiPad::group_with_back(ui, "messages", "folders", |ui| {
                ui.vertical(|ui| {
                    for i in 0..3 {
                        let text = format!("{} message {}", FOLDERS[self.folder], i + 1);
                        let height = if i == 1 { 60.0 } else { 28.0 };
                        let button = egui::Button::new(text).min_size(vec2(220.0, height));
                        if ui.add(button).clicked() {
                            self.message = Some(i);
                        }
                    }
                });
            });
        });
    }

    fn masonry(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Masonry",
            "Three columns of cards of different heights.",
        );
        const COLUMNS: [&[(&str, f32)]; 3] = [
            &[("North", 70.0), ("South", 30.0)],
            &[("East", 30.0), ("West", 30.0), ("Centre", 30.0)],
            &[("Up", 40.0), ("Down", 60.0)],
        ];
        ui.columns(3, |columns| {
            for (ui, cards) in columns.iter_mut().zip(COLUMNS) {
                for (name, height) in cards {
                    let button =
                        egui::Button::new(*name).min_size(vec2(ui.available_width(), *height));
                    if ui.add(button).clicked() {
                        self.card = Some(name);
                    }
                }
            }
        });
    }

    fn alignments(&mut self, ui: &mut egui::Ui) {
        Self::section(
            ui,
            "Alignments",
            "A row laid out right to left, and a centred column.",
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for name in ["First (rightmost)", "Second", "Third"] {
                let _ = ui.button(name);
            }
        });
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            for name in ["Centred", "A wider centred button", "Short"] {
                let _ = ui.button(name);
            }
        });
    }
}

/// Lets the focused widget `response` keep Left / Right.
fn keep_horizontal_arrows(ui: &egui::Ui, response: &egui::Response) {
    let filter = egui::EventFilter {
        horizontal_arrows: true,
        ..Default::default()
    };
    EguiPad::set_focus_lock_filter(ui.ctx(), response.id, filter);
}

/// Left / Right pressed on the focused widget: -1, 0 or 1.
fn horizontal_step(ui: &egui::Ui) -> i32 {
    ui.input(|i| {
        i32::from(i.key_pressed(egui::Key::ArrowRight))
            - i32::from(i.key_pressed(egui::Key::ArrowLeft))
    })
}

/// A dial turned with Left / Right, or by clicking its halves.
fn knob(ui: &mut egui::Ui, label: &str, value: &mut i32, range: std::ops::RangeInclusive<i32>) {
    let (rect, mut response) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click());
    let mut step = 0;
    if response.has_focus() {
        keep_horizontal_arrows(ui, &response);
        step = horizontal_step(ui);
    }
    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        step = if pos.x < rect.center().x { -1 } else { 1 };
    }
    let new = (*value + step).clamp(*range.start(), *range.end());
    if new != *value {
        *value = new;
        response.mark_changed();
    }

    let visuals = ui.style().interact(&response);
    let painter = ui.painter();
    let radius = rect.width() / 2.0 - 2.0;
    painter.circle(rect.center(), radius, visuals.bg_fill, visuals.fg_stroke);
    let span = (*range.end() - *range.start()).max(1) as f32;
    let turn = (*value - *range.start()) as f32 / span;
    let angle = std::f32::consts::PI * (0.75 + 1.5 * turn);
    let tip = rect.center() + radius * 0.8 * vec2(angle.cos(), angle.sin());
    painter.line_segment([rect.center(), tip], visuals.fg_stroke);
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), label));
    ui.label(format!("{label}: {value}"));
}

/// Five stars in one widget, set with Left / Right.
fn stars(ui: &mut egui::Ui, label: &str, rating: &mut i32) {
    let size = vec2(5.0 * 24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.has_focus() {
        keep_horizontal_arrows(ui, &response);
        *rating = (*rating + horizontal_step(ui)).clamp(0, 5);
    }
    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        *rating = ((pos.x - rect.left()) / 24.0).ceil() as i32;
    }
    let visuals = ui.style().interact(&response);
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 4.0, visuals.bg_stroke, egui::StrokeKind::Outside);
    }
    for i in 0..5 {
        let centre = rect.left_center() + vec2(12.0 + 24.0 * i as f32, 0.0);
        let color = if i < *rating {
            Color32::GOLD
        } else {
            visuals.weak_bg_fill
        };
        ui.painter().circle_filled(centre, 9.0, color);
    }
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*rating), label));
}

/// A tile drawn with the painter.
fn tile(ui: &mut egui::Ui, label: &str, width: f32, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    ui.painter().rect(
        rect,
        4.0,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(13.0),
        visuals.text_color(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Harness;
    use egui_pad::Direction::{Down, Left, Right, Up};

    #[test]
    fn direct_custom_widgets_keep_their_arrows() {
        let mut custom = Custom::default();
        let mut screen = Harness::with_config(crate::harness::direct(), |ui| custom.ui(ui));
        screen.focus("Volume");
        assert_eq!(screen.after(&[Right, Right]).as_deref(), Some("Volume"));
        screen.focus("Rating");
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Rating"));
        assert_eq!(
            screen.after(&[Down]).as_deref(),
            Some("Tile 3"),
            "in line below"
        );
        drop(screen);
        assert_eq!((custom.volume, custom.rating), (7, 2));
    }

    #[test]
    fn custom_widgets_leave_up_and_down() {
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("Volume");
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Tile 1"));
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Volume"));
    }

    #[test]
    fn wrapped_tiles() {
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("Tile 1");
        let mut row = vec!["Tile 1".to_owned()];
        loop {
            let next = screen.after(&[Right]).unwrap();
            if row.last() == Some(&next) {
                break;
            }
            row.push(next);
        }
        assert!(row.len() > 3, "{row:?}");
        // From the end of the long first row down to the shorter second
        // one, and back up to where it came from.
        let last = row.last().unwrap().clone();
        let below = screen.after(&[Down]).unwrap();
        assert_ne!(below, last, "Down leaves the end of the first row");
        assert_eq!(screen.after(&[Up]).as_deref(), Some(last.as_str()));
    }

    #[test]
    fn sidebar_and_content_are_groups() {
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("Inbox");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Inbox message 1"));
        assert_eq!(
            screen.after(&[Down, Down]).as_deref(),
            Some("Inbox message 3")
        );
        // Lower than every folder, yet Left reaches the sidebar, where the
        // focus was last.
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Inbox"));
        // And Right goes back to the message it left.
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Inbox message 3"));
        // From the last folder, Down leaves the sidebar below it, not to the
        // messages beside it.
        screen.focus("Archive");
        assert_eq!(screen.after(&[Down]).as_deref(), Some("North"));
        // And from the next section, Up enters the sidebar where it was.
        screen.focus("North");
        assert_eq!(screen.after(&[Up]).as_deref(), Some("Archive"));
    }

    #[test]
    fn back_from_the_messages_goes_to_the_folder() {
        use egui_pad::Action;
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("Starred");
        screen.push(Action::Activate);
        // Beside Starred, the tall second message.
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Starred message 2"));
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Starred message 3"));
        screen.push(Action::Back);
        assert_eq!(screen.focused().as_deref(), Some("Starred"));
        assert!(!screen.back_pressed(), "not the app's");
        // Right goes back to the message it left.
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Starred message 3"));
        screen.push(Action::Back);
        screen.push(Action::Back);
        assert!(screen.back_pressed(), "from the folders, the app's");

        // X still goes straight to the app.
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Starred message 3"));
        screen.push(Action::CloseAll);
        assert!(screen.back_pressed());
    }

    #[test]
    fn masonry_columns() {
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("North");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("East"));
        assert_eq!(screen.after(&[Right]).as_deref(), Some("Up"));
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Down"));
        assert_eq!(screen.after(&[Left]).as_deref(), Some("Centre"));
        assert_eq!(screen.after(&[Up]).as_deref(), Some("West"));
        assert_eq!(screen.after(&[Left]).as_deref(), Some("North"));
        assert_eq!(screen.after(&[Down]).as_deref(), Some("South"));
    }

    #[test]
    fn right_to_left_and_centred() {
        let mut custom = Custom::default();
        let mut screen = Harness::new(|ui| custom.ui(ui));
        screen.focus("Second");
        assert_eq!(screen.after(&[Right]).as_deref(), Some("First (rightmost)"));
        assert_eq!(screen.after(&[Left, Left]).as_deref(), Some("Third"));
        screen.focus("Centred");
        assert_eq!(
            screen.after(&[Down]).as_deref(),
            Some("A wider centred button")
        );
        assert_eq!(screen.after(&[Down]).as_deref(), Some("Short"));
        assert_eq!(screen.after(&[Up, Up]).as_deref(), Some("Centred"));
    }
}
